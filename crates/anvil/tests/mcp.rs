//! `anvil mcp` (RFD0011): an agent asks about a project's rules, the packs, the relations
//! and the rule language, runs draft rules, and checks, over MCP on stdin and stdout.

#[allow(dead_code)]
mod common;

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{project, write};
use serde_json::{Value, json};

/// The responses `anvil mcp` writes to `messages`, in order, a line each; `server` says
/// whether checks go to `anvil server`.
fn session(root: &Path, home: &Path, server: bool, messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap(), "mcp"])
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", if server { "on" } else { "off" })
        .env_remove("CI")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in messages {
        writeln!(stdin, "{message}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn initialize(version: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": { "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } },
    })
}

fn call(id: u64, tool: &str, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    })
}

/// The text of a tool's answer, and whether it's an error.
fn text(response: &Value) -> (String, bool) {
    let result = &response["result"];
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{response}"))
        .to_owned();
    (text, result["isError"].as_bool().unwrap())
}

/// One tool's answer, in a session of its own.
fn ask(root: &Path, tool: &str, arguments: &Value) -> (String, bool) {
    let home = tempfile::tempdir().unwrap();
    let responses = session(root, home.path(), false, &[call(1, tool, arguments)]);
    text(&responses[0])
}

#[test]
fn it_answers_initialize_in_the_clients_version_and_lists_its_tools() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = session(
        tmp.path(),
        home.path(),
        false,
        &[
            initialize("2025-03-26"),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }),
        ],
    );
    assert_eq!(responses.len(), 4, "a notification has no response");
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-03-26");
    assert!(responses[0]["result"]["capabilities"]["tools"].is_object());
    let tools: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        tools,
        [
            "check",
            "rules",
            "rule",
            "packs",
            "relations",
            "language",
            "query",
            "facts",
            "server_status"
        ]
    );
    assert_eq!(responses[2]["result"], json!({}));
    assert_eq!(responses[3]["error"]["code"], -32601);
}

#[test]
fn a_version_it_doesnt_speak_is_answered_in_its_newest() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = session(tmp.path(), home.path(), false, &[initialize("1999-01-01")]);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn relations_say_each_ones_arguments_scope_and_kinds() {
    let tmp = project();
    let (all, _) = ask(tmp.path(), "relations", &json!({}));
    for relation in anvil_check::rules::produced() {
        assert!(
            all.contains(&relation.signature()),
            "{} missing",
            relation.name
        );
    }
    let (swift, _) = ask(
        tmp.path(),
        "relations",
        &json!({ "prefix": "swift:syntax" }),
    );
    assert!(
        swift.starts_with("swift:syntax(S, Kind, File, Line)  [a Swift file's syntax]"),
        "{swift}"
    );
    assert!(swift.contains("force_unwrap, force_try"), "{swift}");
    let (core, _) = ask(tmp.path(), "relations", &json!({ "prefix": "core" }));
    assert!(
        core.contains("ref(From, To, Kind, File, Line)  [the project's]"),
        "{core}"
    );
    assert!(!core.contains("rust:"), "{core}");
    let (found, _) = ask(
        tmp.path(),
        "relations",
        &json!({ "search": "STRONGLY CONNECTED" }),
    );
    assert!(found.starts_with("scc(Parent, Scc, Size)"), "{found}");
}

#[test]
fn a_rule_says_why_and_shows_its_source_a_projects_or_a_packs() {
    let tmp = project();
    write(
        tmp.path(),
        "anvil.toml",
        "[rules]\npacks = [\"rust\"]\nwarn = [\"env-chokepoint\"]\n",
    );
    let (own, failed) = ask(tmp.path(), "rule", &json!({ "name": "env-chokepoint" }));
    assert!(!failed);
    assert!(
        own.starts_with("env-chokepoint (warning, checked over the project)"),
        "{own}"
    );
    assert!(
        own.contains(".anvil/rules/env-chokepoint.dl:\n```prolog\n% Only `config`"),
        "{own}"
    );
    let (packed, _) = ask(tmp.path(), "rule", &json!({ "name": "rust/no-dbg" }));
    assert!(
        packed.starts_with("rust/no-dbg (error, checked over the project)"),
        "{packed}"
    );
    assert!(
        packed.contains("<anvil>/packs/rust/rules/no-dbg.dl:"),
        "{packed}"
    );
    let (missing, failed) = ask(tmp.path(), "rule", &json!({ "name": "nope" }));
    assert!(failed, "{missing}");
    assert!(missing.contains("no rule `nope`"), "{missing}");
}

