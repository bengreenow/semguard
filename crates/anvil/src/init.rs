//! `anvil init`: an `anvil.toml` and a first rule, for a project that has neither.

use std::path::Path;

const CONFIG: &str = r#"# anvil: rules over this program's graph. See https://github.com/leostera/anvil.

[project]
# The cache's project id. Default: the Git repository's root commit.
# id = "my-project"

[files]
# Excluded from the program, as globs relative to this file.
exclude = []

[rules]
# Where the rules are: one <rule>.dl file per rule.
dir = ".anvil/rules"
# Rules whose violations are reported, but don't fail `anvil check`.
warn = []
# Rules that aren't run.
off = []
"#;

const NO_MODULE_CYCLES: &str = r"% Modules must not depend on each other in a cycle.
%
% None of a cycle's modules can be understood, tested or moved without the
% others. Move what they share into a module they all depend on.
scc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _),
defined_at(Module, File, Line)
";

/// Writes what's missing, and says what it wrote.
pub fn run(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let config = root.join(anvil_check::config::FILE);
    if config.exists() {
        println!("{} exists; left as it is.", config.display());
    } else {
        std::fs::write(&config, CONFIG)?;
        println!("Wrote {}.", config.display());
    }
    let rules = root.join(anvil_check::config::DEFAULT_RULES_DIR);
    let rule = rules.join("no-module-cycles.dl");
    if rule.exists() {
        println!("{} exists; left as it is.", rule.display());
    } else {
        std::fs::create_dir_all(&rules)?;
        std::fs::write(&rule, NO_MODULE_CYCLES)?;
        println!("Wrote {}.", rule.display());
    }
    Ok(())
}
