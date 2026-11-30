//! A report as one JSON object, for programs: what `anvil check --format json` prints and
//! the MCP server answers.

use anvil_check::{Binding, Report, RuleInfo, Severity, Stages, Status, Violation};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use super::{Served, millis};

/// A report as one JSON object: `server` says how the server answered, or is `null` if it
/// was checked in this process.
pub fn json(report: &Report, served: Option<&Served>) -> Value {
    serde_json::to_value(JsonReport::of(report, served)).unwrap_or(Value::Null)
}

/// [`json`], written to `out` as it's serialized, without building it first: a large
/// project's report is a few MiB, and an agent reads one every turn.
///
/// # Errors
/// If `out` fails.
pub fn write_json(
    out: &mut impl std::io::Write,
    report: &Report,
    served: Option<&Served>,
) -> std::io::Result<()> {
    serde_json::to_writer(&mut *out, &JsonReport::of(report, served))?;
    writeln!(out)
}

/// What [`json`] writes, field by field, in its order.
#[derive(Serialize)]
struct JsonReport<'a> {
    passed: bool,
    violations: JsonViolations<'a>,
    counts: JsonCounts,
    gone: JsonGone<'a>,
    rules: Vec<Value>,
    files: JsonFiles,
    symbols: usize,
    facts: usize,
    timings_ms: Value,
    stages_ms: Value,
    rules_ms: Value,
    server: Option<Value>,
}

impl<'a> JsonReport<'a> {
    fn of(report: &'a Report, served: Option<&Served>) -> Self {
        Self {
            passed: report.passed(),
            violations: JsonViolations(&report.violations),
            counts: JsonCounts {
                errors: report.count(Severity::Deny),
                warnings: report.count(Severity::Warn),
                baselined: report.count_status(Status::Baselined),
            },
            gone: JsonGone(&report.gone),
            rules: report.rules.iter().map(rule_json).collect(),
            files: JsonFiles {
                total: report.files.total(),
                by_stat: report.files.by_stat,
                by_content: report.files.by_content,
                computed: report.files.computed,
            },
            symbols: report.symbols,
            facts: report.facts,
            timings_ms: timings_json(report),
            stages_ms: millis_json(&report.stages),
            rules_ms: millis_json(&report.by_rule),
            server: served.map(|served| {
                json!({
                    "answer": served.answer.as_str(),
                    "waited_ms": millis(served.waited),
                    "took_ms": millis(served.took),
                })
            }),
        }
    }
}

#[derive(Serialize)]
struct JsonCounts {
    errors: usize,
    warnings: usize,
    baselined: usize,
}

#[derive(Serialize)]
struct JsonFiles {
    total: usize,
    by_stat: usize,
    by_content: usize,
    computed: usize,
}

/// The violations, each serialized as it's written.
struct JsonViolations<'a>(&'a [Violation]);

impl Serialize for JsonViolations<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|violation| JsonViolation {
            rule: &violation.rule,
            severity: violation.severity,
            summary: &violation.summary,
            file: violation.site.as_ref().map(|site| site.file.as_str()),
            line: violation.site.as_ref().map(|site| site.line),
            bindings: JsonBindings(&violation.bindings),
            status: violation.status,
        }))
    }
}

#[derive(Serialize)]
struct JsonViolation<'a> {
    rule: &'a str,
    #[serde(serialize_with = "severity")]
    severity: Severity,
    summary: &'a str,
    file: Option<&'a str>,
    line: Option<u32>,
    bindings: JsonBindings<'a>,
    #[serde(serialize_with = "status")]
    status: Status,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's serialize_with passes what it serializes by reference"
)]
fn severity<S: Serializer>(severity: &Severity, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(severity.as_str())
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's serialize_with passes what it serializes by reference"
)]
fn status<S: Serializer>(status: &Status, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(status.as_str())
}

/// A violation's bindings, as an object by name.
struct JsonBindings<'a>(&'a [(String, Binding)]);

impl Serialize for JsonBindings<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

/// What the baseline accepts that the check no longer found.
struct JsonGone<'a>(&'a [anvil_check::Gone]);

impl Serialize for JsonGone<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|gone| {
            json!({
                "rule": gone.identity.rule,
                "bindings": gone.identity.bindings,
                "count": gone.count,
            })
        }))
    }
}

/// A violation's or an answer's bindings, as an object by name.
pub fn bindings(bindings: &[(String, Binding)]) -> Value {
    serde_json::to_value(JsonBindings(bindings)).unwrap_or(Value::Null)
}

fn rule_json(rule: &RuleInfo) -> Value {
    json!({
        "name": rule.name,
        "severity": rule.severity.as_str(),
        "summary": rule.summary,
        "help": rule.help,
        "path": rule.path.to_string_lossy(),
    })
}

fn timings_json(report: &Report) -> Value {
    json!({
        "extract": millis(report.extract()),
        "derive": millis(report.derive()),
        "types": millis(report.types()),
        "evaluate": millis(report.evaluate()),
        "total": millis(report.total()),
    })
}

/// Durations by name, in milliseconds.
fn millis_json(stages: &Stages) -> Value {
    Value::Object(
        stages
            .iter()
            .map(|(stage, took)| (stage.to_owned(), json!(millis(took))))
            .collect(),
    )
}
