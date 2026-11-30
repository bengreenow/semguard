//! What every summarized language's extraction shares: the walk's state (the
//! declaration it's in, how deep its control flow nests, which names are its locals),
//! whatever parses the file.

use rustc_hash::FxHashSet;

use crate::summary::{
    Comment, Decl, DeclIx, DeclKind, FileSummary, Import, MemberCall, NameRef, NameUse, Param,
    Part, Site, Unknown,
};

/// Past this depth a file's tree isn't looked in: generated code can nest an expression
/// deeper than a thread's stack allows walking.
const DEEPEST: u32 = 1_000;

/// The lines something is written on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Its first, from 1.
    pub line: u32,
    /// How many.
    pub lines: u32,
    /// Where it starts and ends in the file's text, in bytes.
    pub bytes: (u32, u32),
}

/// What the names a declaration's body binds are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binds {
    /// A type's: its members, declared.
    Members,
    /// A body that runs (a function's, a property's accessors): its locals.
    Locals,
}

/// A declaration being walked: what it nests and the locals it binds.
struct Frame {
    decl: Option<DeclIx>,
    depth: u32,
    /// Whether its body runs (a function's, a property's accessors): names it binds are
    /// locals, not members.
    runs: bool,
    locals: FxHashSet<String>,
}

/// A summary being made, and where the walk is.
pub struct Extractor<'t> {
    pub text: &'t str,
    pub summary: FileSummary,
    /// Where each declaration starts and ends, in bytes: what a construct is in.
    pub decl_bytes: Vec<(u32, u32)>,
    frames: Vec<Frame>,
    /// The constructs the walk is in, innermost last: what [`Self::site`] records is in
    /// the last.
    open: Vec<u32>,
    /// The C# namespace the walk is in.
    pub namespace: Option<String>,
    depth: u32,
}

impl<'t> Extractor<'t> {
    pub fn new(text: &'t str) -> Self {
        Self {
            text,
            summary: FileSummary::default(),
            decl_bytes: Vec::new(),
            frames: vec![Frame {
                decl: None,
                depth: 0,
                runs: false,
                locals: FxHashSet::default(),
            }],
            open: Vec::new(),
            namespace: None,
            depth: 0,
        }
    }

    /// The declaration the walk is in.
    pub fn scope(&self) -> Option<DeclIx> {
        self.frame().decl
    }

    fn frame(&self) -> &Frame {
        self.frames.last().expect("the file's frame is never left")
    }

    fn frame_mut(&mut self) -> &mut Frame {
        self.frames
            .last_mut()
            .expect("the file's frame is never left")
    }

    /// Whether the walk is in a body that runs, where a binding is a local.
    pub fn in_body(&self) -> bool {
        self.frame().runs
    }

    /// The kind of the declaration the walk is in.
    pub fn scope_kind(&self) -> Option<DeclKind> {
        self.scope()
            .map(|decl| self.summary.decls[decl as usize].kind)
    }

    /// Declares `name` written `at`, in the declaration the walk is in.
    pub fn declare(&mut self, kind: DeclKind, name: &str, at: impl Into<Span>) -> DeclIx {
        let at = at.into();
        let ix = DeclIx::try_from(self.summary.decls.len()).unwrap_or(DeclIx::MAX);
        let top = self.scope().is_none();
        self.decl_bytes.push(at.bytes);
        self.summary.decls.push(Decl {
            kind,
            name: name.to_owned(),
            parent: self.scope(),
            namespace: self.namespace.clone().filter(|_| top),
            line: at.line,
            lines: at.lines,
            nesting: 0,
            modifiers: Vec::new(),
            params: Vec::new(),
            returns: None,
        });
        ix
    }

    pub fn decl_mut(&mut self, decl: DeclIx) -> &mut Decl {
        &mut self.summary.decls[decl as usize]
    }

    /// Walks what `walk` walks inside `decl`, whose names are `binds`.
    pub fn inside(&mut self, decl: DeclIx, binds: Binds, walk: impl FnOnce(&mut Self)) {
        self.enter(decl, binds);
        walk(self);
        self.leave();
    }

    /// The walk is inside `decl`, whose names are `binds`, until [`Self::leave`].
    pub fn enter(&mut self, decl: DeclIx, binds: Binds) {
        self.frames.push(Frame {
            decl: Some(decl),
            depth: 0,
            runs: binds == Binds::Locals,
            locals: FxHashSet::default(),
        });
    }

    /// Leaves the declaration [`Self::enter`] entered last.
    pub fn leave(&mut self) {
        assert!(self.frames.len() > 1, "the file's frame is never left");
        self.frames.pop();
    }

