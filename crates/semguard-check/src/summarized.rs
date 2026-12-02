//! The languages semguard reads by summarizing each file, with `semguard-lang`'s frontends:
//! Swift, C#, Python and those of [`crate::grammars`]. Each is checked as its own
//! project: its files, its units, its graph.

use semguard_lang::Frontend;
use semguard_lang_csharp::CSharp;
use semguard_lang_python::Python;
use semguard_lang_swift::Swift;

use crate::config::Languages;
use crate::grammars::{Grammar, each_grammar};
use crate::rules::Language;

/// A frontend semguard checks with: which [`Language`] it is.
pub trait Summarizes: Frontend {
    const LANGUAGE: Language;

    /// Whether `languages` has it.
    fn is_read(languages: Languages) -> bool;
}

impl Summarizes for Swift {
    const LANGUAGE: Language = Language::Swift;

    fn is_read(languages: Languages) -> bool {
        languages.swift
    }
}

impl Summarizes for CSharp {
    const LANGUAGE: Language = Language::CSharp;

    fn is_read(languages: Languages) -> bool {
        languages.csharp
    }
}

impl Summarizes for Python {
    const LANGUAGE: Language = Language::Python;

    fn is_read(languages: Languages) -> bool {
        languages.python
    }
}

/// Does something with a frontend: what a check does for each language.
pub trait Visit {
    type Output;

    fn visit<F: Summarizes>(self) -> Self::Output;
}

macro_rules! grammar_frontends {
    ($($variant:ident: $frontend:ty, $id:literal, $name:literal, $feature:literal, [$($manifest:literal),* $(,)?];)*) => {
        impl Grammar {
            /// Does `visitor`'s work with its frontend.
            pub fn visit<V: Visit>(self, visitor: V) -> V::Output {
                // A tuple, so `visitor` is used in a build without grammars.
                match (self, visitor) {
                    $(#[cfg(feature = $feature)] (Self::$variant, visitor) => visitor.visit::<$frontend>(),)*
                }
            }
        }

        $(
            #[cfg(feature = $feature)]
            impl Summarizes for $frontend {
                const LANGUAGE: Language = Language::Grammar(Grammar::$variant);

                fn is_read(languages: Languages) -> bool {
                    languages.grammars.has(Grammar::$variant)
                }
            }
        )*
    };
}

each_grammar!(grammar_frontends);
