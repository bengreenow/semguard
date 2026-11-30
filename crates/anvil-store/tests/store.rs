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

#[tokio::test(flavor = "multi_thread")]
async fn strings_are_kept_once_and_numbers_as_numbers() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    let at = |file: &str, line: i64| {
        let mut facts = FactSet::new();
        facts.insert("at", vec![FactValue::from(file), FactValue::Int(line)]);
        facts.insert("at", vec![FactValue::from(file), FactValue::Int(line + 1)]);
        facts
    };
    db.write(|w| {
        w.replace("a.ts", b"1", b"", &at("a.ts", 1))?;
        w.replace("b.ts", b"1", b"", &at("a.ts", 10))
    })
    .unwrap();
    assert_eq!(
        answers(&db, "at(\"a.ts\", L)").await,
        ["L=1", "L=10", "L=11", "L=2"]
    );
    assert_eq!(answers(&db, "at(F, 10)").await, ["F=a.ts"]);
    assert!(
        answers(&db, "at(\"c.ts\", L)").await.is_empty(),
        "a string the database doesn't have"
    );
    assert!(
        answers(&db, "at(F, \"10\")").await.is_empty(),
        "a string where the database has numbers"
    );

    // What a transaction reads back is what it wrote, by source.
    let (all, of_b) = db
        .write(|w| Ok((w.rows("at")?, w.rows_of("b.ts", "at")?)))
        .unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(
        of_b,
        [
            vec![FactValue::from("a.ts"), FactValue::Int(10)],
            vec![FactValue::from("a.ts"), FactValue::Int(11)],
        ]
    );

    let mut mixed = FactSet::new();
    mixed.insert("at", vec![FactValue::Int(1), FactValue::Int(1)]);
    assert!(
        db.write(|w| w.replace("c.ts", b"1", b"", &mixed)).is_err(),
        "a relation's columns keep their types"
    );
    assert_eq!(
        answers(&db, "at(F, 1)").await,
        ["F=a.ts"],
        "nothing written"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cleared_its_relations_come_back_with_other_columns() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    db.write(|w| w.replace("a.ts", b"1", b"", &facts(&[("a", "b")])))
        .unwrap();
    let mut wider = FactSet::new();
    let row = vec![
        FactValue::from("a"),
        FactValue::from("b"),
        FactValue::Int(3),
    ];
    wider.insert("edge", row);
    assert!(
        db.write(|w| w.replace("a.ts", b"2", b"", &wider)).is_err(),
        "an edge has two columns"
    );

    db.write(|w| {
        w.clear()?;
        w.replace("a.ts", b"2", b"", &wider)
    })
    .unwrap();
    assert_eq!(answers(&db, "edge(X, Y, N)").await, ["N=3 X=a Y=b"]);
    assert_eq!(db.count().unwrap(), 1);
    let reopened = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    assert_eq!(answers(&reopened, "edge(X, Y, N)").await, ["N=3 X=a Y=b"]);
}

#[test]
fn what_s_kept_of_a_source_goes_with_its_facts() {
    let tmp = tempfile::tempdir().unwrap();
    let db = FactDb::open(&tmp.path().join("facts.db")).unwrap();
    let keys = ["rule-1".to_owned(), "rule-2".to_owned()];
    db.write(|w| {
        w.replace("a.ts", b"1", b"", &facts(&[("a", "b")]))?;
        w.replace("b.ts", b"1", b"", &facts(&[("b", "c")]))?;
        w.replace(":cycles", b"", b"", &FactSet::new())?;
        w.keep("a.ts", "rule-1", b"found")?;
        w.keep("a.ts", "rule-2", b"")?;
        w.keep("b.ts", "rule-1", b"")
    })
    .unwrap();
    assert!(
        db.write(|w| w.keep("c.ts", "rule-1", b"")).is_err(),
        "c.ts has no facts"
    );
    assert_eq!(db.lacking(&keys).unwrap(), ["b.ts"], "files only");
    let kept = db.kept(&keys).unwrap();
    let values: Vec<(&str, &str, &[u8])> = kept
        .iter()
        .map(|k| (k.source.as_str(), k.key.as_str(), k.value.as_slice()))
        .collect();
    assert_eq!(values, [("a.ts", "rule-1", &b"found"[..])], "nothing empty");

    db.write(|w| w.replace("a.ts", b"2", b"", &facts(&[("a", "c")])))
        .unwrap();
    assert_eq!(db.lacking(&keys).unwrap(), ["a.ts", "b.ts"]);
    assert!(db.kept(&keys).unwrap().is_empty(), "replaced, forgotten");

    db.write(|w| {
        w.keep("a.ts", "rule-1", b"again")?;
        w.keep("b.ts", "rule-2", b"other")?;
        w.forget_kept_but(&keys[..1])
    })
    .unwrap();
    let kept: Vec<String> = db.kept(&keys).unwrap().into_iter().map(|k| k.key).collect();
    assert_eq!(kept, ["rule-1"]);
    db.write(|w| w.remove("a.ts")).unwrap();
    assert_eq!(db.kept(&keys).unwrap().len(), 0, "forgotten with the file");
}

/// A deterministic generator: the same seed makes the same facts.
struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: u64) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) % bound
    }

    /// Facts drawn from a few of each relation's: what replaces a source's facts shares
    /// some with what it replaces.
    fn facts(&mut self) -> FactSet {
        let mut facts = FactSet::new();
        let name = |n: u64| FactValue::from(format!("n{n}").as_str());
        for _ in 0..self.below(8) {
            let (from, to) = (self.below(4), self.below(4));
            facts.insert("edge", vec![name(from), name(to)]);
        }
        for _ in 0..self.below(4) {
            let (at, line) = (self.below(3), self.below(3));
            facts.insert(
                "at",
                vec![name(at), FactValue::Int(i64::try_from(line).unwrap())],
            );
        }
        if self.below(2) == 0 {
            facts.insert("tag", vec![name(self.below(2))]);
        }
        facts.dedup();
        facts
    }
}

/// Every row of each relation `db` has, sorted.
fn rows_of(db: &FactDb) -> Vec<(&'static str, Vec<Vec<FactValue>>)> {
    ["edge", "at", "tag"]
        .into_iter()
        .map(|relation| {
            let mut rows = db.write(|w| w.rows(relation)).unwrap();
            rows.sort();
            (relation, rows)
        })
        .collect()
}

#[test]
fn a_source_s_facts_replaced_again_and_again_are_the_facts_written_once() {
    let tmp = tempfile::tempdir().unwrap();
    for seed in 1..=60_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let again = FactDb::open(&tmp.path().join(format!("again-{seed}.db"))).unwrap();
        let mut now = [FactSet::new(), FactSet::new()];
        for turn in 0..8 {
            let source = usize::try_from(rng.below(2)).unwrap();
            now[source] = rng.facts();
            let path = format!("{source}.ts");
            again
                .write(|w| w.replace(&path, b"", b"", &now[source]))
                .unwrap();
            let once = FactDb::open(&tmp.path().join(format!("once-{seed}-{turn}.db"))).unwrap();
            once.write(|w| {
                w.replace("0.ts", b"", b"", &now[0])?;
                w.replace("1.ts", b"", b"", &now[1])
            })
            .unwrap();
            assert_eq!(rows_of(&again), rows_of(&once), "seed {seed}, turn {turn}");
        }
    }
}
