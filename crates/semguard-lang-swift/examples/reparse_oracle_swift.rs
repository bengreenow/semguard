//! A project's `*.swift` files, each summarized again after edits made at random from
//! what was kept of it before, against the same file summarized from nothing: where they
//! disagree.
//!
//! ```sh
//! cargo gc run --release -p semguard-lang-swift --example reparse_oracle_swift -- <dir> [seeds] [edits]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("usage: reparse_oracle_swift <dir> [seeds] [edits]");
        return ExitCode::FAILURE;
    };
    let mut number = |default| {
        args.next()
            .and_then(|arg| arg.to_str()?.parse().ok())
            .unwrap_or(default)
    };
    let (seeds, edits) = (number(10), number(10));
    let disagree = semguard_lang::oracle::reparse_disagreements_under::<semguard_lang_swift::Swift>(
        &dir,
        "swift",
        1..=seeds,
        edits,
    );
    for difference in &disagree {
        println!("{difference}");
    }
    println!(
        "{} disagreements over {seeds} seeds of {edits} edits",
        disagree.len()
    );
    if disagree.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