#[test]
fn packs_say_which_are_on_and_where_their_rules_come_from() {
    let tmp = project();
    write(
        tmp.path(),
        "anvil.toml",
        "[rules]\npacks = [\"structure\"]\n",
    );
    let (packs, _) = ask(tmp.path(), "packs", &json!({}));
    assert!(packs.contains("on  structure"), "{packs}");
    assert!(packs.contains("-   swift"), "{packs}");
    assert!(
        packs.contains("swift: for swift; from https://github.com/twostraws"),
        "{packs}"
    );
}

#[test]
fn a_draft_rule_is_run_without_writing_it() {
    let tmp = project();
    let draft = "% Who reads the environment.\n\
                 reader(From) :- ref(From, To, _, _, _), startsWith(To, \"std::env::var\").\n\
                 reader(From)";
    let (answers, failed) = ask(tmp.path(), "query", &json!({ "query": draft }));
    assert!(!failed, "{answers}");
    assert!(answers.contains("From = demo::port"), "{answers}");
    assert!(answers.contains("2 answers."), "{answers}");
    let (limited, _) = ask(tmp.path(), "query", &json!({ "query": draft, "limit": 1 }));
    assert!(limited.ends_with("Showing 1 of 2.\n"), "{limited}");
    let (broken, failed) = ask(tmp.path(), "query", &json!({ "query": "nope(X)" }));
    assert!(failed, "{broken}");
}

#[test]
fn a_files_facts_are_its_syntax_too() {
    let tmp = project();
    write(
        tmp.path(),
        "src/a.rs",
        "// Calls g.\npub fn f() {\n    crate::b::g();\n}\n",
    );
    let (facts, _) = ask(
        tmp.path(),
        "facts",
        &json!({ "file": "src/a.rs", "relations": ["rust:comment"] }),
    );
    assert_eq!(
        facts,
        "rust:comment(\"src/a.rs~c0\", \"line\", \"Calls g.\", \"src/a.rs\", 1).\n"
    );
}

#[test]
fn the_language_guide_is_the_rule_language() {
    let tmp = project();
    let (guide, _) = ask(tmp.path(), "language", &json!({}));
    assert!(guide.starts_with("# anvil's rule language"));
}

#[test]
fn arguments_a_tool_doesnt_take_are_refused() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = session(
        tmp.path(),
        home.path(),
        false,
        &[
            call(1, "rules", &json!({ "rooot": "." })),
            call(2, "nope", &json!({})),
        ],
    );
    assert_eq!(responses[0]["error"]["code"], -32602, "{}", responses[0]);
    assert!(
        responses[1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no tool `nope`")
    );
}

#[test]
fn a_check_is_the_servers_and_says_why_each_rule_exists() {
    let tmp = project();
    write(
        tmp.path(),
        ".anvil/rules/no-module-cycles.dl",
        "% Modules must not depend on each other in a cycle.\n%\n% None of them can be moved alone.\n\
         scc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _), defined_at(Module, File, Line)\n",
    );
    let home = tempfile::tempdir().unwrap();
    let responses = session(
        tmp.path(),
        home.path(),
        true,
        &[
            call(1, "check", &json!({})),
            call(2, "server_status", &json!({})),
        ],
    );
    let (report, failed) = text(&responses[0]);
    assert!(!failed, "{report}");
    assert!(report.contains("error[no-module-cycles]"), "{report}");
    assert!(report.contains("warning[env-chokepoint]"), "{report}");
    assert!(
        report.contains("\nWhy no-module-cycles: None of them can be moved alone.\n"),
        "{report}"
    );
    let (status, _) = text(&responses[1]);
    assert!(status.contains(tmp.path().to_str().unwrap()), "{status}");
    let stop = Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["server", "stop"])
        .env("ANVIL_HOME", home.path())
        .output()
        .unwrap();
    assert!(stop.status.success());
}
