//! Rule packs: rules semguard ships, which a project turns on in `semguard.toml` (RFD0010).
//!
//! ```toml
//! [rules]
//! packs = ["rust", "structure"]
//! deny = ["rust/no-unwrap"]
//! off = ["structure/long-files"]
//! ```
//!
//! A pack's rule is named `<pack>/<rule>`. Its severity is the project's if `semguard.toml`
//! names it, else the pack's (`warn` or `off` in its `pack.toml`), else an error. A pack's library
//! is added to the project's while the pack is on; its relations are named after the pack
//! (`rust_test_code`), so they don't meet a project's.

use crate::severity::Severity;

/// A pack, as the binary embeds it: its `pack.toml`, read when semguard is built, and its
/// files.
#[derive(Debug)]
pub struct Pack {
    pub name: &'static str,
    pub manifest: Manifest,
    /// Each rule's name and source.
    pub rules: &'static [(&'static str, &'static str)],
    /// Each library file's name and source.
    pub lib: &'static [(&'static str, &'static str)],
}

/// What a pack's `pack.toml` says. `build.rs` reads it, refusing fields it doesn't know
/// and rules the pack doesn't have.
#[derive(Debug, Clone, Copy)]
pub struct Manifest {
    /// What the pack is for, in a line.
    pub summary: &'static str,
    /// The languages its rules read, if they're any language's.
    pub languages: &'static [&'static str],
    /// Where its rules come from: the skills, guides and agent rules they state.
    pub sources: &'static [&'static str],
    /// Its rules that warn unless the project says otherwise: heuristics, and rules a
    /// project adopts as a direction.
    pub warn: &'static [&'static str],
    /// Its rules that are off unless the project turns them on (`rules.deny` or
    /// `rules.warn`): one project's taste, not every project's.
    pub off: &'static [&'static str],
    /// Relations its rules read that the project writes, in its library, with their
    /// arities: `structure_layer/2`, the layers a project says its modules are in. A
    /// project that writes none has none of their facts.
    pub expects: &'static [(&'static str, usize)],
}

include!(concat!(env!("OUT_DIR"), "/packs.rs"));

impl Manifest {
    /// What a rule of the pack does unless the project says otherwise.
    #[must_use]
    pub fn severity(&self, rule: &str) -> Severity {
        if self.off.contains(&rule) {
            Severity::Off
        } else if self.warn.contains(&rule) {
            Severity::Warn
        } else {
            Severity::Deny
        }
    }
}

impl Pack {
    /// Where the pack's file `kind/name.dl` is shown to be, as semguard's own:
    /// `<semguard>/packs/rust/rules/no-unwrap.dl`.
    #[must_use]
    pub fn path(&self, kind: &str, name: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(format!("<semguard>/packs/{}/{kind}/{name}.dl", self.name))
    }
}

/// The pack named `name`, if semguard ships one.
#[must_use]
pub fn find(name: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|pack| pack.name == name)
}

/// Every pack semguard ships, by name.
#[must_use]
pub const fn all() -> &'static [Pack] {
    PACKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_has_rules_and_names_each_once_in_its_manifest() {
        for pack in all() {
            assert!(!pack.rules.is_empty(), "{} has no rules", pack.name);
            let both: Vec<&&str> = pack
                .manifest
                .warn
                .iter()
                .filter(|rule| pack.manifest.off.contains(rule))
                .collect();
            assert!(
                both.is_empty(),
                "{}: both warn and off: {both:?}",
                pack.name
            );
        }
    }

    #[test]
    fn a_packs_rules_are_its_own_by_their_names() {
        let rust = find("rust").expect("semguard ships a Rust pack");
        assert_eq!(
            rust.path("rules", "no-unwrap"),
            std::path::PathBuf::from("<semguard>/packs/rust/rules/no-unwrap.dl")
        );
        assert_eq!(rust.manifest.severity("no-unwrap"), Severity::Warn);
        assert_eq!(rust.manifest.severity("no-dbg"), Severity::Deny);
        assert_eq!(rust.manifest.severity("no-rest-pattern"), Severity::Off);
        assert!(find("rsut").is_none());
    }
}
