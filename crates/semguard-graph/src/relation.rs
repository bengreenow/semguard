//! What a relation rules read is: its name, its arguments, and what a fact of it says.

/// A relation rules may read, as semguard documents it: `ref(From, To, Kind, File, Line)`,
/// and what one of its facts says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relation {
    pub name: &'static str,
    /// Its arguments' names, in order, as a rule would bind them.
    pub args: &'static [&'static str],
    /// What a fact of it says, in a sentence or two.
    pub doc: &'static str,
}

impl Relation {
    #[must_use]
    pub const fn new(name: &'static str, args: &'static [&'static str], doc: &'static str) -> Self {
        Self { name, args, doc }
    }

    #[must_use]
    pub const fn arity(&self) -> usize {
        self.args.len()
    }

    /// How a rule reads it: `ref(From, To, Kind, File, Line)`.
    #[must_use]
    pub fn signature(&self) -> String {
        format!("{}({})", self.name, self.args.join(", "))
    }
}
