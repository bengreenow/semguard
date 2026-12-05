//! A report, answers and facts, for people and for programs.

use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Write as _};
use std::path::Path;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use semguard_check::json::millis;
use semguard_check::{Binding, Report, Severity, Status, Violation};
use semguard_graph::FactValue;
use semguard_server::Answer;
use serde_json::Value;

pub fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// How the server answered a check.
pub struct Served {
    pub answer: Answer,
    pub waited: Duration,
    pub took: Duration,
}

impl Served {
    /// As a report's JSON says it.
    pub fn json(&self) -> semguard_check::json::Served<'static> {
        semguard_check::json::Served {
            answer: self.answer.as_str(),
            waited: self.waited,
            took: self.took,
        }
    }
}

/// Compiler-style diagnostics, flushed as each batch arrives, even into a pipe.
pub struct Human {
    state: Mutex<HumanState>,
    color: bool,
}

#[derive(Default)]
struct HumanState {
    started: bool,
    failed: Option<io::Error>,
    pending: Option<mpsc::Sender<()>>,
}

impl Human {
    pub fn new(root: &Path) -> Self {
        Self {
            state: Mutex::new(HumanState {
                pending: slow_check_notice(root),
                ..HumanState::default()
            }),
            color: io::stdout().is_terminal() && semguard_cache::color_allowed(),
        }
    }

    pub fn diagnostics(&self, violations: &[Violation]) {
        let mut out = String::new();
        for violation in violations.iter().filter(|v| v.status == Status::New) {
            diagnostic(&mut out, violation, self.color);
        }
        if out.is_empty() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.failed.is_none() {
            drop(state.pending.take());
            state.started = true;
            state.failed = write_stdout(&out).err();
        }
    }

    pub fn started(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .started
    }

    pub fn finish(self, report: &Report, served: Option<&Served>) -> io::Result<()> {
        if !self.started() {
            // A reused server report didn't run, so it didn't stream its diagnostics.
            self.diagnostics(&report.violations);
        }
        if let Some(err) = self
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .failed
        {
            return Err(err);
        }
        let mut out = String::new();
        footer(&mut out, report, served);
        write_stdout(&out)
    }
}

/// One line on an interactive terminal if a human check is still silent after two
/// seconds. The first diagnostic, an early error, or a completed check disarms it.
fn slow_check_notice(root: &Path) -> Option<mpsc::Sender<()>> {
    if !io::stderr().is_terminal() {
        return None;
    }
    let root = root.to_owned();
    let (done, waiting) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            if let Err(mpsc::RecvTimeoutError::Timeout) =
                waiting.recv_timeout(Duration::from_secs(2))
            {
                let _ = writeln!(
                    io::stderr().lock(),
                    "semguard: checking {} …",
                    root.display()
                );
            }
        })
        .ok()?;
    Some(done)
}

fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(text.as_bytes())?;
    stdout.flush()
}

/// What a check found, in a line, and what it didn't hold against the change.
fn footer(out: &mut String, report: &Report, served: Option<&Served>) {
    let new = report.count_status(Status::New);
    let errors = report.count(Severity::Deny);
    let warnings = report.count(Severity::Warn);
    let rules = plural(report.rules.len(), "rule", "rules");
    let took = served.map_or_else(|| report.total(), |served| served.took);
    let took = format!("{:.0}ms", millis(took));
    // Against a baseline, what's shown is what's new.
    let (one, many) = if report.count_status(Status::Baselined) > 0 {
        ("new violation", "new violations")
    } else {
        ("violation", "violations")
    };
    if new == 0 {
        let _ = writeln!(
            out,
            "No {many} from {rules}, in {took} ({}).",
            plural(report.files.total(), "file", "files")
        );
    } else {
        let _ = writeln!(
            out,
            "{} ({}, {}) from {rules}, in {took}.",
            plural(new, one, many),
            plural(errors, "error", "errors"),
            plural(warnings, "warning", "warnings"),
        );
    }
    human_accepted(out, report);
}

/// A report as GitHub Actions workflow commands: an annotation for each new violation, on
/// its file and line, then the footer `human` ends with.
pub fn github(report: &Report, served: Option<&Served>) -> String {
    let mut out = String::new();
    for violation in new_violations(report) {
        let level = match violation.severity {
            Severity::Deny => "error",
            Severity::Warn | Severity::Off => "warning",
        };
        let mut properties = Vec::new();
        if let Some(site) = &violation.site {
            properties.push(format!("file={}", escape_property(&site.file)));
            properties.push(format!("line={}", site.line));
        }
        properties.push(format!("title={}", escape_property(&violation.rule)));
        let mut message = violation.summary.clone();
        let shown = shown_bindings(violation);
        if !shown.is_empty() {
            let _ = write!(message, "\n{}", shown.join(", "));
        }
        let _ = writeln!(
            out,
            "::{level} {}::{}",
            properties.join(","),
            escape_data(&message)
        );
    }
    footer(&mut out, report, served);
    out
}

