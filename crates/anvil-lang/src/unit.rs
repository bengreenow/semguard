//! What compiles a set of a language's files, and where it is.

/// What compiles a set of files: a Swift module, a C# project, a Python source root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// `swift:Sources/App`, `cs:src/App`, `py:src`.
    pub id: String,
    /// `App`: a Swift module's name, a C# project's file's, a source root's directory's.
    pub name: String,
    /// Its directory, from the root: `.` for the root.
    pub dir: String,
}

/// Where a unit is, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Its directory, from the root: `.` for the root.
    pub dir: String,
    pub name: String,
}

impl Place {
    pub fn new(dir: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            dir: dir.into(),
            name: name.into(),
        }
    }
}
