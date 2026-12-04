//! `semguard hook <agent>`: what an agent's hooks run (RFD0004, "Agent plugins"). When a
//! turn starts it records the project's violations; when the turn is about to end it
//! checks again and, if the turn introduced a violation of a rule that denies, has the
//! agent go on and fix it, at most [`MAX_ATTEMPTS`] times a turn.
//!
//! Claude Code and Codex send the same JSON on stdin (`hook_event_name`, `session_id`,
//! `cwd`) and read the same answer on stdout; the opencode plugin speaks it too. A hook's
//! exit code 2 blocks in Claude Code's protocol, so this never exits with 2: what goes
//! wrong is the person's to see, not the agent's to work around.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use semguard_cache::{Digest, Home};
use semguard_check::{Identity, Report, RuleInfo, Severity, Status, Violation};
use serde::{Deserialize, Serialize};

/// How many times a turn is asked to fix what it broke before the person is told instead.
const MAX_ATTEMPTS: u32 = 3;
/// How many violations the agent is shown; it can run `semguard check` for the rest.
const SHOWN: usize = 20;
/// How many sessions' turns are kept: the least recently written are forgotten.
const KEPT: usize = 256;

/// The agents whose hooks `semguard hook` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Agent {
    Claude,
    Codex,
    Opencode,
}

impl Agent {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Opencode => "opencode",
        }
    }
}

/// When in a turn a hook runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// The person sent a prompt (`UserPromptSubmit`).
    Start,
    /// The agent is about to stop (`Stop`).
    End,
}

/// What a hook asks, from the agent's JSON.
#[derive(Debug)]
struct Asked {
    moment: Moment,
    session: String,
    cwd: PathBuf,
}

/// The fields of a hook's input this reads; agents send more.
#[derive(Deserialize)]
struct Input {
    hook_event_name: String,
    session_id: Option<String>,
    cwd: Option<PathBuf>,
}

/// The agent's JSON, as far as it matters: `None` for an event this doesn't answer.
fn parse(input: &str) -> Result<Option<Asked>, String> {
    let input: Input =
        serde_json::from_str(input).map_err(|err| format!("the hook's input isn't JSON: {err}"))?;
    let moment = match input.hook_event_name.as_str() {
        "UserPromptSubmit" => Moment::Start,
        "Stop" => Moment::End,
        _ => return Ok(None),
    };
    let missing = |name: &str| format!("the hook's input has no `{name}`");
    Ok(Some(Asked {
        moment,
        session: input.session_id.ok_or_else(|| missing("session_id"))?,
        cwd: input.cwd.ok_or_else(|| missing("cwd"))?,
    }))
}

/// What the hook tells the agent.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// Nothing to say.
    Nothing,
    /// Don't stop yet: this is what to do first.
    Continue(String),
    /// Tell the person.
    Tell(String),
}

/// An answer as the agent reads it from stdout.
#[derive(Serialize)]
#[serde(untagged)]
enum Output<'a> {
    Block {
        decision: &'static str,
        reason: &'a str,
    },
    Message {
        #[serde(rename = "systemMessage")]
        system_message: &'a str,
    },
}

impl Answer {
    /// The answer as the agent reads it from stdout, if there is one.
    fn json(&self) -> Option<String> {
        let output = match self {
            Self::Nothing => return None,
            Self::Continue(reason) => Output::Block {
                decision: "block",
                reason,
            },
            Self::Tell(message) => Output::Message {
                system_message: message,
            },
        };
        serde_json::to_string(&output).ok()
    }
}

/// A violation the turn started with: what it is, and where.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
    identity: Identity,
    site: Option<String>,
}

impl Known {
    fn of(violation: &Violation) -> Self {
        Self {
            identity: Identity::of(violation),
            site: site(violation),
        }
    }
}

fn site(violation: &Violation) -> Option<String> {
    violation
        .site
        .as_ref()
        .map(|site| format!("{}:{}", site.file, site.line))
}

/// What the project had when the turn started.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Start {
    Violations(Vec<Known>),
    /// It couldn't be checked, so the turn isn't.
    Failed(String),
}

/// A turn, as the hook remembers it between its start and its end.
#[derive(Debug, Serialize, Deserialize)]
struct Turn {
    root: PathBuf,
    start: Start,
    /// How many times the agent was asked to go on and fix what it broke.
    attempts: u32,
}

/// Where a session's turn is kept.
fn turn_path(home: &Home, agent: Agent, session: &str) -> PathBuf {
    // A session's id names a file: one that couldn't is named by its digest.
    let plain = !session.is_empty()
        && session.len() <= 128
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let name = if plain {
        session.to_owned()
    } else {
        Digest::of_bytes(session.as_bytes()).short(32)
    };
    home.root()
        .join("hooks")
        .join(agent.as_str())
        .join(format!("{name}.json"))
}

