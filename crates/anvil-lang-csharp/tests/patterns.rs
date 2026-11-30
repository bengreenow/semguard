//! `sites.scm`, compiled by anvil, finds what tree-sitter's own query finds (RFD0019):
//! over the pack's fixture and a file mid-edit, construct by construct. The example
//! `sites_oracle` compares them over a project's files, and says what each took.

use std::path::Path;

use anvil_lang::oracle::Oracle;

/// A file an agent is still writing: what tree-sitter recovers from has to agree too.
const MID_EDIT: &str = r"#:sdk Cake.Sdk
#:property ProjectType=Test
// A file mid-edit: a method with no closing brace, comments between parts.
#pragma warning disable CS1591
#nullable disable
class Shop {
    async void Load() { lock (this) { var x = y!; } }
    void Save() { try { Run(); } catch (Exception e) when (e is IOException) { throw e; }
    dynamic d = null; if (d == null) { goto end; }";

fn oracle() -> Oracle {
    Oracle::new(
        &tree_sitter_c_sharp::LANGUAGE.into(),
        include_str!("../queries/sites.scm"),
    )
}

#[test]
fn sites_scm_finds_what_tree_sitters_query_finds() {
    let mut oracle = oracle();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/csharp/fixture");
    let mut disagree = oracle.disagreements_under(&fixture, "cs");
    assert!(oracle.texts > 0, "the pack's fixture has files");
    for difference in oracle.disagreements(MID_EDIT) {
        disagree.push(format!("a file mid-edit: {difference}"));
    }
    assert!(disagree.is_empty(), "{}", disagree.join("\n"));
}
