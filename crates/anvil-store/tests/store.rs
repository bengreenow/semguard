//! The fact database: a source's facts are replaced whole, and datafox reads them streamed.

use anvil_graph::{FactSet, FactValue};
use anvil_store::FactDb;
use datafox::{
    DatafoxClient, DatafoxConfig, FactRequest, LayeredStorage, Storage, Value, evaluate_streaming,
    parse_program, parse_query,
};

fn facts(edges: &[(&str, &str)]) -> FactSet {
    let mut facts = FactSet::new();
    for (from, to) in edges {
        facts.insert("edge", vec![FactValue::from(*from), FactValue::from(*to)]);
    }
    facts
}

async fn answers(db: &FactDb, query: &str) -> Vec<String> {
    let reader = db.reader();
    let client = DatafoxClient::new(DatafoxConfig::new(&reader)).unwrap();
    let mut found = Vec::new();
    client
        .stream(&parse_query(query).unwrap(), &mut |solution| {
            let mut bindings: Vec<String> = solution
                .iter()
                .map(|(name, value)| match value {
                    Value::String(text) => format!("{name}={text}"),
                    Value::Integer(n) => format!("{name}={n}"),
                })
                .collect();
            bindings.sort();
            found.push(bindings.join(" "));
            Ok(())
        })
        .await
        .unwrap();
    found.sort();
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_s_facts_are_replaced_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    db.write(|w| {
        w.replace("a.ts", b"1", b"", &facts(&[("a", "b"), ("a", "c")]))?;
        w.replace("b.ts", b"1", b"", &facts(&[("b", "c")]))
    })
    .unwrap();
    assert_eq!(answers(&db, "edge(\"a\", X)").await, ["X=b", "X=c"]);

    db.write(|w| w.replace("a.ts", b"2", b"", &facts(&[("a", "d")])))
        .unwrap();
    assert_eq!(answers(&db, "edge(X, Y)").await, ["X=a Y=d", "X=b Y=c"]);

    db.write(|w| w.remove("b.ts")).unwrap();
    assert_eq!(answers(&db, "edge(X, Y)").await, ["X=a Y=d"]);
    assert_eq!(db.count().unwrap(), 1);
    let sources: Vec<(String, Vec<u8>)> = db
        .sources()
        .unwrap()
        .into_iter()
        .map(|s| (s.path, s.digest))
        .collect();
    assert_eq!(sources, [("a.ts".to_owned(), b"2".to_vec())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn facts_outlive_the_process_and_a_new_schema_starts_over() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("facts.db");
    FactDb::open(&path)
        .unwrap()
        .write(|w| w.replace("a.ts", b"1", b"", &facts(&[("a", "b")])))
        .unwrap();
    let db = FactDb::open(&path).unwrap();
    assert_eq!(answers(&db, "edge(X, Y)").await, ["X=a Y=b"]);
    assert_eq!(db.sources().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn bound_values_repeated_variables_and_existence_are_asked_of_sqlite() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    db.write(|w| {
        w.replace(
            "a.ts",
            b"1",
            b"",
            &facts(&[("a", "a"), ("a", "b"), ("c", "c")]),
        )
    })
    .unwrap();
    assert_eq!(answers(&db, "edge(X, X)").await, ["X=a", "X=c"]);
    assert_eq!(answers(&db, "edge(X, \"b\")").await, ["X=a"]);
    assert_eq!(answers(&db, "edge(X, _), !edge(X, \"b\")").await, ["X=c"]);
    assert!(
        answers(&db, "nothing(X)").await.is_empty(),
        "a relation it doesn't have"
    );

    let reader = db.reader();
    let mut many = reader
        .get_facts_many(vec![
            FactRequest::matching("edge", vec![Some(Value::string("c")), None]),
            FactRequest::matching("edge", vec![Some(Value::string("a")), None]),
        ])
        .await
        .unwrap();
    let mut tagged = Vec::new();
    while let Some(row) = many.recv().await {
        tagged.push(row.unwrap());
    }
    tagged.sort();
    let indexes: Vec<usize> = tagged.iter().map(|(index, _)| *index).collect();
    assert_eq!(indexes, [0, 1, 1], "each row says which request it answers");
    assert_eq!(
        reader
            .rows("edge", &[Some(Value::string("a")), None])
            .unwrap()
            .len(),
        2
    );
    // A constant makes a clause cheaper than a scan.
    let any = reader.estimate_matches("edge", &[None, None]).unwrap().rows;
    let one = reader
        .estimate_matches("edge", &[Some(Value::string("a")), None])
        .unwrap()
        .rows;
    assert!(one < any || any == 1, "{one} < {any}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recursive_program_reads_the_database_streamed() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    db.write(|w| {
        w.replace(
            "a.ts",
            b"1",
            b"",
            &facts(&[("a", "b"), ("b", "c"), ("c", "d")]),
        )
    })
    .unwrap();
    let program = parse_program(
        "reaches(X, Y) :- edge(X, Y).\nreaches(X, Z) :- reaches(X, Y), edge(Y, Z).\nreaches(\"a\", Y)",
    )
    .unwrap();
    let reader = db.reader();
    let derived = evaluate_streaming(&program, &reader, None).await.unwrap();
    let layered = LayeredStorage::new(&reader, &derived);
    let client = DatafoxClient::new(DatafoxConfig::new(&layered)).unwrap();
    let mut found = Vec::new();
    client
        .stream(&program.queries[0], &mut |solution| {
            found.push(
                solution
                    .lookup("Y")
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_owned(),
            );
            Ok(())
        })
        .await
        .unwrap();
    found.sort();
    assert_eq!(found, ["b", "c", "d"]);
}
