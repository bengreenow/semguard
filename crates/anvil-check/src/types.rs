//! Type facts: what each method call calls (`rust:method_target`), from rust-analyzer, for
//! the rules that read them (RFD0003, "Types").

use std::collections::HashMap;
use std::path::Path;

use anvil_cache::{CacheDir, Digest, Home, Inputs, ProjectId};
use anvil_graph::{FactSet, FactValue};
use anvil_scip::{Call, Defined, MethodTarget, Scip, ScipError};

/// The relation type facts are.
pub const RELATION: &str = "rust:method_target";

/// Where kept type facts are, if anywhere: the project's cache.
pub struct Keep<'a> {
    pub home: &'a Home,
    pub project: &'a ProjectId,
}

/// The tree to index, and where rust-analyzer builds its build scripts and proc macros:
/// for a base revision's tree, the project's `target`, which has its dependencies built
/// (cargo tells the base's own crates apart by their paths); for the project's, where
/// cargo would, as an editor does.
pub struct Tree<'a> {
    pub root: &'a Path,
    pub target_dir: Option<&'a Path>,
}

/// Type facts as kept: one file per tree, holding the key of what they were computed from.
#[derive(serde::Serialize, serde::Deserialize)]
struct Kept<Targets> {
    key: Digest,
    targets: Targets,
}

/// What rust-analyzer reads that anvil doesn't, and changes what it finds: which versions of
/// the dependencies, which toolchain, and cargo's configuration.
const TOOL_INPUTS: &[&str] = &[
    "Cargo.lock",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".cargo/config.toml",
];

/// What each method call in `facts` calls, in the tree at `tree`: kept from the last check of
/// it, if that read the same inputs with the same rust-analyzer, else from running it.
/// [`TOOL_INPUTS`] are read through `inputs` first, so they're part of that key and the
/// server sees them change.
///
/// # Errors
/// If there is no rust-analyzer, or it fails.
pub fn method_targets(
    tree: &Tree<'_>,
    facts: &FactSet,
    keep: Option<Keep<'_>>,
    inputs: &Inputs,
) -> Result<Vec<MethodTarget>, ScipError> {
    for path in TOOL_INPUTS {
        // A missing one is recorded as missing: its appearing is a change.
        let _ = inputs.read(&tree.root.join(path));
    }
    let rust_analyzer = anvil_scip::rust_analyzer(anvil_cache::rust_analyzer_from_env())?;
    let key = Digest::of_parts([
        inputs.fingerprint().as_ref(),
        anvil_scip::tool_key(&rust_analyzer).as_bytes(),
        env!("CARGO_PKG_VERSION").as_bytes(),
    ]);
    let name = format!(
        "types/{}",
        Digest::of_bytes(tree.root.as_os_str().as_encoded_bytes())
    );
    let dir = keep.and_then(|keep| CacheDir::open(&keep.home.project_cache(keep.project)));
    let kept = dir
        .as_ref()
        .and_then(|dir| dir.read::<Kept<Vec<MethodTarget>>>(&name));
    if let Some(kept) = kept.filter(|kept| kept.key == key) {
        return Ok(kept.targets);
    }
    let scip = Scip::index(&rust_analyzer, tree.root, tree.target_dir)?;
    let targets = anvil_scip::method_targets(&scip, &calls(facts), &defined(facts));
    if let Some(dir) = &dir {
        let targets: &[MethodTarget] = &targets;
        dir.write(&name, &Kept { key, targets });
    }
    Ok(targets)
}

/// Adds `targets` to `facts`.
pub fn insert(facts: &mut FactSet, targets: Vec<MethodTarget>) {
    let rows = targets
        .into_iter()
        .map(|target| {
            vec![
                FactValue::from(target.from.as_str()),
                target.target.as_str().into(),
                target.file.as_str().into(),
                target.line.into(),
            ]
        })
        .collect();
    facts.extend_relation(RELATION, rows);
}

fn text(value: &FactValue) -> Option<&str> {
    match value {
        FactValue::Str(text) => Some(text),
        FactValue::Int(_) => None,
    }
}

fn number(value: &FactValue) -> Option<u32> {
    match value {
        FactValue::Int(number) => u32::try_from(*number).ok(),
        FactValue::Str(_) => None,
    }
}

/// The method calls anvil found.
fn calls(facts: &FactSet) -> Vec<Call> {
    facts
        .get("rust:method_call")
        .iter()
        .filter_map(|row| match row.as_slice() {
            [from, name, file, line] => Some(Call {
                from: text(from)?.to_owned(),
                name: text(name)?.to_owned(),
                file: text(file)?.to_owned(),
                line: number(line)?,
            }),
            _ => None,
        })
        .collect()
}

/// Every symbol of the project by where it's defined and its name.
fn defined(facts: &FactSet) -> HashMap<Defined, String> {
    let names: HashMap<&str, &str> = facts
        .get("symbol")
        .iter()
        .filter_map(|row| match row.as_slice() {
            [symbol, _, name] => Some((text(symbol)?, text(name)?)),
            _ => None,
        })
        .collect();
    facts
        .get("defined_at")
        .iter()
        .filter_map(|row| match row.as_slice() {
            [symbol, file, line] => {
                let symbol = text(symbol)?;
                Some((
                    Defined {
                        file: text(file)?.to_owned(),
                        line: number(line)?,
                        name: (*names.get(symbol)?).to_owned(),
                    },
                    symbol.to_owned(),
                ))
            }
            _ => None,
        })
        .collect()
}
