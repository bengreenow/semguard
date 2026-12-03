//! The languages semguard reads with their tree-sitter grammars (RFD0016), each a feature-gated module
//! in `semguard-langs` behind a `lang-<lang>` feature. They're listed once, in
//! [`each_grammar!`]: this module makes [`Grammar`] of the list, and
//! [`crate::summarized`] what a check does with each one's frontend.

use semguard_graph::Relation;
use serde::{Deserialize, Deserializer};

/// Every grammar semguard may be built with, given to `$then!` as
/// `Variant: frontend, "id", "Name", "feature", ["manifest", ...];`.
macro_rules! each_grammar {
    ($then:ident) => {
        $then! {
            Go: semguard_langs::go::Frontend, "go", "Go", "lang-go", ["go.mod", "go.work"];
            Java: semguard_langs::java::Frontend, "java", "Java", "lang-java", ["pom.xml", "build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"];
            Php: semguard_langs::php::Frontend, "php", "PHP", "lang-php", ["composer.json", "composer.lock", "*.php"];
            Ruby: semguard_langs::ruby::Frontend, "ruby", "Ruby", "lang-ruby", ["Gemfile", "Gemfile.lock", "Rakefile", "*.gemspec", "*.rb"];
            Bash: semguard_langs::bash::Frontend, "bash", "Bash", "lang-bash", [".shellcheckrc", "*.sh", "*.bash"];
            Kotlin: semguard_langs::kotlin::Frontend, "kotlin", "Kotlin", "lang-kotlin", ["build.gradle.kts", "settings.gradle.kts", "build.gradle", "pom.xml", "*.kt"];
            Ocaml: semguard_langs::ocaml::Frontend, "ocaml", "OCaml", "lang-ocaml", ["dune-project", "dune", "*.opam", "*.ml"];
            Erlang: semguard_langs::erlang::Frontend, "erlang", "Erlang", "lang-erlang", ["rebar.config", "erlang.mk", "*.erl"];
            Elixir: semguard_langs::elixir::Frontend, "elixir", "Elixir", "lang-elixir", ["mix.exs", "*.ex"];
            Haskell: semguard_langs::haskell::Frontend, "haskell", "Haskell", "lang-haskell", ["stack.yaml", "cabal.project", "package.yaml", "*.cabal", "*.hs"];
            Lean: semguard_langs::lean::Frontend, "lean", "Lean", "lang-lean", ["lakefile.lean", "lakefile.toml", "lean-toolchain", "*.lean"];
            Zig: semguard_langs::zig::Frontend, "zig", "Zig", "lang-zig", ["build.zig", "build.zig.zon", "*.zig"];
            Lua: semguard_langs::lua::Frontend, "lua", "Lua", "lang-lua", [".luacheckrc", ".luarc.json", "*.lua"];
            Proto: semguard_langs::proto::Frontend, "proto", "Protobuf", "lang-proto", ["buf.yaml", "buf.gen.yaml", "*.proto"];
            Gleam: semguard_langs::gleam::Frontend, "gleam", "Gleam", "lang-gleam", ["gleam.toml", "*.gleam"];
            Julia: semguard_langs::julia::Frontend, "julia", "Julia", "lang-julia", ["Project.toml", "*.jl"];
            Nix: semguard_langs::nix::Frontend, "nix", "Nix", "lang-nix", ["flake.nix", "default.nix", "shell.nix", "*.nix"];
            Odin: semguard_langs::odin::Frontend, "odin", "Odin", "lang-odin", ["ols.json", "*.odin"];
            Datalog: semguard_langs::datalog::Frontend, "datalog", "Datalog", "lang-datalog", ["*.dl"];
            Prolog: semguard_langs::prolog::Frontend, "prolog", "Prolog", "lang-prolog", ["pack.pl", "*.pl", "*.pro"];
            Rescript: semguard_langs::rescript::Frontend, "rescript", "ReScript", "lang-rescript", ["rescript.json", "bsconfig.json", "*.res"];
            Sql: semguard_langs::sql::Frontend, "sql", "SQL", "lang-sql", ["*.sql"];
            Spock: semguard_langs::spock::Frontend, "spock", "Spock", "lang-spock", ["*.spock"];
            Toml: semguard_langs::toml::Frontend, "toml", "TOML", "lang-toml", [];
            Yaml: semguard_langs::yaml::Frontend, "yaml", "YAML", "lang-yaml", [];
            Json: semguard_langs::json::Frontend, "json", "JSON", "lang-json", [];
            Zsh: semguard_langs::zsh::Frontend, "zsh", "Zsh", "lang-zsh", [".zshrc", "*.zsh"];
            C: semguard_langs::c::Frontend, "c", "C", "lang-c", ["*.c", "*.h"];
            Cpp: semguard_langs::cpp::Frontend, "cpp", "C++", "lang-cpp", ["*.cpp", "*.cc", "*.cxx", "*.hpp"];
            Gdscript: semguard_langs::gdscript::Frontend, "gdscript", "GDScript", "lang-gdscript", ["project.godot", "*.gd"];
            Verse: semguard_langs::verse::Frontend, "verse", "Verse", "lang-verse", ["*.verse", "*.uefnproject"];
            Asm: semguard_langs::asm::Frontend, "asm", "Assembly", "lang-asm", ["*.asm", "*.s", "*.S"];
            Carbon: semguard_langs::carbon::Frontend, "carbon", "Carbon", "lang-carbon", ["*.carbon"];
            Clojure: semguard_langs::clojure::Frontend, "clojure", "Clojure", "lang-clojure", ["deps.edn", "project.clj", "shadow-cljs.edn", "*.clj"];
            Crystal: semguard_langs::crystal::Frontend, "crystal", "Crystal", "lang-crystal", ["shard.yml", "*.cr"];
            D: semguard_langs::d::Frontend, "d", "D", "lang-d", ["dub.json", "dub.sdl", "*.d"];
            Dart: semguard_langs::dart::Frontend, "dart", "Dart", "lang-dart", ["pubspec.yaml", "*.dart"];
            Fsharp: semguard_langs::fsharp::Frontend, "fsharp", "F#", "lang-fsharp", ["*.fsproj", "*.fs", "*.fsx"];
            Fortran: semguard_langs::fortran::Frontend, "fortran", "Fortran", "lang-fortran", ["fpm.toml", "*.f90", "*.f95", "*.for"];
            Make: semguard_langs::make::Frontend, "make", "Makefile", "lang-make", [];
            Mojo: semguard_langs::mojo::Frontend, "mojo", "Mojo", "lang-mojo", ["mojoproject.toml", "*.mojo"];
            Objc: semguard_langs::objc::Frontend, "objc", "Objective-C", "lang-objc", ["*.m", "*.mm"];
            Perl: semguard_langs::perl::Frontend, "perl", "Perl", "lang-perl", ["cpanfile", "Makefile.PL", "Build.PL", "*.pm", "*.perl"];
            Pony: semguard_langs::pony::Frontend, "pony", "Pony", "lang-pony", ["corral.json", "*.pony"];
            Wasm: semguard_langs::wasm::Frontend, "wasm", "WebAssembly", "lang-wasm", ["*.wat", "*.wast"];
        }
    };
}
pub(crate) use each_grammar;

