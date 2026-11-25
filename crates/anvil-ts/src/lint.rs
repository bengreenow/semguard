//! oxlint, embedded: what it finds in a file are facts, `ts:lint(File, Line, Rule)`, with
//! the rule named as a `.oxlintrc.json` names it (`typescript/no-explicit-any`).
//!
//! Which rules run is what oxlint would run in the project (its `.oxlintrc.json` at the
//! root, else oxlint's defaults: the correctness rules) and the rules anvil's rules name.
//! A file is linted as it's extracted, from the same parse.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use oxc_allocator::Allocator;
use oxc_linter::{
    ConfigStore, ConfigStoreBuilder, ContextSubHost, ContextSubHostOptions, ExternalPluginStore,
    LintFilter, LintFilterKind, LintOptions, LintPlugins, Linter, Message, ModuleRecord, Oxlintrc,
};
use oxc_parser::ParseOptions;
use oxc_semantic::Semantic;
use rustc_hash::FxHashMap;

/// The oxc release the linter is: the tag `Cargo.toml` takes it and every oxc crate from.
/// Findings of another release are found again.
pub const OXC: &str = "crates_v0.160.0";

/// The file oxlint reads its configuration from, at the project's root.
pub const CONFIG: &str = ".oxlintrc.json";

/// How a file is parsed, linted or not: as oxlint parses it, so its facts don't depend on
/// whether it's linted.
pub(crate) fn parse_options() -> ParseOptions {
    ParseOptions {
        parse_regular_expression: true,
        allow_return_outside_function: true,
        ..ParseOptions::default()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LintError {
    #[error(
        "`{name}` isn't one of oxlint's rules (they're named `plugin/rule`, as `typescript/no-explicit-any`)"
    )]
    UnknownRule { name: String },
    #[error("{}: {message}", path.display())]
    Config { path: PathBuf, message: String },
}

/// The configuration oxlint reads: the project's, as its text.
pub struct Config<'a> {
    pub path: &'a Path,
    pub text: &'a str,
}

/// oxlint, configured for one project.
pub struct Lint {
    linter: Linter,
    key: String,
}

impl Lint {
    /// oxlint as `config` (the project's `.oxlintrc.json`, if it has one) configures it,
    /// with the rules `named` (`plugin/rule`) on too.
    ///
    /// # Errors
    /// If a rule named isn't oxlint's, or the configuration isn't valid.
    pub fn new(config: Option<&Config<'_>>, named: &[String]) -> Result<Self, LintError> {
        let invalid = |path: &Path, message: String| LintError::Config {
            path: path.to_path_buf(),
            message,
        };
        let mut plugins = ExternalPluginStore::default();
        let mut builder = match config {
            Some(config) => {
                let mut oxlintrc = Oxlintrc::from_string(config.text)
                    .map_err(|err| invalid(config.path, err.to_string()))?;
                // What `extends` names is found next to it.
                oxlintrc.path = config.path.to_path_buf();
                ConfigStoreBuilder::from_oxlintrc(false, oxlintrc, None, &mut plugins, None)
                    .map_err(|err| invalid(config.path, err.to_string()))?
            }
            None => ConfigStoreBuilder::default(),
        };
        let known = &*KNOWN;
        let mut named: Vec<&String> = named.iter().collect();
        named.sort_unstable();
        named.dedup();
        for name in &named {
            let Some(&(plugin, rule)) = known.get(name.as_str()) else {
                return Err(LintError::UnknownRule {
                    name: (*name).clone(),
                });
            };
            let enabled = builder.plugins() | LintPlugins::try_from(plugin).unwrap_or_default();
            builder = builder
                .with_builtin_plugins(enabled)
                .with_filter(&LintFilter::warn(LintFilterKind::Rule(
                    Cow::Borrowed(plugin),
                    Cow::Borrowed(rule),
                )));
        }
        let path = config.map_or(Path::new(CONFIG), |config| config.path);
        let built = builder
            .build(&mut plugins)
            .map_err(|err| invalid(path, err.to_string()))?;
        let store = ConfigStore::new(built, FxHashMap::default(), plugins);
        let key = format!(
            "oxlint {OXC}\nrules {}\nconfig {}",
            named
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            config.map_or("none", |config| config.text),
        );
        Ok(Self {
            linter: Linter::new(LintOptions::default(), store, None),
            key,
        })
    }