fn load(path: &Path) -> Option<Turn> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn save(path: &Path, turn: &Turn) -> Result<(), String> {
    let dir = path.parent().unwrap_or(path);
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    forget_old(dir);
    let text = serde_json::to_vec(turn).map_err(|err| err.to_string())?;
    // Written whole, then moved: a hook that reads it mid-write would see half a turn.
    let staged = path.with_extension("json.tmp");
    std::fs::write(&staged, text)
        .and_then(|()| std::fs::rename(&staged, path))
        .map_err(|err| format!("{}: {err}", path.display()))
}

/// Forgets all but the [`KEPT`] sessions' turns written last.
fn forget_old(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut turns: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let written = entry.metadata().and_then(|meta| meta.modified()).ok()?;
            Some((written, entry.path()))
        })
        .collect();
    if turns.len() <= KEPT {
        return;
    }
    turns.sort_unstable_by_key(|(written, _)| std::cmp::Reverse(*written));
    for (_, path) in turns.drain(KEPT..) {
        let _ = std::fs::remove_file(path);
    }
}

/// Checks a project, as `semguard check` would.
pub type Check<'a> = dyn Fn(&Path) -> Result<Report, String> + 'a;

/// Answers the hook whose JSON is `input`.
///
/// # Errors
/// If the input isn't a hook's, or the turn can't be recorded.
pub fn answer(
    agent: Agent,
    home: &Home,
    input: &str,
    check: &Check<'_>,
) -> Result<Option<String>, String> {
    let Some(asked) = parse(input)? else {
        return Ok(None);
    };
    let path = turn_path(home, agent, &asked.session);
    let Some(root) = semguard_check::project::configured_root(&asked.cwd, home) else {
        // A session can move or lose its opt-in between start and stop.
        let _ = std::fs::remove_file(path);
        return Ok(None);
    };
    let answer = match asked.moment {
        Moment::Start => start(&path, root, check)?,
        Moment::End => end(&path, &root, check)?,
    };
    Ok(answer.json())
}

fn start(path: &Path, root: PathBuf, check: &Check<'_>) -> Result<Answer, String> {
    let (start, answer) = match check(&root) {
        Ok(report) => (
            Start::Violations(report.violations.iter().map(Known::of).collect()),
            Answer::Nothing,
        ),
        Err(failed) => (
            Start::Failed(failed.clone()),
            Answer::Tell(format!(
                "semguard can't check this project, so this turn won't be checked: {failed}"
            )),
        ),
    };
    save(
        path,
        &Turn {
            root,
            start,
            attempts: 0,
        },
    )?;
    Ok(answer)
}

fn end(path: &Path, root: &Path, check: &Check<'_>) -> Result<Answer, String> {
    // Only compare with a turn that started in this project.
    let Some(mut turn) = load(path).filter(|turn| turn.root == root) else {
        return Ok(Answer::Nothing);
    };
    let Start::Violations(known) = &turn.start else {
        return Ok(Answer::Nothing);
    };
    let reason = match check(&turn.root) {
        // It checked when the turn started, so the turn broke it (a manifest, semguard.toml,
        // a rule).
        Err(failed) => format!(
            "semguard check could run when this turn started, and now can't. Fix what broke it:\n\n{failed}"
        ),
        Ok(report) => {
            let found = introduced(known, &report.violations);
            if !found.iter().any(|v| v.severity == Severity::Deny) {
                return Ok(Answer::Nothing);
            }
            message(&found, &report.rules)
        }
    };
    if turn.attempts >= MAX_ATTEMPTS {
        return Ok(Answer::Tell(format!(
            "semguard: this turn still breaks the project's rules after {} attempts to fix it.",
            turn.attempts
        )));
    }
    turn.attempts += 1;
    save(path, &turn)?;
    Ok(Answer::Continue(reason))
}

/// The violations that fail the check now that the turn's start didn't have. Two are the
/// same when they break the same rule about the same things (every binding but `File` and
/// `Line`), so code that moved didn't introduce one; a second one about the same things
/// did. Of those, the new ones are likeliest those at sites not seen before.
fn introduced<'a>(known: &[Known], now: &'a [Violation]) -> Vec<&'a Violation> {
    let mut had: HashMap<&Identity, usize> = HashMap::new();
    for violation in known {
        *had.entry(&violation.identity).or_default() += 1;
    }
    let sites: HashSet<(&Identity, Option<&str>)> = known
        .iter()
        .map(|v| (&v.identity, v.site.as_deref()))
        .collect();
    let identities: Vec<Identity> = now.iter().map(Identity::of).collect();
    let mut by_identity: HashMap<&Identity, Vec<usize>> = HashMap::new();
    for (index, (violation, identity)) in now.iter().zip(&identities).enumerate() {
        // Only what fails the check counts: the baseline accepts the rest.
        if violation.status == Status::New {
            by_identity.entry(identity).or_default().push(index);
        }
    }
    let mut found = HashSet::new();
    for (identity, mut group) in by_identity {
        let excess = group
            .len()
            .saturating_sub(had.get(identity).copied().unwrap_or(0));
        let seen_at = |index: &usize| {
            let site = site(&now[*index]);
            sites.contains(&(identity, site.as_deref()))
        };
        group.sort_by_key(seen_at);
        found.extend(group.into_iter().take(excess));
    }
    now.iter()
        .enumerate()
        .filter(|(index, _)| found.contains(index))
        .map(|(_, violation)| violation)
        .collect()
}

