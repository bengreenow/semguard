#![cfg(feature = "gdscript")]
use semguard_lang::Frontend as _;
use semguard_langs::gdscript::Frontend;

#[test]
fn summarizes_gdscript_functions_classes_signals_and_comments() {
    let src = r#"
extends "res://scripts/base_entity.gd"

signal health_changed(amount)

class Inventory:
    func count() -> int:
        return 0

# Runs each physics frame
func _physics_process(delta: float) -> void:
    update_position(delta)
"#;
    let summary = Frontend::summarize(src);
    assert!(summary.decls.iter().any(|d| d.name == "Inventory"));
    assert!(summary.decls.iter().any(|d| d.name == "health_changed"));
    assert!(summary.decls.iter().any(|d| d.name == "_physics_process"));
    assert!(summary.refs.iter().any(|r| r.path == ["update_position"]));
    assert!(summary.imports.iter().any(|i| i.path == ["scripts"]));
    assert_eq!(summary.comments.len(), 1);
}
