//! A file summarized again after an edit, from what was kept of it before (its tree,
//! edited where the text was), is summarized as it is from nothing: over the pack's
//! fixture, after any of ten edits made at random, for thirty seeds.

#![cfg(feature = "java")]
use std::path::Path;

#[test]
fn a_file_summarized_again_after_an_edit_is_summarized_as_from_nothing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/java/fixture");
    let disagree = semguard_lang::oracle::reparse_disagreements_under::<
        semguard_lang::grammar::Sitter<semguard_langs::java::Java>,
    >(&fixture, "java", 1..=30, 10);
    assert!(disagree.is_empty(), "{}", disagree.join("\n\n"));
}
