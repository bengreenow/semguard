//! What a rule's violations do to a check: the project's say, or a pack's.

use serde::{Deserialize, Serialize};

/// What a rule's violations do to a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    /// Fail the check.
    #[serde(rename = "error")]
    Deny,
    /// Are reported, but don't fail the check.
    #[serde(rename = "warning")]
    Warn,
    /// Aren't looked for.
    #[serde(rename = "off")]
    Off,
}

impl Severity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "error",
            Self::Warn => "warning",
            Self::Off => "off",
        }
    }
}
