//! Incremental reparse oracle test over the Json pack's fixture.

#![cfg(feature = "json")]
use std::path::Path;

#[test]
fn a_file_summarized_again_after_an_edit_is_summarized_as_from_nothing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/json/fixture");
    let disagree = semguard_lang::oracle::reparse_disagreements_under::<
        semguard_lang::grammar::Sitter<semguard_langs::json::Json>,
    >(&fixture, "json", 1..=30, 10);
    assert!(disagree.is_empty(), "{}", disagree.join("\n\n"));
}
