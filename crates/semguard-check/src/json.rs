//! A report as one JSON object, for programs: what `semguard check --format json` prints, the
//! MCP server answers, and a server keeps of a report for the clients that print it.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::time::Duration;

use serde::ser::SerializeStruct as _;
use serde::{Serialize, Serializer};
use serde_json::value::RawValue;

use crate::{Binding, Gone, Report, RuleInfo, Severity, Stages, Status, Violation};

/// How a server answered a check, as a report's `server` says.
#[derive(Debug, Clone, Copy)]
pub struct Served<'a> {
    /// `checked` or `reused`.
    pub answer: &'a str,
    /// How long the request waited for a check of the same project in progress.
    pub waited: Duration,
    /// How long the server took to answer, from the request to the report.
    pub took: Duration,
}

impl Serialize for Served<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut served = serializer.serialize_struct("Served", 3)?;
        served.serialize_field("answer", self.answer)?;
        served.serialize_field("waited_ms", &millis(self.waited))?;
        served.serialize_field("took_ms", &millis(self.took))?;
        served.end()
    }
}

/// A report as one JSON object: `server` says how the server answered, or is `null` if it
/// was checked in this process.
pub fn report<'a>(report: &'a Report, served: Option<&'a Served<'a>>) -> impl Serialize + 'a {
    JsonReport::of(report, Server::of(served))
}

/// [`report`], written to `out` as it's serialized, without building it first: a large
/// project's report is a few MiB, and an agent reads one every turn.
///
/// # Errors
/// If `out` fails.
pub fn write(
    out: &mut impl io::Write,
    report: &Report,
    served: Option<&Served<'_>>,
) -> io::Result<()> {
    serde_json::to_writer(&mut *out, &JsonReport::of(report, Server::of(served)))?;
    writeln!(out)
}

/// The object [`write`] writes of `report`, but for its `server`: what a server keeps of a
/// report for the clients that print it, each with how it answered, by [`write_served`].
///
/// # Errors
/// If it can't be serialized.
pub fn body(report: &Report) -> serde_json::Result<Box<RawValue>> {
    serde_json::value::to_raw_value(&JsonReport::of(report, Server::Omitted))
}

/// Writes `body`, a report's [`body`], with `served` as its `server`: what [`write`] writes
/// of the report.
///
/// # Errors
/// If `out` fails, or `body` isn't an object.
pub fn write_served(
    out: &mut impl io::Write,
    body: &RawValue,
    served: &Served<'_>,
) -> io::Result<()> {
    // `server` is the last field, the one a body leaves out.
    let open = body
        .get()
        .strip_suffix('}')
        .ok_or_else(|| io::Error::other("a report's JSON isn't an object"))?;
    out.write_all(open.as_bytes())?;
    out.write_all(b",\"server\":")?;
    serde_json::to_writer(&mut *out, served)?;
    out.write_all(b"}\n")
}

/// A duration in milliseconds, to a tenth.
#[must_use]
pub fn millis(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

/// A violation's or an answer's bindings, as an object by name.
#[derive(Debug)]
pub struct Bindings<'a>(pub &'a [(String, Binding)]);

impl Serialize for Bindings<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

/// What [`write`] writes, field by field, in its order.
#[derive(Serialize)]
struct JsonReport<'a> {
    passed: bool,
    violations: JsonViolations<'a>,
    counts: JsonCounts,
    gone: JsonGone<'a>,
    rules: JsonRules<'a>,
    files: JsonFiles,
    symbols: usize,
    facts: usize,
    timings_ms: JsonTimings,
    stages_ms: JsonMillis<'a>,
    rules_ms: JsonMillis<'a>,
    #[serde(skip_serializing_if = "Server::is_omitted")]
    server: Server<'a>,
}

impl<'a> JsonReport<'a> {
    fn of(report: &'a Report, server: Server<'a>) -> Self {
        Self {
            passed: report.passed(),
            violations: JsonViolations(&report.violations),
            counts: JsonCounts {
                errors: report.count(Severity::Deny),
                warnings: report.count(Severity::Warn),
                baselined: report.count_status(Status::Baselined),
            },
            gone: JsonGone(&report.gone),
            rules: JsonRules(&report.rules),
            files: JsonFiles {
                total: report.files.total(),
                by_stat: report.files.by_stat,
                by_content: report.files.by_content,
                computed: report.files.computed,
            },
            symbols: report.symbols,
            facts: report.facts,
            timings_ms: JsonTimings {
                extract: millis(report.extract()),
                derive: millis(report.derive()),
                types: millis(report.types()),
                evaluate: millis(report.evaluate()),
                total: millis(report.total()),
            },
            stages_ms: JsonMillis(&report.stages),
            rules_ms: JsonMillis(&report.by_rule),
            server,
        }
    }
}

/// A report's `server`: how a server answered, `null` for a check in this process, or left
/// out of a [`body`].
#[derive(Clone, Copy)]
enum Server<'a> {
    Answered(&'a Served<'a>),
    Here,
    Omitted,
}

impl<'a> Server<'a> {
    fn of(served: Option<&'a Served<'a>>) -> Self {
        served.map_or(Self::Here, Self::Answered)
    }

    fn is_omitted(&self) -> bool {
        matches!(self, Self::Omitted)
    }
}

impl Serialize for Server<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Answered(served) => served.serialize(serializer),
            Self::Here | Self::Omitted => serializer.serialize_none(),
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

/// How long a check took, by part, in milliseconds.
#[derive(Serialize)]
struct JsonTimings {
    extract: f64,
    derive: f64,
    types: f64,
    evaluate: f64,
    total: f64,
}