macro_rules! grammar_enum {
    ($($variant:ident: $frontend:ty, $id:literal, $name:literal, $feature:literal, [$($manifest:literal),* $(,)?];)*) => {
        /// A language semguard reads with its tree-sitter grammar.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Grammar {
            $(#[cfg(feature = $feature)] $variant,)*
        }

        impl Grammar {
            /// Every grammar this build has.
            pub const ALL: &'static [Self] = &[$(#[cfg(feature = $feature)] Self::$variant,)*];

            /// Its name, as a program says it, in `semguard.toml` and as its pack's: `go`.
            #[must_use]
            pub const fn id(self) -> &'static str {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => $id,)*
                }
            }

            /// Its name, as a person says it: `Go`.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => $name,)*
                }
            }

            /// The files at a project's root that say it's written in it: `go.mod`.
            #[must_use]
            pub const fn manifests(self) -> &'static [&'static str] {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => &[$($manifest),*],)*
                }
            }

            /// Its syntax relations.
            #[must_use]
            pub const fn syntax(self) -> &'static [Relation] {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => <$frontend as semguard_lang::Frontend>::SYNTAX,)*
                }
            }

            /// The prefix of its relations: `go`.
            #[must_use]
            pub const fn prefix(self) -> &'static str {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => <$frontend as semguard_lang::Frontend>::PREFIX,)*
                }
            }

            /// Directory names this grammar never looks in.
            #[must_use]
            pub const fn skipped(self) -> &'static [&'static str] {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => <$frontend as semguard_lang::Frontend>::SKIPPED,)*
                }
            }

            /// Whether `path` is one of its files.
            #[must_use]
            pub fn reads(self, path: &str) -> bool {
                // A tuple, so `path` is used in a build without grammars.
                match (self, path) {
                    $(#[cfg(feature = $feature)] (Self::$variant, path) => <$frontend as semguard_lang::Frontend>::reads(path),)*
                }
            }

            /// The key of the cache of its summaries.
            #[must_use]
            pub fn extractor_key(self) -> String {
                match self {
                    $(#[cfg(feature = $feature)] Self::$variant => semguard_lang::extractor_key::<$frontend>(),)*
                }
            }
        }
    };
}

