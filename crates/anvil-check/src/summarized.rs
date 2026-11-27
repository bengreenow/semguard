//! The languages anvil reads by summarizing each file, with `anvil-lang`'s frontends:
//! Swift, C# and Python. Each is checked as its own project: its files, its units, its graph.

use anvil_lang::Frontend;
use anvil_lang_csharp::CSharp;
use anvil_lang_python::Python;
use anvil_lang_swift::Swift;

use crate::config::Languages;
use crate::rules::Language;

/// A frontend anvil checks with: which [`Language`] it is.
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
