//! What `extract` and `body` both read from `syn`'s trees.

use proc_macro2::Span;

use crate::summary::RustPath;

/// The line a span starts on.
pub fn line(span: Span) -> u32 {
    u32::try_from(span.start().line).unwrap_or(u32::MAX)
}

/// `text` with its runs of whitespace one space.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The line a span ends on.
pub fn line_end(span: Span) -> u32 {
    u32::try_from(span.end().line).unwrap_or(u32::MAX)
}

/// A path as written, without its generic arguments.
pub fn rust_path(path: &syn::Path) -> RustPath {
    RustPath {
        global: path.leading_colon.is_some(),
        segments: path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect(),
    }
}
