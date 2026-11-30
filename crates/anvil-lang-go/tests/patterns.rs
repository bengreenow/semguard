//! `sites.scm`, compiled by anvil, finds what tree-sitter's own query finds (RFD0019):
//! over the pack's fixture and a file mid-edit, construct by construct. The example
//! `sites_oracle` compares them over a project's files, and says what each took.

use std::path::Path;

use anvil_lang::oracle::Oracle;

/// A file an agent is still writing: what tree-sitter recovers from has to agree too.
const MID_EDIT: &str = r#"package main

// A file mid-edit: a call with no closing parenthesis, comments between parts.
import "fmt"

type Any interface{ /* nothing */ }

func main() {
	if err := run(); err != nil { // why
	}
	fmt.Println(
}"#;

fn oracle() -> Oracle {
    Oracle::new(
        &tree_sitter_go::LANGUAGE.into(),
        include_str!("../queries/sites.scm"),
    )
}

#[test]
fn sites_scm_finds_what_tree_sitters_query_finds() {
    let mut oracle = oracle();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/go/fixture");
    let mut disagree = oracle.disagreements_under(&fixture, "go");
    assert!(oracle.texts > 0, "the pack's fixture has files");
    for difference in oracle.disagreements(MID_EDIT) {
        disagree.push(format!("a file mid-edit: {difference}"));
    }
    assert!(disagree.is_empty(), "{}", disagree.join("\n"));
}
