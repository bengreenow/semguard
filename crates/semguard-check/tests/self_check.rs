//! semguard keeps its own rules (`.semguard/rules`).

use std::path::Path;

use semguard_cache::Inputs;
use semguard_check::{CacheMode, Project};

#[test]
fn semguard_passes_its_own_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let inputs = Inputs::new();
    let project = Project::open(&root, &inputs).expect("semguard's rules load");
    assert!(!project.rules.is_empty());
    let report = project
        .check(&CacheMode::Disabled, &inputs)
        .expect("semguard checks");
    assert!(
        inputs.len() > report.files.total(),
        "every file, and more, is an input"
    );
    let errors: Vec<String> = report
        .violations
        .iter()
        .map(|violation| {
            format!(
                "{}: {:?} {:?}",
                violation.rule, violation.site, violation.bindings
            )
        })
        .collect();
    assert!(
        report.passed(),
        "semguard breaks its own rules:\n{}",
        errors.join("\n")
    );
    assert!(
        report.symbols > 100,
        "semguard found its symbols: {}",
        report.symbols
    );
}
