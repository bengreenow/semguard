//! `semguard mcp` (RFD0011, RFD0012): an agent asks about a project's rules, the packs, the
//! relations and the rule language, runs draft rules, and checks, with scripts its one
//! tool runs, over MCP on stdin and stdout.

#[allow(dead_code)]
mod common;

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{project, write};
use serde_json::{Value, json};

/// The responses `semguard mcp` writes to `messages`, after it's initialized, in order, a
/// line each; `server` says whether checks go to `semguard server`.
fn session(root: &Path, home: &Path, server: bool, messages: &[Value]) -> Vec<Value> {
    let mut all = vec![
        initialize("2025-06-18"),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    ];
    all.extend_from_slice(messages);
    let mut responses = raw_session(root, home, server, &all);
    responses.remove(0);
    // Requests are answered as they finish, not in order.
    responses.sort_by_key(|response| response["id"].as_u64());
    responses
}

/// The responses `semguard mcp` writes to `messages`, as they are.
fn raw_session(root: &Path, home: &Path, server: bool, messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap(), "mcp"])
        .env("SEMGUARD_HOME", home)
        .env("SEMGUARD_SERVER", if server { "on" } else { "off" })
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

fn execute(id: u64, code: &str) -> Value {
    call(id, "execute", &json!({ "code": code }))
}

/// What a script says, and whether it failed, in a session of its own.
fn run(root: &Path, code: &str) -> (String, bool) {
    let home = tempfile::tempdir().unwrap();
    let responses = session(root, home.path(), false, &[execute(1, code)]);
    text(&responses[0])
}

#[test]
fn it_answers_initialize_in_the_clients_version_and_has_one_tool_in_code_mode() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = raw_session(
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
    let tools = responses[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["name"], "execute");
    let description = tools[0]["description"].as_str().unwrap();
    assert!(
        description.contains("declare const semguard: {"),
        "{description}"
    );
    assert!(
        description.contains("query(source: string): Answer[];"),
        "{description}"
    );
    assert_eq!(responses[2]["result"], json!({}));
    assert_eq!(responses[3]["error"]["code"], -32601);
}

#[test]
fn a_version_it_doesnt_speak_is_answered_in_its_newest() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = raw_session(tmp.path(), home.path(), false, &[initialize("1999-01-01")]);
    let version = responses[0]["result"]["protocolVersion"].as_str().unwrap();
    assert!(version > "2025-06-18", "{version}");
}

#[test]
fn relations_say_each_ones_arguments_scope_and_kinds() {
    let tmp = project();
    let (names, _) = run(
        tmp.path(),
        "return semguard.relations().map((r) => `${r.name}(${r.args.join(', ')})`).join('\\n')",
    );
    for relation in semguard_check::rules::produced() {
        assert!(
            names.lines().any(|line| line == relation.signature()),
            "{} missing",
            relation.name
        );
    }
    let (swift, failed) = run(
        tmp.path(),
        "const r = semguard.relations().find((r) => r.name === 'swift:node');\n\
         const rs = semguard.relations().find((r) => r.name === 'rust:node');\n\
         return [r.syntax, rs.syntax, semguard.relations().find((r) => r.name === 'ref').syntax].join()",
    );
    assert!(!failed, "{swift}");
    assert_eq!(swift, "swift,rust,\n");
}

#[test]
fn a_rule_says_why_and_has_its_source_a_projects_or_a_packs() {
    let tmp = project();
    write(
        tmp.path(),
        "semguard.toml",
        "[rules]\npacks = [\"rust\"]\nwarn = [\"env-chokepoint\"]\n",
    );
    let (own, failed) = run(
        tmp.path(),
        "const r = semguard.rule('env-chokepoint');\n\
         return [r.severity, r.scope, r.path, r.reads.join(' '), r.source.split('\\n')[0]].join('|')",
    );
    assert!(!failed, "{own}");
    assert_eq!(
        own,
        "warning|project|.semguard/rules/env-chokepoint.dl|ref within|% Only `config` reads the environment.\n"
    );
    let (packed, _) = run(
        tmp.path(),
        "const r = semguard.rule('rust/no-dbg'); return `${r.severity} ${r.path}`",
    );
    assert_eq!(packed, "error <semguard>/packs/rust/rules/no-dbg.dl\n");
    let (count, _) = run(
        tmp.path(),
        "return semguard.rules().filter((r) => r.name.startsWith('rust/')).length > 40",
    );
    assert_eq!(count, "true\n");
    let (missing, failed) = run(tmp.path(), "semguard.rule('nope')");
    assert!(failed, "{missing}");
    assert!(
        missing.starts_with("Error: the project has no rule `nope`"),
        "{missing}"
    );
}

