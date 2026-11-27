//! Rule packs: rules anvil ships, which a project turns on in `anvil.toml` (RFD0010).
//!
//! ```toml
//! [rules]
//! packs = ["rust", "structure"]
//! deny = ["rust/no-unwrap"]
//! off = ["structure/long-files"]
//! ```
//!
//! A pack's rule is named `<pack>/<rule>`. Its severity is the project's if `anvil.toml`
//! names it, else the pack's (`warn` or `off` in its `pack.toml`), else an error. A pack's library
//! is added to the project's while the pack is on; its relations are named after the pack
//! (`rust_test_code`), so they don't meet a project's.

use serde::Deserialize;

use crate::severity::Severity;

/// A pack as the binary embeds it.
#[derive(Debug)]
pub struct Embedded {
    pub name: &'static str,
    /// Its `pack.toml`.
    pub manifest: &'static str,
    /// Each rule's name and source.
    pub rules: &'static [(&'static str, &'static str)],
    /// Each library file's name and source.
    pub lib: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/packs.rs"));

/// What a pack's `pack.toml` says.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// What the pack is for, in a line.
    pub summary: String,
    /// The languages its rules read, if they're any language's.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Where its rules come from: the skills, guides and agent rules they state.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Its rules that warn unless the project says otherwise: heuristics, and rules a
    /// project adopts as a direction.
    #[serde(default)]
    pub warn: Vec<String>,
    /// Its rules that are off unless the project turns them on (`rules.deny` or
    /// `rules.warn`): one project's taste, not every project's.
    #[serde(default)]
    pub off: Vec<String>,
}

impl Manifest {
    /// What a rule of the pack does unless the project says otherwise.
    #[must_use]
    pub fn severity(&self, rule: &str) -> Severity {
        if self.off.iter().any(|off| off == rule) {
            Severity::Off
        } else if self.warn.iter().any(|warn| warn == rule) {
            Severity::Warn
        } else {
            Severity::Deny
        }
    }
}

/// A pack, with its manifest read.
#[derive(Debug)]
pub struct Pack {
    pub embedded: &'static Embedded,
    pub manifest: Manifest,
}

impl Pack {
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.embedded.name
    }

    /// Where the pack's file `kind/name.dl` is shown to be, as anvil's own:
    /// `<anvil>/packs/rust/rules/no-unwrap.dl`.
    #[must_use]
    pub fn path(&self, kind: &str, name: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(format!("<anvil>/packs/{}/{kind}/{name}.dl", self.name()))
    }
}

/// The pack named `name`, if anvil ships one.
///
/// # Panics
/// If its `pack.toml` isn't valid, which a test rules out.
#[must_use]
pub fn find(name: &str) -> Option<Pack> {
    PACKS.iter().find(|pack| pack.name == name).map(read)
}

/// Every pack anvil ships, by name.
#[must_use]
pub fn all() -> Vec<Pack> {
    PACKS.iter().map(read).collect()
}

fn read(embedded: &'static Embedded) -> Pack {
    let manifest = toml::from_str(embedded.manifest)
        .unwrap_or_else(|err| panic!("packs/{}/pack.toml: {err}", embedded.name));
    Pack { embedded, manifest }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_names_only_its_own_rules_in_its_manifest() {
        for pack in all() {
            let names: Vec<&str> = pack.embedded.rules.iter().map(|(name, _)| *name).collect();
            assert!(!names.is_empty(), "{} has no rules", pack.name());
            for named in pack.manifest.warn.iter().chain(&pack.manifest.off) {
                assert!(
                    names.contains(&named.as_str()),
                    "{}/pack.toml names `{named}`, which isn't one of its rules",
                    pack.name()
                );
            }
            let both: Vec<&String> = pack
                .manifest
                .warn
                .iter()
                .filter(|rule| pack.manifest.off.contains(rule))
                .collect();
            assert!(
                both.is_empty(),
                "{}: both warn and off: {both:?}",
                pack.name()
            );
        }
    }

    #[test]
    fn a_packs_rules_are_its_own_by_their_names() {
        let rust = find("rust").expect("anvil ships a Rust pack");
        assert_eq!(
            rust.path("rules", "no-unwrap"),
            std::path::PathBuf::from("<anvil>/packs/rust/rules/no-unwrap.dl")
        );
        assert_eq!(rust.manifest.severity("no-unwrap"), Severity::Warn);
        assert_eq!(rust.manifest.severity("no-dbg"), Severity::Deny);
        assert_eq!(rust.manifest.severity("no-rest-pattern"), Severity::Off);
        assert!(find("rsut").is_none());
    }
}
