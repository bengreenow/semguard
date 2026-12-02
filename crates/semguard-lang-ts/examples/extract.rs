//! Extracts every source of a project, in parallel, and reports what it found and how
//! long it took: `cargo run --release -p semguard-lang-ts --example extract -- <root>`.

use std::path::Path;
use std::time::Instant;

use rayon::prelude::*;

fn main() {
    let root = std::env::args().nth(1).expect("a project root");
    let root = Path::new(&root);
    let started = Instant::now();
    let files = semguard_lang_ts::walk(root, &|_| false, &semguard_cache::Inputs::new()).sources;
    let walked = started.elapsed();
    let imports = semguard_lang_ts::Imports::new(root);
    let started = Instant::now();
    let counts: Vec<(usize, usize, usize)> = files
        .par_iter()
        .map(|path| {
            let text = std::fs::read_to_string(root.join(path)).unwrap_or_default();
            let facts = semguard_lang_ts::extract(
                &imports,
                semguard_lang_ts::Extraction::default(),
                path,
                &text,
            );
            let errors = facts.get("ts:parse_error").len();
            (facts.len(), text.lines().count(), errors)
        })
        .collect();
    let extracted = started.elapsed();
    let facts: usize = counts.iter().map(|c| c.0).sum();
    let lines: usize = counts.iter().map(|c| c.1).sum();
    let broken = counts.iter().filter(|c| c.2 > 0).count();
    println!(
        "files={} lines={lines} facts={facts} files_with_parse_errors={broken} walk_ms={} extract_ms={}",
        files.len(),
        walked.as_millis(),
        extracted.as_millis()
    );
}
