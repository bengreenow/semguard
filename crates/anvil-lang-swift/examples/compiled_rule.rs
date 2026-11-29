//! Spike: `swift/comment-restates-code`, written by hand over the same facts, as the
//! ceiling of what compiling a rule could reach.
use anvil_graph::FactValue;
use rustc_hash::{FxHashMap, FxHashSet};

fn s(v: &FactValue) -> &str {
    match v {
        FactValue::Str(s) => s,
        FactValue::Int(_) => "",
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let text = std::fs::read_to_string(&path).expect("reads");
    let facts = anvil_lang::file_facts::<anvil_lang_swift::Swift>("f.swift", &text);
    let filler: FxHashSet<&str> = [
        "the", "a", "an", "to", "of", "and", "for", "in", "on", "is", "it", "this", "that", "with",
        "from", "by", "we", "if", "new", "all", "our", "its", "be", "as",
    ]
    .into_iter()
    .collect();
    let mut best = f64::MAX;
    let mut n = 0;
    for _ in 0..20 {
        let t = std::time::Instant::now();
        let mut code: FxHashMap<&str, FxHashSet<&str>> = FxHashMap::default();
        for row in facts.get("swift:comment_code_word") {
            code.entry(s(&row[0])).or_default().insert(s(&row[1]));
        }
        let mut said: FxHashMap<&str, bool> = FxHashMap::default(); // comment -> all said words are code words
        for row in facts.get("swift:comment_word") {
            let (c, w) = (s(&row[0]), s(&row[1]));
            if filler.contains(w) {
                continue;
            }
            let Some(words) = code.get(c) else { continue };
            let ok = words.contains(w);
            said.entry(c).and_modify(|all| *all &= ok).or_insert(ok);
        }
        let mut found = Vec::new();
        for row in facts.get("swift:comment") {
            let c = s(&row[0]);
            if s(&row[1]) != "doc" && said.get(c) == Some(&true) {
                found.push((s(&row[3]), &row[4]));
            }
        }
        n = found.len();
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("hand-written: {best:.3} ms, {n} found");
}
