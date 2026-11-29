//! Spike: one file's rules, run as the server runs them (warm, planned once), many times.
//! `file_rules <root> <file> [iterations] [rule-substring]`
use std::time::Instant;

use anvil_cache::Inputs;
use anvil_check::Project;
use anvil_check::files::FileChecks;
use anvil_check::rules::{Language, Scope};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("a root"));
    let file = args.next().expect("a file");
    let iterations: usize = args.next().map_or(50, |n| n.parse().expect("a number"));
    let only = args.next();
    let inputs = Inputs::new();
    let project = Project::open(&root, &inputs).expect("opens");
    let facts = project.file_facts(&file, &inputs).expect("facts");
    let running: Vec<_> = project
        .running()
        .into_iter()
        .filter(|rule| matches!(rule.scope, Scope::File(_)))
        .filter(|rule| only.as_deref().is_none_or(|only| rule.name.contains(only)))
        .collect();
    let language = match running.first().map(|r| r.scope) {
        Some(Scope::File(language)) => language,
        _ => Language::Swift,
    };
    let checks = FileChecks::new(&project.library, &running, language);
    let mut best = f64::MAX;
    for _ in 0..iterations {
        let t = Instant::now();
        let found = checks.check(&facts).expect("checks");
        std::hint::black_box(found);
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("{} facts, {} rules, best of {iterations}: {best:.2} ms", facts.len(), running.len());
    let mut took = checks.took();
    took.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, d) in took.iter().take(8) {
        println!("  {:8.3} ms/iter {name}", d.as_secs_f64() * 1e3 / iterations as f64);
    }
}
