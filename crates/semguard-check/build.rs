//! Embeds the rule packs in `packs/` (RFD0010): each `packs/<pack>/` has a `pack.toml`,
//! `rules/*.dl` and maybe `lib/*.dl`. A `pack.toml` is read here, so a pack that names a
//! field semguard doesn't know, or a rule it doesn't have, fails the build.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// A `pack.toml`, as `semguard_check::packs::Manifest` has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    summary: String,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    warn: Vec<String>,
    #[serde(default)]
    off: Vec<String>,
    #[serde(default)]
    expects: Vec<String>,
}

fn main() {
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let local_packs = crate_dir.join("packs");
    let packs = if local_packs.is_dir() {
        local_packs
    } else {
        crate_dir.join("../../packs")
    };
    println!("cargo:rerun-if-changed={}", packs.display());
    let mut out =
        String::from("/// Every pack semguard ships, by name.\nstatic PACKS: &[Pack] = &[\n");
    for pack in sorted(&packs, Path::is_dir) {
        embed(&pack, &mut out);
    }
    out.push_str("];\n");
    let path = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it")).join("packs.rs");
    std::fs::write(path, out).expect("OUT_DIR is writable");
}

/// Adds the pack at `pack` to `out`, as a `Pack`.
fn embed(pack: &Path, out: &mut String) {
    println!("cargo:rerun-if-changed={}", pack.display());
    let name = pack
        .file_name()
        .and_then(|n| n.to_str())
        .expect("a pack's name");
    let manifest_path = pack.join("pack.toml");
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    let text = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|err| panic!("{}: {err}", manifest_path.display()));
    let manifest: Manifest =
        toml::from_str(&text).unwrap_or_else(|err| panic!("{}: {err}", manifest_path.display()));
    let rules = files(&pack.join("rules"));
    for named in manifest.warn.iter().chain(&manifest.off) {
        assert!(
            rules.iter().any(|(stem, _)| stem == named),
            "{} names `{named}`, which isn't one of its rules",
            manifest_path.display()
        );
    }
    let expects: Vec<(String, usize)> = manifest
        .expects
        .iter()
        .map(|input| {
            let (relation, arity) = input.rsplit_once('/').unwrap_or_else(|| {
                panic!(
                    "{}: expected relation `{input}` isn't `relation/arity`",
                    manifest_path.display()
                )
            });
            let arity = arity.parse().unwrap_or_else(|_| {
                panic!(
                    "{}: expected relation `{input}`'s arity isn't a number",
                    manifest_path.display()
                )
            });
            (relation.to_owned(), arity)
        })
        .collect();
    let _ = writeln!(
        out,
        "    Pack {{\n        name: {name:?},\n        manifest: Manifest {{\n            \
         summary: {:?},\n            languages: &{:?},\n            sources: &{:?},\n            \
         warn: &{:?},\n            off: &{:?},\n            expects: &{:?},\n        }},",
        manifest.summary,
        manifest.languages,
        manifest.sources,
        manifest.warn,
        manifest.off,
        expects
    );
    for (kind, files) in [("rules", rules), ("lib", files(&pack.join("lib")))] {
        let _ = writeln!(out, "        {kind}: &[");
        for (stem, file) in files {
            let _ = writeln!(
                out,
                "            ({stem:?}, include_str!({:?})),",
                file.display().to_string()
            );
        }
        let _ = writeln!(out, "        ],");
    }
    let _ = writeln!(out, "    }},");
}

/// The `.dl` files of `dir`, by name, each with its path.
fn files(dir: &Path) -> Vec<(String, PathBuf)> {
    sorted(dir, |path| path.extension().is_some_and(|e| e == "dl"))
        .into_iter()
        .map(|file| {
            println!("cargo:rerun-if-changed={}", file.display());
            let stem = file.file_stem().and_then(|s| s.to_str()).expect("a name");
            (stem.to_owned(), file)
        })
        .collect()
}

/// The entries of `dir` that `keep` keeps, sorted; none if it doesn't exist.
fn sorted(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| keep(path))
        .collect();
    found.sort();
    found
}