    /// Walks what `walk` walks one level of control flow deeper.
    pub fn nested(&mut self, walk: impl FnOnce(&mut Self)) {
        self.deepen();
        walk(self);
        self.undeepen();
    }

    /// The walk is one level of control flow deeper, until [`Self::undeepen`].
    pub fn deepen(&mut self) {
        let frame = self.frame_mut();
        frame.depth += 1;
        let (depth, decl) = (frame.depth, frame.decl);
        if let Some(decl) = decl {
            let nesting = &mut self.decl_mut(decl).nesting;
            *nesting = (*nesting).max(depth);
        }
    }

    /// Undoes the last [`Self::deepen`].
    pub fn undeepen(&mut self) {
        self.frame_mut().depth -= 1;
    }

    /// Whether the walk may look below this depth; the caller walks a child only then,
    /// and calls [`Self::up`] after.
    pub fn down(&mut self) -> bool {
        if self.depth >= DEEPEST {
            return false;
        }
        self.depth += 1;
        true
    }

    pub fn up(&mut self) {
        self.depth -= 1;
    }

    /// Binds `name` as a local of the body the walk is in.
    pub fn bind(&mut self, name: &str) {
        if self.in_body() {
            self.frame_mut().locals.insert(name.to_owned());
        }
    }

    /// Whether `name` is a local or a parameter of a body the walk is in.
    pub fn is_local(&self, name: &str) -> bool {
        self.frames
            .iter()
            .rev()
            .take_while(|frame| frame.runs)
            .any(|frame| frame.locals.contains(name))
    }

    pub fn param(&mut self, decl: DeclIx, name: &str, ty: &str) {
        self.decl_mut(decl).params.push(Param {
            name: name.to_owned(),
            ty: squash(ty),
        });
        self.frame_mut().locals.insert(name.to_owned());
    }

    pub fn name_ref(
        &mut self,
        path: Vec<String>,
        kind: NameUse,
        unknown: Unknown,
        at: impl Into<Span>,
    ) {
        if path.is_empty() || path.iter().any(String::is_empty) {
            return;
        }
        self.summary.refs.push(NameRef {
            scope: self.scope(),
            path,
            kind,
            unknown,
            line: at.into().line,
        });
    }

    pub fn member_call(&mut self, name: &str, at: impl Into<Span>) {
        self.summary.calls.push(MemberCall {
            scope: self.scope(),
            name: name.to_owned(),
            line: at.into().line,
        });
    }

    /// A call of `callee`, as written: `print`, `Greeter.shared.say`, `self.save`, or
    /// `.save` on a value that isn't a name.
    pub fn callee(&mut self, callee: String, arguments: u32, at: impl Into<Span>) {
        self.summary.callees.push(crate::summary::Callee {
            scope: self.scope(),
            callee,
            arguments,
            line: at.into().line,
        });
    }

    /// An argument of a call of `callee` labeled or named `label`.
    pub fn argument(&mut self, callee: &str, label: &str, at: impl Into<Span>) {
        self.summary.arguments.push(crate::summary::Argument {
            scope: self.scope(),
            callee: callee.to_owned(),
            label: label.to_owned(),
            line: at.into().line,
        });
    }

    /// The construct `kind` written `at`, with its `parts` (RFD0018), in the innermost
    /// one the walk is in ([`Self::open`]). Its index in the summary's sites.
    pub fn site(&mut self, kind: &str, at: impl Into<Span>, parts: Vec<Part>) -> u32 {
        let ix = u32::try_from(self.summary.sites.len()).unwrap_or(u32::MAX);
        self.summary.sites.push(Site {
            scope: self.scope(),
            kind: kind.to_owned(),
            line: at.into().line,
            parts,
            outer: self.open.last().copied(),
        });
        ix
    }

    /// The walk is in construct `site` until [`Self::close`]: the constructs it records
    /// there are written in it.
    pub fn open(&mut self, site: u32) {
        self.open.push(site);
    }

    /// Leaves the construct [`Self::open`] opened last.
    pub fn close(&mut self) {
        let closed = self.open.pop();
        debug_assert!(closed.is_some(), "a construct is open");
    }

    pub fn import(&mut self, import: Import) {
        self.summary.imports.push(import);
    }

    /// The summary, with the file's `comments` and where it first fails to parse.
    pub fn finish(mut self, comments: Vec<Comment>, error: Option<String>) -> FileSummary {
        debug_assert!(self.open.is_empty(), "each construct opened is closed");
        self.summary.comments = comments;
        self.summary.error = error;
        self.summary
    }
}

/// `text` with its runs of whitespace one space: a type written over lines is one name.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `name` is written as a type's is: `User`, not `user`.
pub fn is_capitalized(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}
