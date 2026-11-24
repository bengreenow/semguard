//! anvil keeps its own rules (`.anvil/rules`).

use std::path::Path;

use anvil_cache::Inputs;
use anvil_check::{CacheMode, Project};

#[test]
fn anvil_passes_its_own_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let inputs = Inputs::new();
    let project = Project::open(&root, &inputs).expect("anvil's rules load");
    assert!(!project.rules.is_empty());
    let report = project
        .check(&CacheMode::Disabled, &inputs)
        .expect("anvil checks");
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
        "anvil breaks its own rules:\n{}",
        errors.join("\n")
    );
    assert!(
        report.symbols > 100,
        "anvil found its symbols: {}",
        report.symbols
    );
}
