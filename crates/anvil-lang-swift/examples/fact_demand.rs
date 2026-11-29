//! Spike: a file's facts by relation (and by construct kind), for comparing to what rules read.
fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let text = std::fs::read_to_string(&path).expect("reads");
    let t = std::time::Instant::now();
    let facts = anvil_lang::file_facts::<anvil_lang_swift::Swift>("f.swift", &text);
    eprintln!("facts in {:?}", t.elapsed());
    for (relation, tuples) in facts.relations() {
        println!("{relation}\t{}", tuples.len());
    }
    for tuple in facts.get("swift:syntax") {
        println!("kind\t{:?}", tuple[2]);
    }
}
