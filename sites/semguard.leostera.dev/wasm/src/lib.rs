//! WebAssembly entrypoint for the semguard interactive playground (`semguard.leostera.dev/try`).
//!
//! Reads `/project` from the browser's virtual WASI filesystem and runs the full
//! `semguard-check` engine in-memory with zero network requests.

use std::path::Path;
use std::sync::Once;

use semguard_cache::Inputs;
use semguard_check::{CacheMode, Project, Severity};
use serde::Serialize;

static INIT_RAYON: Once = Once::new();

fn init_single_thread() {
    INIT_RAYON.call_once(|| {
        let _ = rayon::ThreadPoolBuilder::new()
            .use_current_thread()
            .build_global();
    });
}

#[derive(Serialize)]
struct CheckOutput {
    ok: bool,
    passed: bool,
    rules_count: usize,
    symbols: usize,
    facts: usize,
    violations: Vec<ViolationOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize)]
struct ViolationOut {
    rule: String,
    severity: &'static str,
    summary: String,
    help: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    file: String,
    line: u32,
    bindings: Vec<(String, String)>,
}

#[derive(Serialize)]
struct PackOut {
    name: &'static str,
    summary: &'static str,
    languages: &'static [&'static str],
    rules: Vec<RuleOut>,
}

#[derive(Serialize)]
struct RuleOut {
    name: &'static str,
    severity: &'static str,
    source: &'static str,
}

fn pack_bytes(bytes: Vec<u8>) -> u64 {
    let mut boxed = bytes.into_boxed_slice();
    let ptr = boxed.as_mut_ptr() as u32;
    let len = boxed.len() as u32;
    std::mem::forget(boxed);
    ((ptr as u64) << 32) | (len as u64)
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        // SAFETY: `ptr` and `len` were returned by `alloc` or `pack_bytes`.
        let _ = unsafe { Vec::from_raw_parts(ptr, len, len) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn check_project() -> u64 {
    init_single_thread();
    let out = match run_check() {
        Ok(out) => out,
        Err(msg) => CheckOutput {
            ok: false,
            passed: false,
            rules_count: 0,
            symbols: 0,
            facts: 0,
            violations: Vec::new(),
            error: Some(msg),
        },
    };
    let json = serde_json::to_vec(&out)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":{:?}}}", e.to_string()).into_bytes());
    pack_bytes(json)
}

fn run_check() -> Result<CheckOutput, String> {
    let root = Path::new("/project");
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs).map_err(|e| e.to_string())?;
    let analysis = project
        .analyze(&CacheMode::Disabled, &inputs)
        .map_err(|e| e.to_string())?;
    let report = project
        .evaluate(&analysis, &inputs)
        .map_err(|e| e.to_string())?;
    let rule_help: std::collections::HashMap<&str, &str> = report
        .rules
        .iter()
        .map(|info| (info.name.as_str(), info.help.as_str()))
        .collect();
    let violations = report
        .violations
        .iter()
        .map(|v| ViolationOut {
            rule: v.rule.clone(),
            severity: match v.severity {
                Severity::Deny => "error",
                Severity::Warn => "warning",
                Severity::Off => "off",
            },
            summary: v.summary.clone(),
            help: rule_help
                .get(v.rule.as_str())
                .copied()
                .unwrap_or_default()
                .to_owned(),
            note: v.note.clone(),
            file: v.site.as_ref().map(|s| s.file.clone()).unwrap_or_default(),
            line: v.site.as_ref().map(|s| s.line).unwrap_or(0),
            bindings: v
                .bindings
                .iter()
                .map(|(k, val)| (k.clone(), val.to_string()))
                .collect(),
        })
        .collect();
    Ok(CheckOutput {
        ok: true,
        passed: report.passed(),
        rules_count: report.rules.len(),
        symbols: report.symbols,
        facts: report.facts,
        violations,
        error: None,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn list_packs() -> u64 {
    let packs: Vec<PackOut> = semguard_check::packs::all()
        .iter()
        .map(|p| PackOut {
            name: p.name,
            summary: p.manifest.summary,
            languages: p.manifest.languages,
            rules: p
                .rules
                .iter()
                .map(|(name, source)| {
                    let sev = if p.manifest.off.contains(name) {
                        "off"
                    } else if p.manifest.warn.contains(name) {
                        "warning"
                    } else {
                        "error"
                    };
                    RuleOut {
                        name,
                        severity: sev,
                        source,
                    }
                })
                .collect(),
        })
        .collect();
    let json = serde_json::to_vec(&packs).unwrap_or_else(|_| b"[]".to_vec());
    pack_bytes(json)
}
