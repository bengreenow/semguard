//! Incremental reparse oracle test over the Rescript pack's fixture.

#![cfg(feature = "rescript")]
use std::path::Path;

#[test]
fn a_file_summarized_again_after_an_edit_is_summarized_as_from_nothing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/rescript/fixture");
    let disagree = semguard_lang::oracle::reparse_disagreements_under::<
        semguard_lang::grammar::Sitter<semguard_langs::rescript::Rescript>,
    >(&fixture, "res", 1..=30, 10);
    assert!(disagree.is_empty(), "{}", disagree.join("\n\n"));
}
