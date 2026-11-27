//! rust-analyzer's SCIP index, as anvil facts: what each method call calls.
//!
//! anvil resolves paths itself, but a method call's callee depends on its receiver's type,
//! which only a type checker knows. `rust-analyzer scip` writes an index of every name in
//! the project and what it resolves to; each method call anvil found is matched to the
//! occurrence of its name where the call has it: its file, line and column. A callee in the project is named as anvil
//! names it, by where it's defined; one outside it, by its path (`core::result::Result::
//! unwrap`).

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use anvil_graph::Relation;
use protobuf::Message;
use scip::types::{Index, SymbolRole};

#[derive(Debug, thiserror::Error)]
pub enum ScipError {
    #[error(
        "no rust-analyzer: install it (`rustup component add rust-analyzer`) or set ANVIL_RUST_ANALYZER"
    )]
    Missing,
    #[error("running {program}: {source}")]
    Run { program: PathBuf, source: io::Error },
    #[error("rust-analyzer scip failed: {stderr}")]
    Failed { stderr: String },
    #[error("reading rust-analyzer's index: {0}")]
    Read(String),
}

/// The rust-analyzer to run: `configured` (`ANVIL_RUST_ANALYZER`, or one on `PATH`), else
/// the one rustup chooses for the project at `root`, if it installed one.
///
/// # Errors
/// If there is none.
pub fn rust_analyzer(configured: Option<PathBuf>, root: &Path) -> Result<PathBuf, ScipError> {
    if let Some(path) = configured {
        return Ok(path);
    }
    // In the project's root, so its `rust-toolchain` chooses, as it would for cargo.
    let output = Command::new("rustup")
        .args(["which", "rust-analyzer"])
        .current_dir(root)
        .output()
        .map_err(|_| ScipError::Missing)?;
    if !output.status.success() {
        return Err(ScipError::Missing);
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if path.is_empty() {
        return Err(ScipError::Missing);
    }
    Ok(PathBuf::from(path))
}

/// The relation this crate's facts are: `rust:method_target(From, Target, File, Line)`.
pub const RELATIONS: &[Relation] = &[Relation::new(
    "rust:method_target",
    &["From", "Target", "File", "Line"],
    "The method `From` calls at `File:Line` is `Target` (`sqlx::query::Query::execute`), by rust-analyzer's types. Computed once per change when rust-analyzer is installed.",
)];

/// What identifies a rust-analyzer build: its path, size and modification time. Facts it
/// produced are kept under this, so another build computes them again.
#[must_use]
pub fn tool_key(rust_analyzer: &Path) -> String {
    let meta = std::fs::metadata(rust_analyzer).ok();
    let size = meta.as_ref().map_or(0, std::fs::Metadata::len);
    let modified = meta
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    format!("{}:{size}:{modified}", rust_analyzer.display())
}

/// The project at `root`, indexed by rust-analyzer.
pub struct Scip(Index);

impl Scip {
    /// Runs `rust-analyzer scip` on the project at `root`. rust-analyzer runs the project's
    /// build scripts and proc macros, as `cargo check` does: in `target_dir`, if given,
    /// else where cargo would.
    ///
    /// # Errors
    /// If rust-analyzer can't run or fails, or its index can't be read.
    pub fn index(
        rust_analyzer: &Path,
        root: &Path,
        target_dir: Option<&Path>,
    ) -> Result<Self, ScipError> {
        let dir = tempfile::tempdir().map_err(|err| ScipError::Read(err.to_string()))?;
        let output_path = dir.path().join("index.scip");
        let mut command = Command::new(rust_analyzer);
        command
            .arg("scip")
            .arg(root)
            .arg("--output")
            .arg(&output_path);
        if let Some(target_dir) = target_dir {
            let config = serde_json::json!({ "cargo": { "targetDir": target_dir } });
            let config_path = dir.path().join("config.json");
            std::fs::write(&config_path, config.to_string())
                .map_err(|err| ScipError::Read(err.to_string()))?;
            command.arg("--config-path").arg(config_path);
        }
        let output = command.output().map_err(|source| ScipError::Run {
            program: rust_analyzer.to_path_buf(),
            source,
        })?;
        if !output.status.success() {
            return Err(ScipError::Failed {
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        let bytes = std::fs::read(&output_path).map_err(|err| ScipError::Read(err.to_string()))?;
        Self::parse(&bytes)
    }

    /// An index rust-analyzer wrote.
    ///
    /// # Errors
    /// If it isn't one.
    pub fn parse(bytes: &[u8]) -> Result<Self, ScipError> {
        Index::parse_from_bytes(bytes)
            .map(Self)
            .map_err(|err| ScipError::Read(err.to_string()))
    }
}

/// A method call anvil found: in `from`, of `name`, at `file` (relative to the root), `line`
/// and `column` (in bytes from the line's start, where `name` starts).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Call {
    pub from: String,
    pub name: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// What a method call calls.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct MethodTarget {
    pub from: String,
    pub target: String,
    pub file: String,
    pub line: u32,
}

/// Where a symbol is defined, and its name: how a callee in the project is found among
/// anvil's symbols.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Defined {
    pub file: String,
    pub line: u32,
    pub name: String,
}

/// What each of `calls` calls, as far as the index says: `defined` names a callee in the
/// project by where it's defined.
#[must_use]
pub fn method_targets<S: std::hash::BuildHasher>(
    scip: &Scip,
    calls: &[Call],
    defined: &HashMap<Defined, String, S>,
) -> Vec<MethodTarget> {
    let definitions = definitions(&scip.0);
    let wanted: HashMap<(&str, u32, u32), &Call> = calls
        .iter()
        .map(|call| ((call.file.as_str(), call.line, call.column), call))
        .collect();
    let mut found = HashSet::new();
    for document in &scip.0.documents {
        for occurrence in &document.occurrences {
            if is_definition(occurrence.symbol_roles) || occurrence.symbol.starts_with("local ") {
                continue;
            }
            let [line, column, ..] = occurrence.range[..] else {
                continue;
            };
            let line = u32::try_from(line).unwrap_or(0) + 1;
            let column = u32::try_from(column).unwrap_or(u32::MAX);
            let Some(&call) = wanted.get(&(document.relative_path.as_str(), line, column)) else {
                continue;
            };
            let symbol = Symbol::parse(&occurrence.symbol);
            // A call's name is a function's: a field or variable there is something else.
            if symbol.function() != Some(call.name.as_str()) {
                continue;
            }
            let target = definitions
                .get(occurrence.symbol.as_str())
                .and_then(|at| defined.get(at))
                .cloned()
                .unwrap_or_else(|| symbol.path());
            found.insert(MethodTarget {
                from: call.from.clone(),
                target,
                file: call.file.clone(),
                line: call.line,
            });
        }
    }
    let mut found: Vec<MethodTarget> = found.into_iter().collect();
    found.sort();
    found
}

fn is_definition(roles: i32) -> bool {
    roles & (SymbolRole::Definition as i32) != 0
}

/// Where each symbol the index defines is defined.
fn definitions(index: &Index) -> HashMap<&str, Defined> {
    let mut found = HashMap::new();
    for document in &index.documents {
        for occurrence in &document.occurrences {
            if !is_definition(occurrence.symbol_roles) {
                continue;
            }
            let (Some(&line), Some(name)) = (
                occurrence.range.first(),
                Symbol::parse(&occurrence.symbol).function(),
            ) else {
                continue;
            };
            found.insert(
                occurrence.symbol.as_str(),
                Defined {
                    file: document.relative_path.clone(),
                    line: u32::try_from(line).unwrap_or(0) + 1,
                    name: name.to_owned(),
                },
            );
        }
    }
    found
}

/// A SCIP symbol: `rust-analyzer cargo <package> <version> <descriptors>`.
#[derive(Debug, PartialEq, Eq)]
struct Symbol<'a> {
    package: &'a str,
    descriptors: Vec<Descriptor<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Descriptor<'a> {
    /// `name/`
    Namespace(&'a str),
    /// `name#`
    Type(&'a str),
    /// `[name]`: an impl's self type, then its trait.
    Parameter(&'a str),
    /// `name().`: a function or method.
    Function(&'a str),
    /// `name.`: a field, constant or variant.
    Term(&'a str),
    /// `(name)`, `name:`, `name!`: nothing a path names.
    Other,
}

impl<'a> Symbol<'a> {
    fn parse(symbol: &'a str) -> Self {
        let mut parts = symbol.splitn(5, ' ');
        let _scheme = parts.next();
        let _manager = parts.next();
        let package = parts.next().unwrap_or_default();
        let _version = parts.next();
        let descriptors = parts.next().map_or_default(descriptors);
        Self {
            package,
            descriptors,
        }
    }

    /// The name of the function or method it is, if it is one.
    fn function(&self) -> Option<&'a str> {
        match self.descriptors.last()? {
            Descriptor::Function(name) => Some(name),
            _ => None,
        }
    }

    /// A path a person reads: its crate, modules, type (an impl's self type; its trait if
    /// the self type is a type parameter) and name.
    fn path(&self) -> String {
        let mut segments = vec![self.package.replace('-', "_")];
        let mut descriptors = self.descriptors.iter().peekable();
        while let Some(descriptor) = descriptors.next() {
            match *descriptor {
                Descriptor::Type("impl") => {
                    let mut parameters = Vec::new();
                    while let Some(Descriptor::Parameter(name)) = descriptors.peek() {
                        parameters.push(type_name(name));
                        descriptors.next();
                    }
                    let generic = parameters.first().is_some_and(|ty| {
                        ty.len() == 1 && ty.chars().all(|c| c.is_ascii_uppercase())
                    });
                    match (parameters.first(), parameters.get(1)) {
                        (Some(_), Some(trait_)) if generic => segments.push(trait_.clone()),
                        (Some(ty), _) => segments.push(ty.clone()),
                        _ => {}
                    }
                }
                Descriptor::Namespace(name)
                | Descriptor::Type(name)
                | Descriptor::Function(name)
                | Descriptor::Term(name) => {
                    segments.push(name.to_owned());
                }
                Descriptor::Parameter(_) | Descriptor::Other => {}
            }
        }
        segments.join("::")
    }
}

/// A type as written in a descriptor, without its generic arguments or references:
/// `` `Result<T, E>` `` is `Result`, `&str` is `str`.
fn type_name(written: &str) -> String {
    let written = written
        .trim_start_matches(['&', '*'])
        .trim_start_matches("mut ");
    written
        .split(['<', '['])
        .next()
        .unwrap_or(written)
        .trim()
        .to_owned()
}

/// The descriptors of a symbol, with backticked names (which may hold any character but a
/// backtick, doubled to escape it) unquoted.
fn descriptors(text: &str) -> Vec<Descriptor<'_>> {
    let mut found = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(inner) = rest.strip_prefix('[') {
            let (name, after) = name(inner);
            found.push(Descriptor::Parameter(name));
            rest = after.strip_prefix(']').unwrap_or(after);
            continue;
        }
        if let Some(inner) = rest.strip_prefix('(') {
            let (_, after) = name(inner);
            found.push(Descriptor::Other);
            rest = after.strip_prefix(')').unwrap_or(after);
            continue;
        }
        let (name, after) = name(rest);
        let Some(suffix) = after.chars().next() else {
            break;
        };
        let after = &after[suffix.len_utf8()..];
        match suffix {
            '/' => {
                found.push(Descriptor::Namespace(name));
                rest = after;
            }
            '#' => {
                found.push(Descriptor::Type(name));
                rest = after;
            }
            '.' => {
                found.push(Descriptor::Term(name));
                rest = after;
            }
            '(' => {
                // `name(disambiguator).`
                let close = after.find(").").map_or(after.len(), |at| at + 2);
                found.push(Descriptor::Function(name));
                rest = &after[close..];
            }
            _ => {
                found.push(Descriptor::Other);
                rest = after;
            }
        }
    }
    found
}

/// A name at the start of `text`, backticked or not, and what follows it.
fn name(text: &str) -> (&str, &str) {
    if let Some(quoted) = text.strip_prefix('`') {
        let end = quoted.find('`').unwrap_or(quoted.len());
        return (&quoted[..end], quoted.get(end + 1..).unwrap_or_default());
    }
    let end = text
        .find(['/', '#', '.', '(', ')', '[', ']', ':', '!'])
        .unwrap_or(text.len());
    (&text[..end], &text[end..])
}

#[cfg(test)]
mod tests {
    use scip::types::{Document, Occurrence};

    use super::*;

    fn occurrence(line: i32, column: i32, symbol: &str, definition: bool) -> Occurrence {
        let mut occurrence = Occurrence::new();
        occurrence.range = vec![line - 1, column, column + 7];
        occurrence.symbol = symbol.to_owned();
        if definition {
            occurrence.symbol_roles = SymbolRole::Definition as i32;
        }
        occurrence
    }

    const STORE: &str = "rust-analyzer cargo demo 0.1.0 impl#[Store]execute().";
    const LOG: &str = "rust-analyzer cargo demo 0.1.0 impl#[Log]execute().";
    const UNWRAP: &str = "rust-analyzer cargo core https://x result/impl#[`Result<T, E>`]unwrap().";

    fn index() -> Scip {
        let mut document = Document::new();
        "src/lib.rs".clone_into(&mut document.relative_path);
        document.occurrences = vec![
            occurrence(4, 11, STORE, true),
            occurrence(10, 11, LOG, true),
            occurrence(14, 10, STORE, false),
            occurrence(15, 8, LOG, false),
            occurrence(15, 20, "rust-analyzer cargo demo 0.1.0 Log#execute.", false),
            occurrence(16, 10, UNWRAP, false),
        ];
        let mut index = Index::new();
        index.documents.push(document);
        Scip::parse(&index.write_to_bytes().unwrap()).unwrap()
    }

    fn call(name: &str, line: u32, column: u32) -> Call {
        Call {
            from: "demo::run".to_owned(),
            name: name.to_owned(),
            file: "src/lib.rs".to_owned(),
            line,
            column,
        }
    }

    #[test]
    fn a_method_call_is_matched_to_what_its_receiver_s_type_has() {
        let defined: HashMap<Defined, String> = [
            (("src/lib.rs", 4), "demo::Store::execute"),
            (("src/lib.rs", 10), "demo::Log::execute"),
        ]
        .into_iter()
        .map(|((file, line), symbol)| {
            let at = Defined {
                file: file.to_owned(),
                line,
                name: "execute".to_owned(),
            };
            (at, symbol.to_owned())
        })
        .collect();
        let calls = [
            call("execute", 14, 10),
            call("execute", 15, 8),
            call("unwrap", 16, 10),
            // No occurrence where this one is; the field `execute` on line 15 isn't it.
            call("execute", 16, 30),
            call("execute", 15, 20),
        ];
        let found: Vec<(String, u32)> = method_targets(&index(), &calls, &defined)
            .into_iter()
            .map(|target| (target.target, target.line))
            .collect();
        assert_eq!(
            found,
            [
                ("core::result::Result::unwrap".to_owned(), 16),
                ("demo::Log::execute".to_owned(), 15),
                ("demo::Store::execute".to_owned(), 14),
            ],
            "a field of the same name is no method; a call with no occurrence has no target"
        );
    }

    #[test]
    fn a_symbol_reads_as_a_path() {
        let path = |symbol: &str| Symbol::parse(symbol).path();
        assert_eq!(
            path(
                "rust-analyzer cargo core https://github.com/rust-lang/rust/library/core result/impl#[`Result<T, E>`]unwrap()."
            ),
            "core::result::Result::unwrap"
        );
        assert_eq!(
            path(
                "rust-analyzer cargo core https://github.com/rust-lang/rust/library/core option/impl#[`Option<T>`]unwrap()."
            ),
            "core::option::Option::unwrap"
        );
        assert_eq!(
            path("rust-analyzer cargo anvil-server 0.1.0 lock/impl#[ServerLock]acquire()."),
            "anvil_server::lock::ServerLock::acquire"
        );
        assert_eq!(
            path(
                "rust-analyzer cargo core https://github.com/rust-lang/rust/library/core cmp/PartialEq#ne()."
            ),
            "core::cmp::PartialEq::ne"
        );
        assert_eq!(
            path(
                "rust-analyzer cargo alloc https://github.com/rust-lang/rust/library/alloc string/impl#[T][ToString]to_string()."
            ),
            "alloc::string::ToString::to_string"
        );
        assert_eq!(
            path(
                "rust-analyzer cargo alloc https://github.com/rust-lang/rust/library/alloc str/impl#[str][ToOwned]to_owned()."
            ),
            "alloc::str::str::to_owned"
        );
        assert_eq!(
            Symbol::parse("rust-analyzer cargo std https://x fs/remove_file().").function(),
            Some("remove_file")
        );
        assert_eq!(
            Symbol::parse("rust-analyzer cargo anvil 0.1.0 main/Args#root.").function(),
            None
        );
    }
}