    /// What decides what's found: oxc's release, the rules named, and the configuration.
    /// Files linted under another key are linted again.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// What oxlint finds in the file at `path` (from the project's root), each with the
    /// byte offset it starts at and its rule.
    pub(crate) fn run<'a>(
        &self,
        path: &str,
        semantic: Semantic<'a>,
        module_record: &oxc_syntax::module_record::ModuleRecord<'a>,
        allocator: &'a Allocator,
    ) -> Vec<(u32, String)> {
        let path = Path::new(path);
        let record = Arc::new(ModuleRecord::new(path, module_record, &semantic));
        let host = ContextSubHost::new(semantic, record, 0, ContextSubHostOptions::default());
        self.linter
            .run(path, vec![host], allocator)
            .iter()
            .filter_map(finding)
            .collect()
    }
}

/// A message's start and rule, as `plugin/rule`; none for one that isn't a rule's.
fn finding(message: &Message) -> Option<(u32, String)> {
    let code = &message.error.code;
    let (scope, number) = (code.scope.as_ref()?, code.number.as_ref()?);
    Some((message.span.start, format!("{scope}/{number}")))
}

/// Every rule oxlint has, by the name its findings carry (its plugin as a configuration
/// names it, and its name), with its plugin and name as `oxc_linter` has them.
static KNOWN: LazyLock<FxHashMap<String, (&'static str, &'static str)>> = LazyLock::new(|| {
    oxc_linter::rules::RULES
        .iter()
        .map(|rule| {
            let (plugin, name) = (rule.plugin_name(), rule.name());
            (format!("{}/{name}", display(plugin)), (plugin, name))
        })
        .collect()
});

/// Every rule oxlint has, as `ts:lint` names it: `typescript/no-explicit-any`.
pub fn rules() -> impl Iterator<Item = &'static str> {
    KNOWN.keys().map(String::as_str)
}

/// Whether oxlint has the rule `name` (`plugin/rule`).
#[must_use]
pub fn has_rule(name: &str) -> bool {
    KNOWN.contains_key(name)
}

/// A plugin's name as findings carry it (`oxc_linter`'s `plugin_display_name`).
fn display(plugin: &str) -> &str {
    match plugin {
        "jsx_a11y" => "jsx-a11y",
        "react_perf" => "react-perf",
        "nextjs" => "next",
        _ => plugin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_named_as_their_findings_are() {
        for name in [
            "eslint/no-debugger",
            "typescript/no-explicit-any",
            "jsx-a11y/alt-text",
            "react/jsx-key",
            "unicorn/no-null",
        ] {
            assert!(has_rule(name), "{name}");
        }
    }

    #[test]
    fn a_rule_oxlint_doesnt_have_is_an_error() {
        let named = ["typescript/no-explicit-anything".to_owned()];
        let err = Lint::new(None, &named).err().expect("an error");
        assert!(err.to_string().contains("no-explicit-anything"), "{err}");
    }

    #[test]
    fn the_key_is_what_decides_the_findings() {
        let a = Lint::new(None, &["typescript/no-explicit-any".to_owned()]).unwrap();
        let b = Lint::new(None, &[]).unwrap();
        let c = Lint::new(
            Some(&Config {
                path: Path::new("/p/.oxlintrc.json"),
                text: "{}",
            }),
            &[],
        )
        .unwrap();
        assert_ne!(a.key(), b.key());
        assert_ne!(b.key(), c.key());
    }
}