/// Durations by name, in milliseconds.
struct JsonMillis<'a>(&'a Stages);

impl Serialize for JsonMillis<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(stage, took)| (stage, millis(took))))
    }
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
            span: violation.site.as_ref().and_then(|site| site.span.as_ref()),
            file_scoped: violation.file_scoped,
            bindings: Bindings(&violation.bindings),
            status: violation.status,
            note: violation.note.as_deref(),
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
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<&'a crate::SourceSpan>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    file_scoped: bool,
    bindings: Bindings<'a>,
    #[serde(serialize_with = "status")]
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'a str>,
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

/// What the baseline accepts that the check no longer found.
struct JsonGone<'a>(&'a [Gone]);

impl Serialize for JsonGone<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|gone| GoneJson {
            rule: &gone.identity.rule,
            bindings: &gone.identity.bindings,
            count: gone.count,
        }))
    }
}

#[derive(Serialize)]
struct GoneJson<'a> {
    rule: &'a str,
    bindings: &'a BTreeMap<String, Binding>,
    count: usize,
}

/// The rules that ran.
struct JsonRules<'a>(&'a [RuleInfo]);

impl Serialize for JsonRules<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|rule| RuleJson {
            name: &rule.name,
            severity: rule.severity,
            summary: &rule.summary,
            help: &rule.help,
            path: rule.path.to_string_lossy(),
        }))
    }
}

#[derive(Serialize)]
struct RuleJson<'a> {
    name: &'a str,
    #[serde(serialize_with = "severity")]
    severity: Severity,
    summary: &'a str,
    help: &'a str,
    path: Cow<'a, str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report with one of each thing its JSON says.
    fn report() -> Report {
        serde_json::from_str(
            r#"{"violations": [{"rule": "rust/no-unwrap", "severity": "error", "summary": "No unwrap.",
                "site": {"file": "src/lib.rs", "line": 3}, "bindings": [["File", "src/lib.rs"], ["Line", 3]],
                "status": "new"},
               {"rule": "module-size", "severity": "warning", "summary": "Too big.", "site": null,
                "bindings": [["M", "shop::orders"]], "status": "baselined"}],
              "rules": [{"name": "rust/no-unwrap", "severity": "error", "summary": "No unwrap.",
                "help": "Return the error.", "path": "packs/rust/rules/no-unwrap.dl"}],
              "gone": [{"rule": "rust/no-panic", "bindings": {"Line": 9, "File": "src/a.rs"}, "count": 2}],
              "files": {"by_stat": 1, "by_content": 2, "computed": 3},
              "symbols": 2, "facts": 5,
              "stages": [["rust.load", {"secs": 0, "nanos": 1500000}], ["derive", {"secs": 0, "nanos": 250000}],
                         ["store", {"secs": 0, "nanos": 50000}], ["evaluate", {"secs": 1, "nanos": 0}]],
              "by_rule": [["rust/no-unwrap", {"secs": 0, "nanos": 120000}]]}"#,
        )
        .expect("a report")
    }

    fn served() -> Served<'static> {
        Served {
            answer: "reused",
            waited: Duration::from_micros(250),
            took: Duration::from_millis(2),
        }
    }

    #[test]
    fn a_report_is_written_as_programs_read_it() {
        let mut written = Vec::new();
        write(&mut written, &report(), Some(&served())).expect("writes");
        assert_eq!(
            String::from_utf8(written).expect("UTF-8"),
            concat!(
                r#"{"passed":false,"violations":[{"rule":"rust/no-unwrap","severity":"error","#,
                r#""summary":"No unwrap.","file":"src/lib.rs","line":3,"#,
                r#""bindings":{"File":"src/lib.rs","Line":3},"status":"new"},"#,
                r#"{"rule":"module-size","severity":"warning","summary":"Too big.","file":null,"#,
                r#""line":null,"bindings":{"M":"shop::orders"},"status":"baselined"}],"#,
                r#""counts":{"errors":1,"warnings":0,"baselined":1},"#,
                r#""gone":[{"rule":"rust/no-panic","bindings":{"File":"src/a.rs","Line":9},"count":2}],"#,
                r#""rules":[{"name":"rust/no-unwrap","severity":"error","summary":"No unwrap.","#,
                r#""help":"Return the error.","path":"packs/rust/rules/no-unwrap.dl"}],"#,
                r#""files":{"total":6,"by_stat":1,"by_content":2,"computed":3},"symbols":2,"facts":5,"#,
                r#""timings_ms":{"extract":1.5,"derive":0.3,"types":0.0,"evaluate":1000.1,"total":1001.8},"#,
                r#""stages_ms":{"rust.load":1.5,"derive":0.3,"store":0.1,"evaluate":1000.0},"#,
                r#""rules_ms":{"rust/no-unwrap":0.1},"#,
                r#""server":{"answer":"reused","waited_ms":0.3,"took_ms":2.0}}"#,
                "\n"
            )
        );
        let mut here = Vec::new();
        write(&mut here, &report(), None).expect("writes");
        assert!(
            here.ends_with(b",\"server\":null}\n"),
            "a report checked here"
        );
    }

    #[test]
    fn a_body_written_with_how_it_was_served_is_the_report_as_written() {
        let report = report();
        let mut written = Vec::new();
        write(&mut written, &report, Some(&served())).expect("writes");
        let mut from_body = Vec::new();
        write_served(&mut from_body, &body(&report).expect("a body"), &served()).expect("writes");
        assert_eq!(
            String::from_utf8(from_body).expect("UTF-8"),
            String::from_utf8(written).expect("UTF-8")
        );
    }
}