#[test]
fn packs_say_which_are_on_and_where_their_rules_come_from() {
    let tmp = project();
    write(
        tmp.path(),
        "semguard.toml",
        "[rules]\npacks = [\"structure\"]\n",
    );
    let (packs, failed) = run(
        tmp.path(),
        "const packs = semguard.packs();\n\
         const swift = packs.find((p) => p.name === 'swift');\n\
         return [packs.filter((p) => p.on).map((p) => p.name), swift.languages, swift.sources[0].startsWith('https://github.com/twostraws')]",
    );
    assert!(!failed, "{packs}");
    let packs: Value = serde_json::from_str(&packs).unwrap();
    assert_eq!(packs, json!([["structure"], ["swift"], true]));
}

#[test]
fn a_draft_rule_is_run_without_writing_it() {
    let tmp = project();
    let (answers, failed) = run(
        tmp.path(),
        "const draft = `% Who reads the environment.\n\
         reader(From) :- ref(From, To, _, _, _), startsWith(To, \"std::env::var\").\n\
         reader(From)`;\n\
         return semguard.query(draft).map((a) => a.From).sort().join(' ')",
    );
    assert!(!failed, "{answers}");
    assert_eq!(answers, "demo::config::load demo::port\n");
    let (broken, failed) = run(tmp.path(), "semguard.query('nope(X)')");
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
    let (facts, failed) = run(
        tmp.path(),
        "return semguard.facts('src/a.rs', ['rust:comment'])",
    );
    assert!(!failed, "{facts}");
    let facts: Value = serde_json::from_str(&facts).unwrap();
    assert_eq!(
        facts,
        json!([{ "relation": "rust:comment", "args": ["src/a.rs~c0", "line", "Calls g.", "src/a.rs", 1] }])
    );
}

#[test]
fn the_language_guide_is_the_rule_language() {
    let tmp = project();
    let (guide, _) = run(tmp.path(), "return semguard.language().split('\\n')[0]");
    assert_eq!(guide, "# semguard's rule language\n");
}

#[test]
fn a_failing_script_keeps_what_it_said_and_says_why() {
    let tmp = project();
    let (said, failed) = run(tmp.path(), "text('first'); null.x");
    assert!(failed);
    assert!(said.starts_with("first\nError: "), "{said}");
    let (quiet, failed) = run(tmp.path(), "semguard.rules()");
    assert!(!failed);
    assert!(quiet.starts_with("The script said nothing"), "{quiet}");
}

#[test]
fn arguments_the_tool_doesnt_take_are_refused() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let responses = session(
        tmp.path(),
        home.path(),
        false,
        &[
            call(1, "execute", &json!({ "code": "1", "rooot": "." })),
            call(2, "rules", &json!({})),
        ],
    );
    assert_eq!(responses[0]["error"]["code"], -32602, "{}", responses[0]);
    assert!(
        responses[1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no tool `rules`; it has `execute`")
    );
}

#[test]
fn a_check_is_the_servers_and_a_script_keeps_what_it_needs_of_it() {
    let tmp = project();
    write(
        tmp.path(),
        ".semguard/rules/no-module-cycles.dl",
        "% Modules must not depend on each other in a cycle.\n%\n% None of them can be moved alone.\n\
         scc(Parent, Scc, _), scc_member(Scc, Module), symbol(Module, module, _), defined_at(Module, File, Line)\n",
    );
    let home = tempfile::tempdir().unwrap();
    let responses = session(
        tmp.path(),
        home.path(),
        true,
        &[execute(
            1,
            "const report = semguard.check();\n\
                 const why = Object.fromEntries(report.rules.map((r) => [r.name, r.help]));\n\
                 text(report.violations.filter((v) => v.severity === 'error')\n\
                   .map((v) => `${v.rule} ${v.file}:${v.line} ${why[v.rule]}`).join('\\n'));\n\
                 return semguard.server().projects.length",
        )],
    );
    let (report, failed) = text(&responses[0]);
    assert!(!failed, "{report}");
    assert_eq!(
        report,
        "no-module-cycles src/a.rs:1 None of them can be moved alone.\n\
         no-module-cycles src/b.rs:1 None of them can be moved alone.\n\
         1\n"
    );
    let stop = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["server", "stop"])
        .env("SEMGUARD_HOME", home.path())
        .output()
        .unwrap();
    assert!(stop.status.success());
}
