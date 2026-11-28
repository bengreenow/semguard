//! `anvil init`: an `anvil.toml` that turns on the packs for the project's languages.

use std::path::Path;

use anvil_cache::Inputs;
use anvil_check::config::{Config, Languages};
use anvil_check::grammars::Grammar;

/// The packs for what `languages` has: each language's own, and `structure`, which
/// reads any.
fn packs_for(languages: Languages) -> Vec<&'static str> {
    let mut packs = Vec::new();
    for (has, pack) in [
        (languages.rust, "rust"),
        (languages.typescript, "typescript"),
        (languages.swift, "swift"),
        (languages.csharp, "csharp"),
        (languages.python, "python"),
    ] {
        if has {
            packs.push(pack);
        }
    }
    packs.extend(languages.grammars.iter().map(Grammar::id));
    packs.push("structure");
    packs
}

fn config(packs: &[&str]) -> String {
    let packs = packs
        .iter()
        .map(|pack| format!("\"{pack}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"# anvil: rules over this program's graph. See https://github.com/leostera/anvil.

[project]
# The cache's project id. Default: the Git repository's root commit.
# id = "my-project"

[files]
# Excluded from the program, as globs relative to this file.
exclude = []

[rules]
# The rule packs anvil ships that are checked: `anvil rules --packs` lists them.
packs = [{packs}]
# Where the project's own rules are: one <rule>.dl file per rule.
dir = ".anvil/rules"
# Rules whose violations are reported but don't fail `anvil check`, rules that fail it,
# and rules that aren't run. A pack's rule is named `<pack>/<rule>`.
warn = []
deny = []
off = []
"#
    )
}

/// Writes an `anvil.toml` if there is none, and says what it wrote.
pub fn run(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let path = root.join(anvil_check::config::FILE);
    if path.exists() {
        println!("{} exists; left as it is.", path.display());
        return Ok(());
    }
    let languages = Config::load(root, &Inputs::new())?.languages;
    let packs = packs_for(languages);
    std::fs::write(&path, config(&packs))?;
    println!(
        "Wrote {}, with the packs {}.",
        path.display(),
        packs.join(", ")
    );
    println!("`anvil baseline` accepts what they find now; `anvil check` holds changes to them.");
    Ok(())
}
