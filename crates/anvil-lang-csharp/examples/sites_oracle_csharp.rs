//! `sites.scm`, compiled by anvil and by tree-sitter, over a project's `*.cs` files:
//! where they disagree, and what each took to compile and to match (RFD0019).
//!
//! ```sh
//! cargo gc run --release -p anvil-lang-csharp --example sites_oracle_csharp -- <dir>
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: sites_oracle_csharp <dir>");
        return ExitCode::FAILURE;
    };
    let mut oracle = anvil_lang::oracle::Oracle::new(
        &tree_sitter_c_sharp::LANGUAGE.into(),
        include_str!("../queries/sites.scm"),
    );
    let disagree = oracle.disagreements_under(&dir, "cs");
    for difference in &disagree {
        println!("{difference}");
    }
    println!("{oracle}");
    if disagree.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
