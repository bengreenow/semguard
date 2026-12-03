//! Incremental reparse oracle test over the Lua pack's fixture.

#![cfg(feature = "lua")]
use std::path::Path;

#[test]
fn a_file_summarized_again_after_an_edit_is_summarized_as_from_nothing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/lua/fixture");
    let disagree = semguard_lang::oracle::reparse_disagreements_under::<
        semguard_lang::grammar::Sitter<semguard_langs::lua::Lua>,
    >(&fixture, "lua", 1..=30, 10);
    assert!(disagree.is_empty(), "{}", disagree.join("\n\n"));
}
