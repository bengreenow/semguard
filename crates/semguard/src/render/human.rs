//! Stream human diagnostics without letting frequently repeated warnings bury errors.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Write as _};
use std::path::Path;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use semguard_check::{Report, Severity, Status, Violation};

use super::{Served, footer, new_violations, shown_bindings};

/// The default view is for fixing code; the full view also explains what a rule matched.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Grouped,
    Full,
}

/// Compiler-style diagnostics, flushed as each batch arrives, even into a pipe.
pub struct Human {
    state: Mutex<HumanState>,
    color: bool,
    detail: Detail,
}

#[derive(Default)]
struct HumanState {
    started: bool,
    failed: Option<io::Error>,
    pending: Option<mpsc::Sender<()>>,
}

impl Human {
    pub fn new(root: &Path, detail: Detail) -> Self {
        Self {
            detail,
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
            if self.detail == Detail::Full || violation.severity == Severity::Deny {
                diagnostic(&mut out, violation, self.color, self.detail);
            }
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
        if self.detail == Detail::Grouped {
            warnings(&mut out, report, self.color);
        }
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

/// The report already orders warnings by rule and site. Splitting them by file
/// preserves each rule's source order, including distinct matches on one line.
fn warnings(out: &mut String, report: &Report, color: bool) {
    let mut files = BTreeMap::new();
    for warning in new_violations(report).filter(|v| v.severity == Severity::Warn) {
        let file = warning.site.as_ref().map(|site| site.file.as_str());
        files.entry(file).or_insert_with(Vec::new).push(warning);
    }
    for (file, warnings) in files {
        let _ = writeln!(out, "{}", file.unwrap_or("(project)"));
        for group in warnings.chunk_by(|a, b| a.rule == b.rule) {
            let first = group[0];
            out.push_str("  ");
            rule_label(out, first, color);
            if group.len() > 1 {
                let _ = write!(out, " ×{}", group.len());
            }
            out.push('\n');
            if !first.summary.is_empty() {
                let _ = writeln!(out, "  {}", first.summary);
            }
            out.push('\n');
            for warning in group {
                warning_row(out, warning);
            }
            out.push('\n');
        }
    }
}

fn warning_row(out: &mut String, warning: &Violation) {
    if let Some(site) = &warning.site {
        if let Some(span) = &site.span {
            let _ = writeln!(out, "    {}-{}  {}", span.start, span.end, span.snippet);
        } else {
            let _ = writeln!(out, "    {}", site.line);
        }
    } else {
        out.push_str("    (no source location)\n");
    }
    if let Some(note) = &warning.note {
        let _ = writeln!(out, "      note: {note}");
    }
}

/// Plain diagnostics for agent hooks, independent of terminal settings.
pub fn violation(out: &mut String, violation: &Violation) {
    diagnostic(out, violation, false, Detail::Full);
}

fn diagnostic(out: &mut String, violation: &Violation, color: bool, detail: Detail) {
    if let Some(site) = &violation.site {
        let _ = write!(out, "{site}  ");
    }
    rule_label(out, violation, color);
    if let Some(span) = violation.site.as_ref().and_then(|site| site.span.as_ref()) {
        let _ = writeln!(out, "\n  {}\n  {}", span.snippet, violation.summary);
    } else {
        let _ = writeln!(out, ": {}", violation.summary);
    }
    if detail == Detail::Full {
        let shown = shown_bindings(violation);
        if !shown.is_empty() {
            let _ = writeln!(out, "  {}", shown.join(", "));
        }
    }
    if let Some(note) = &violation.note {
        let _ = writeln!(out, "  note: {note}");
    }
}

fn rule_label(out: &mut String, violation: &Violation, color: bool) {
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
}