/// A report as a GitHub Actions job summary, in Markdown: what it found, and a row for
/// each new violation, up to [`SUMMARY_ROWS`].
pub fn github_summary(report: &Report) -> String {
    let new: Vec<&Violation> = new_violations(report).collect();
    let mut out = String::from("### semguard\n\n");
    let mut footer_text = String::new();
    footer(&mut footer_text, report, None);
    let _ = writeln!(out, "{}", footer_text.trim_end().replace('\n', "  \n"));
    if new.is_empty() {
        return out;
    }
    out.push_str("\n| | rule | where | what |\n| --- | --- | --- | --- |\n");
    for violation in new.iter().take(SUMMARY_ROWS) {
        let mark = if violation.severity == Severity::Deny {
            "❌"
        } else {
            "⚠️"
        };
        let place = violation
            .site
            .as_ref()
            .map_or_else(String::new, |site| format!("`{}:{}`", site.file, site.line));
        let mut what = violation.summary.clone();
        let shown = shown_bindings(violation);
        if !shown.is_empty() {
            let _ = write!(what, "<br>{}", shown.join(", "));
        }
        let _ = writeln!(
            out,
            "| {mark} | `{}` | {place} | {} |",
            violation.rule,
            escape_cell(&what)
        );
    }
    if new.len() > SUMMARY_ROWS {
        let _ = writeln!(out, "\n{} more not shown.", new.len() - SUMMARY_ROWS);
    }
    out
}

/// The most violations a job summary lists: GitHub keeps a summary to 1 MiB.
const SUMMARY_ROWS: usize = 200;

fn new_violations(report: &Report) -> impl Iterator<Item = &Violation> {
    report
        .violations
        .iter()
        .filter(|violation| violation.status == Status::New)
}

/// What a violation bound, but where it is: `F: app::f, N: 87`.
fn shown_bindings(violation: &Violation) -> Vec<String> {
    violation
        .bindings
        .iter()
        .filter(|(name, _)| name != "File" && name != "Line")
        .map(|(name, value)| format!("{name}: {value}"))
        .collect()
}

/// A workflow command's message, as GitHub reads it back.
fn escape_data(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// A workflow command's property, which can't hold `:` or `,` either.
fn escape_property(text: &str) -> String {
    escape_data(text).replace(':', "%3A").replace(',', "%2C")
}

/// A Markdown table cell, on one line.
fn escape_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// What a check didn't hold against the change: violations the baseline accepts, and
/// those it accepts that are gone.
fn human_accepted(out: &mut String, report: &Report) {
    let baselined = report.count_status(Status::Baselined);
    if baselined > 0 {
        let _ = writeln!(out, "Not shown: {baselined} baselined.");
    }
    let gone: usize = report.gone.iter().map(|gone| gone.count).sum();
    if gone > 0 {
        let _ = writeln!(
            out,
            "{} the baseline accepts {} gone: `semguard baseline` drops them.",
            plural(gone, "violation", "violations"),
            if gone == 1 { "is" } else { "are" }
        );
    }
}

/// Plain diagnostics for agent hooks, independent of terminal settings.
pub fn violation(out: &mut String, violation: &Violation) {
    diagnostic(out, violation, false);
}

fn diagnostic(out: &mut String, violation: &Violation, color: bool) {
    if let Some(site) = &violation.site {
        let _ = write!(out, "{}:{}  ", site.file, site.line);
    }
    if color {
        out.push_str(match violation.severity {
            Severity::Deny => "\x1b[1;31m",
            Severity::Warn | Severity::Off => "\x1b[1;33m",
        });
    }
    let _ = write!(out, "{}[{}]", violation.severity.as_str(), violation.rule);
    if color {
        out.push_str("\x1b[0m");
    }
    let _ = writeln!(out, ": {}", violation.summary);
    let shown = shown_bindings(violation);
    if !shown.is_empty() {
        let _ = writeln!(out, "  {}", shown.join(", "));
    }
    if let Some(note) = &violation.note {
        let _ = writeln!(out, "  note: {note}");
    }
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
    Value::Array(
        answers
            .iter()
            .map(|answer| {
                serde_json::to_value(semguard_check::json::Bindings(answer)).unwrap_or(Value::Null)
            })
            .collect(),
    )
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