/// What the agent is told: what it introduced, why each rule exists, and what to do.
fn message(found: &[&Violation], rules: &[RuleInfo]) -> String {
    let (errors, warnings): (Vec<&Violation>, Vec<&Violation>) =
        found.iter().partition(|v| v.severity == Severity::Deny);
    let mut out = format!(
        "semguard check: this turn introduced {} of the project's rules. Fix them before you \
         finish. If a rule is wrong for this change, say so instead of working around it.\n\n",
        crate::render::plural(errors.len(), "violation", "violations")
    );
    let shown: Vec<&Violation> = errors
        .iter()
        .chain(&warnings)
        .take(SHOWN)
        .copied()
        .collect();
    for violation in &shown {
        crate::render::violation(&mut out, violation);
    }
    let hidden = errors.len() + warnings.len() - shown.len();
    if hidden > 0 {
        let _ = writeln!(
            out,
            "... and {hidden} more; run `semguard check` to see them all.\n"
        );
    }
    if !warnings.is_empty() {
        let _ = writeln!(
            out,
            "The {} don't fail the check; fix them if the fix is small.\n",
            crate::render::plural(warnings.len(), "warning", "warnings")
        );
    }
    let named: HashSet<&str> = shown.iter().map(|v| v.rule.as_str()).collect();
    let why: Vec<String> = rules
        .iter()
        .filter(|rule| named.contains(rule.name.as_str()))
        .map(|rule| {
            let mut why = format!("{} ({}): {}", rule.name, rule.path.display(), rule.summary);
            if !rule.help.is_empty() {
                let _ = write!(why, "\n{}", rule.help);
            }
            why
        })
        .collect();
    if !why.is_empty() {
        let _ = write!(out, "Why these rules exist:\n\n{}\n", why.join("\n\n"));
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use semguard_check::{Binding, Site};

    fn violation(rule: &str, symbol: &str, line: u32) -> Violation {
        Violation {
            rule: rule.to_owned(),
            severity: Severity::Deny,
            summary: format!("{rule} broke"),
            site: Some(Site {
                file: "src/a.ts".to_owned(),
                line,
            }),
            bindings: vec![("S".to_owned(), Binding::Str(symbol.to_owned()))],
            status: Status::New,
            note: None,
        }
    }

    fn known(violations: &[Violation]) -> Vec<Known> {
        violations.iter().map(Known::of).collect()
    }

    #[test]
    fn a_violation_that_moved_isn_t_introduced_and_a_second_one_is() {
        let start = known(&[violation("r", "a", 1)]);
        let moved = [violation("r", "a", 9)];
        assert_eq!(introduced(&start, &moved).len(), 0);

        let second = [violation("r", "a", 1), violation("r", "a", 5)];
        let found = introduced(&start, &second);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].site.as_ref().map(|s| s.line),
            Some(5),
            "the one at a new site"
        );
    }

    #[test]
    fn what_the_baseline_accepts_isn_t_introduced() {
        let mut accepted = violation("r", "b", 1);
        accepted.status = Status::Baselined;
        assert_eq!(introduced(&[], &[accepted]).len(), 0);
    }

    #[test]
    fn the_agent_hears_what_it_broke_and_why_the_rule_exists() {
        let rules = [RuleInfo {
            name: "r".to_owned(),
            severity: Severity::Deny,
            summary: "Keep a and b apart.".to_owned(),
            help: "Move it to shared/.".to_owned(),
            path: PathBuf::from(".semguard/rules/r.dl"),
            ignore: semguard_check::IgnorePolicy::Allow,
        }];
        let broke = violation("r", "a", 3);
        let text = message(&[&broke], &rules);
        assert!(text.starts_with("semguard check: this turn introduced 1 violation"));
        assert!(text.contains("error[r]: r broke\n  --> src/a.ts:3\n   = S: a"));
        assert!(
            text.contains("r (.semguard/rules/r.dl): Keep a and b apart.\nMove it to shared/.")
        );
    }

    #[test]
    fn only_turn_starts_and_ends_are_answered() {
        let asked = parse(r#"{"hook_event_name":"Stop","session_id":"s","cwd":"/p"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(asked.moment, Moment::End);
        assert!(
            parse(r#"{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/p"}"#)
                .unwrap()
                .is_none()
        );
        assert!(parse(r#"{"hook_event_name":"Stop"}"#).is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn a_session_id_that_isn_t_a_file_name_is_named_by_its_digest() {
        let home = Home::at(PathBuf::from("/h"));
        assert_eq!(
            turn_path(&home, Agent::Codex, "019a-b_c"),
            PathBuf::from("/h/hooks/codex/019a-b_c.json")
        );
        let odd = turn_path(&home, Agent::Claude, "../../etc/passwd");
        assert_eq!(odd.parent(), Some(Path::new("/h/hooks/claude")));
    }
}
