//! Stream human diagnostics without letting frequently repeated warnings bury errors.

use std::cmp::Reverse;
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
    Compact,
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
        if self.detail == Detail::Compact {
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

/// Small reports show every warning. Larger ones show one site for each of the
/// most frequent rules, without buffering any stream of our own.
const WARNING_LIMIT: usize = 5;

struct WarningGroup<'a> {
    example: &'a Violation,
    count: usize,
}

fn warnings(out: &mut String, report: &Report, color: bool) {
    let warnings = new_violations(report).filter(|v| v.severity == Severity::Warn);
    let total = report.count(Severity::Warn);
    if total <= WARNING_LIMIT {
        for warning in warnings {
            diagnostic(out, warning, color, Detail::Compact);
        }
        return;
    }

    // Reports are sorted by rule and site, even when live batches arrived out of order.
    let mut groups = BTreeMap::new();
    for example in warnings {
        let group = groups
            .entry(example.rule.as_str())
            .or_insert(WarningGroup { example, count: 0 });
        group.count += 1;
    }
    let mut ranked: Vec<_> = groups.into_values().collect();
    ranked.sort_by_key(|group| (Reverse(group.count), group.example.rule.as_str()));
    let _ = writeln!(
        out,
        "Warnings by frequency (one example for each rule shown):"
    );
    for group in ranked.iter().take(WARNING_LIMIT) {
        let _ = write!(out, "  {}×  ", group.count);
        diagnostic(out, group.example, color, Detail::Compact);
    }
    let _ = writeln!(
        out,
        "Run `semguard check --format full` for all {total} warnings."
    );
}

/// Plain diagnostics for agent hooks, independent of terminal settings.
pub fn violation(out: &mut String, violation: &Violation) {
    diagnostic(out, violation, false, Detail::Full);
}

fn diagnostic(out: &mut String, violation: &Violation, color: bool, detail: Detail) {
    if let Some(site) = &violation.site {
        let _ = write!(out, "{site}  ");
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
