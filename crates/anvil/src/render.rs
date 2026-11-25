//! A report, answers and facts, for people and for programs.

use std::fmt::Write as _;
use std::time::Duration;

use anvil_check::{Binding, Report, Severity, Status, Violation};
use anvil_graph::FactValue;
use anvil_server::Answer;
use serde_json::{Value, json};

fn millis(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

pub fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// How the server answered a check.
pub struct Served {
    pub answer: Answer,
    pub waited: Duration,
    pub took: Duration,
}

/// A report, as a compiler would print it. It took as long as the server took to answer,
/// if it answered.
pub fn human(report: &Report, served: Option<&Served>) -> String {
    let mut out = String::new();
    let new: Vec<&Violation> = report
        .violations
        .iter()
        .filter(|violation| violation.status == Status::New)
        .collect();
    for violation in &new {
        self::violation(&mut out, violation);
    }
    let errors = report.count(Severity::Deny);
    let warnings = report.count(Severity::Warn);
    let rules = plural(report.rules.len(), "rule", "rules");
    let took = served.map_or_else(|| report.total(), |served| served.took);
    let took = format!("{:.0}ms", millis(took));
    // Against a base or a baseline, what's shown is what's new.
    let (one, many) = if report.base.is_some() || report.count_status(Status::Baselined) > 0 {
        ("new violation", "new violations")
    } else {
        ("violation", "violations")
    };
    if new.is_empty() {
        let _ = writeln!(
            out,
            "No {many} from {rules}, in {took} ({}).",
            plural(report.files.total(), "file", "files")
        );
    } else {
        let _ = writeln!(
            out,
            "{} ({}, {}) from {rules}, in {took}.",
            plural(new.len(), one, many),
            plural(errors, "error", "errors"),
            plural(warnings, "warning", "warnings"),
        );
    }
    human_accepted(&mut out, report);
    out
}

/// What a check didn't hold against the change: violations the base or the baseline has,
/// rules it couldn't run, and baselined violations that are gone.
fn human_accepted(out: &mut String, report: &Report) {
    let existing = report.count_status(Status::Existing);
    let baselined = report.count_status(Status::Baselined);
    let mut accepted = Vec::new();
    if let Some(base) = &report.base {
        accepted.push(format!(
            "{} in {} ({})",
            plural(existing, "violation", "violations"),
            base.revision,
            &base.commit[..base.commit.len().min(12)]
        ));
    }
    if baselined > 0 {
        accepted.push(format!("{baselined} baselined"));
    }
    if !accepted.is_empty() {
        let _ = writeln!(out, "Not shown: {}.", accepted.join(", "));
    }
    if !report.skipped.is_empty() {
        let _ = writeln!(
            out,
            "Not run without --base: {}.",
            report.skipped.join(", ")
        );
    }
    let gone: usize = report.gone.iter().map(|gone| gone.count).sum();
    if gone > 0 {
        let _ = writeln!(
            out,
            "{} the baseline accepts {} gone: `anvil baseline` drops them.",
            plural(gone, "violation", "violations"),
            if gone == 1 { "is" } else { "are" }
        );
    }
}

/// A violation as `anvil check` prints it, and a blank line.
pub fn violation(out: &mut String, violation: &Violation) {
    let _ = writeln!(
        out,
        "{}[{}]: {}",
        violation.severity.as_str(),
        violation.rule,
        violation.summary
    );
    if let Some(site) = &violation.site {
        let _ = writeln!(out, "  --> {}:{}", site.file, site.line);
    }
    let shown: Vec<String> = violation
        .bindings
        .iter()
        .filter(|(name, _)| name != "File" && name != "Line")
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    if !shown.is_empty() {
        let _ = writeln!(out, "   = {}", shown.join(", "));
    }
    out.push('\n');
}

fn binding_json(value: &Binding) -> Value {
    match value {
        Binding::Str(text) => json!(text),
        Binding::Int(number) => json!(number),
    }
}

fn bindings_json(bindings: &[(String, Binding)]) -> Value {
    Value::Object(
        bindings
            .iter()
            .map(|(name, value)| (name.clone(), binding_json(value)))
            .collect(),
    )
}

/// A report as one JSON object: `server` says how the server answered, or is `null` if it
/// was checked in this process.
pub fn json(report: &Report, served: Option<&Served>) -> Value {
    let violations: Vec<Value> = report
        .violations
        .iter()
        .map(|violation| {
            json!({
                "rule": violation.rule,
                "severity": violation.severity.as_str(),
                "summary": violation.summary,
                "file": violation.site.as_ref().map(|site| &site.file),
                "line": violation.site.as_ref().map(|site| site.line),
                "bindings": bindings_json(&violation.bindings),
                "status": violation.status.as_str(),
            })
        })
        .collect();
    json!({
        "passed": report.passed(),
        "violations": violations,
        "counts": {
            "errors": report.count(Severity::Deny),
            "warnings": report.count(Severity::Warn),
            "existing": report.count_status(Status::Existing),
            "baselined": report.count_status(Status::Baselined),
        },
        "skipped": report.skipped,
        "base": report.base.as_ref().map(|base| json!({
            "revision": base.revision,
            "commit": base.commit,
        })),
        "gone": report
            .gone
            .iter()
            .map(|gone| json!({
                "rule": gone.identity.rule,
                "bindings": gone.identity.bindings,
                "count": gone.count,
            }))
            .collect::<Vec<_>>(),
        "rules": report
            .rules
            .iter()
            .map(|rule| json!({
                "name": rule.name,
                "severity": rule.severity.as_str(),
                "summary": rule.summary,
                "help": rule.help,
                "path": rule.path.to_string_lossy(),
            }))
            .collect::<Vec<_>>(),
        "files": {
            "total": report.files.total(),
            "by_stat": report.files.by_stat,
            "by_content": report.files.by_content,
            "computed": report.files.computed,
        },
        "symbols": report.symbols,
        "facts": report.facts,
        "timings_ms": {
            "extract": millis(report.extract()),
            "derive": millis(report.derive()),
            "types": millis(report.types()),
            "evaluate": millis(report.evaluate()),
            "base": millis(report.base()),
            "total": millis(report.total()),
        },
        "stages_ms": Value::Object(
            report
                .stages
                .iter()
                .map(|(stage, took)| (stage.to_owned(), json!(millis(took))))
                .collect()
        ),
        "rules_ms": Value::Object(
            report
                .by_rule
                .iter()
                .map(|(rule, took)| (rule.to_owned(), json!(millis(took))))
                .collect()
        ),
        "server": served.map(|served| json!({
            "answer": served.answer.as_str(),
            "waited_ms": millis(served.waited),
            "took_ms": millis(served.took),
        })),
    })
}

/// Answers to a query, one per line.
pub fn answers(answers: &[Vec<(String, Binding)>]) -> String {
    let mut out = String::new();
    for answer in answers {
        let shown: Vec<String> = answer
            .iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect();
        let _ = writeln!(out, "{}", shown.join(", "));
    }
    let _ = writeln!(out, "{}.", plural(answers.len(), "answer", "answers"));
    out
}

pub fn answers_json(answers: &[Vec<(String, Binding)>]) -> Value {
    Value::Array(answers.iter().map(|answer| bindings_json(answer)).collect())
}

/// A fact as Datalog: `ref("a", "b", "call", "src/lib.rs", 3).`
pub fn fact(relation: &str, tuple: &[FactValue]) -> String {
    let args: Vec<String> = tuple
        .iter()
        .map(|value| match value {
            FactValue::Str(text) => format!("{:?}", text.as_ref()),
            FactValue::Int(number) => number.to_string(),
        })
        .collect();
    format!("{relation}({}).", args.join(", "))
}

/// A fact read from the database, as Datalog.
pub fn fact_values(relation: &str, tuple: &[datafox::Value]) -> String {
    let args: Vec<String> = tuple
        .iter()
        .map(|value| match value {
            datafox::Value::String(text) => format!("{:?}", text.as_ref()),
            datafox::Value::Integer(number) => number.to_string(),
        })
        .collect();
    format!("{relation}({}).", args.join(", "))
}
