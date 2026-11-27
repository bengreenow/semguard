//! Embeds the rule packs in `packs/` (RFD0010): each `packs/<pack>/` has a `pack.toml`,
//! `rules/*.dl` and maybe `lib/*.dl`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let packs = manifest.join("../../packs");
    println!("cargo:rerun-if-changed={}", packs.display());
    let mut out =
        String::from("/// Every pack anvil ships, by name.\npub static PACKS: &[Embedded] = &[\n");
    for pack in sorted(&packs, Path::is_dir) {
        println!("cargo:rerun-if-changed={}", pack.display());
        let name = pack
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a pack's name");
        let manifest = pack.join("pack.toml");
        assert!(manifest.is_file(), "{} has no pack.toml", pack.display());
        println!("cargo:rerun-if-changed={}", manifest.display());
        let _ = writeln!(
            out,
            "    Embedded {{\n        name: {name:?},\n        manifest: include_str!({:?}),",
            manifest.display().to_string()
        );
        for dir in ["rules", "lib"] {
            let _ = writeln!(out, "        {dir}: &[");
            let files = sorted(&pack.join(dir), |path| {
                path.extension().is_some_and(|e| e == "dl")
            });
            for file in files {
                println!("cargo:rerun-if-changed={}", file.display());
                let stem = file.file_stem().and_then(|s| s.to_str()).expect("a name");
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
    out.push_str("];\n");
    let path = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it")).join("packs.rs");
    std::fs::write(path, out).expect("OUT_DIR is writable");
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