each_grammar!(grammar_enum);

impl Grammar {
    /// The grammar named `id`, if this build has it.
    #[must_use]
    pub fn of_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|grammar| grammar.id() == id)
    }

    /// Whether `relation` is its syntax.
    #[must_use]
    pub fn is_syntax(self, relation: &str) -> bool {
        self.syntax().iter().any(|r| r.name == relation)
    }

    /// Whether a rule that reads its syntax one file at a time may read `relation`.
    #[must_use]
    pub fn of_a_file(self, relation: &str) -> bool {
        self.is_syntax(relation) || semguard_lang::facts::OF_A_FILE.contains(&relation)
    }
}

impl<'de> Deserialize<'de> for Grammar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::of_id(&id).ok_or_else(|| {
            let known: Vec<&str> = ["rust", "typescript", "swift", "csharp", "python"]
                .into_iter()
                .chain(Self::ALL.iter().map(|g| g.id()))
                .collect();
            serde::de::Error::custom(format!(
                "unknown language `{id}`; this build reads {}",
                known.join(", ")
            ))
        })
    }
}

/// A set of grammars. A build has fewer than 128: `Grammar::ALL`'s test says so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Grammars(u128);

impl Grammars {
    #[must_use]
    pub fn has(self, grammar: Grammar) -> bool {
        self.0 & bit(grammar) != 0
    }

    pub fn insert(&mut self, grammar: Grammar) {
        self.0 |= bit(grammar);
    }

    /// The grammars it has, in [`Grammar::ALL`]'s order.
    pub fn iter(self) -> impl Iterator<Item = Grammar> {
        Grammar::ALL.iter().copied().filter(move |g| self.has(*g))
    }
}

/// `grammar`'s bit in a [`Grammars`]: its place in [`Grammar::ALL`], which its
/// discriminant is, as the variants this build doesn't have aren't there.
fn bit(grammar: Grammar) -> u128 {
    1 << (grammar as u8)
}

impl FromIterator<Grammar> for Grammars {
    fn from_iter<I: IntoIterator<Item = Grammar>>(iter: I) -> Self {
        let mut set = Self::default();
        for grammar in iter {
            set.insert(grammar);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::{Grammar, Grammars};

    #[test]
    fn each_grammar_has_its_own_bit() {
        assert!(Grammar::ALL.len() < 128);
        for (at, grammar) in Grammar::ALL.iter().enumerate() {
            assert_eq!(*grammar as usize, at);
            let set: Grammars = [*grammar].into_iter().collect();
            assert_eq!(set.iter().collect::<Vec<_>>(), [*grammar]);
        }
    }
}
