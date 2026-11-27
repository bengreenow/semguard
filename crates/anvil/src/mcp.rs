//! `anvil mcp`: anvil as a Model Context Protocol server on stdin and stdout (RFD0011).
//!
//! It has one tool, `execute`, in code mode (RFD0012): an agent writes a script that
//! calls `anvil.check()`, `anvil.rules()`, `anvil.query(..)` and the rest (`anvil.d.ts`,
//! which the tool's description is), and only what the script says reaches the model. So
//! an agent filters a check to the file it edited, or joins a rule to its relations, in
//! one call, and reads a few lines instead of every violation. A check is answered by
//! `anvil server`, started if none runs, as `anvil check`'s is. The rest is this
//! binary's, which is the server's build.
//!
//! The protocol is JSON-RPC 2.0, a message a line. anvil answers `initialize`, `ping`,
//! `tools/list` and `tools/call`, and has no resources, prompts or notifications of its
//! own.

mod api;
mod script;

use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use anvil_check::CacheMode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Result;

/// The protocol revisions anvil speaks, newest first: it answers in the client's if it's
/// one of these, else in the newest.
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// What every tool call is answered in: the project it's about, unless it names another,
/// and where checks go.
pub struct Context {
    pub root: PathBuf,
    pub cache: CacheMode,
}

/// Answers messages on stdin until it closes.
///
/// # Errors
/// If stdin or stdout fail.
pub fn run(root: PathBuf, cache: CacheMode) -> Result<ExitCode> {
    let cx = Context { root, cache };
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = answer(&cx, &line) {
            let mut text = serde_json::to_string(&response)?;
            text.push('\n');
            stdout.write_all(text.as_bytes())?;
            stdout.flush()?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The response to a message, or `None` for a notification.
fn answer(cx: &Context, line: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(err) => return Some(error(&Value::Null, PARSE_ERROR, &err.to_string())),
    };
    let id = message.get("id")?.clone();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => result(&id, &initialize(&params)),
        "ping" => result(&id, &json!({})),
        "tools/list" => result(&id, &json!({ "tools": [tool()] })),
        "tools/call" => match call(cx, &params) {
            Ok(called) => result(&id, &called),
            Err(message) => error(&id, INVALID_PARAMS, &message),
        },
        other => error(
            &id,
            METHOD_NOT_FOUND,
            &format!("anvil has no method `{other}`"),
        ),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .iter()
        .find(|version| Some(**version) == asked)
        .unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "anvil", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

const INSTRUCTIONS: &str = "anvil checks a project's rules: Datalog over its program's \
graph and syntax. Its one tool, `execute`, runs a JavaScript script against `anvil`: \
`anvil.check()` says what breaks the rules now, `anvil.rules()` and `anvil.rule(name)` \
what they are and why, `anvil.relations()` and `anvil.language()` how to write one, \
`anvil.facts(file)` a file's facts, and `anvil.query(source)` runs a draft rule. Filter \
in the script, and say only what you need.";

/// What the tool's description says, before the declarations.
const DESCRIPTION: &str = "Run a JavaScript script against anvil, the project's rule \
checker. The input is the body of an async function, in a QuickJS sandbox without Node, \
files, network or timers: `return` and top-level `await` work. Only what the script says \
(`text(value)`, `console.log(...)`, a `return`ed value) reaches you, cut at 40000 \
characters, so filter, count and join in the script. For example, the new errors in one \
file, with why their rules exist:\n\n\
```js\n\
const report = anvil.check();\n\
const why = Object.fromEntries(report.rules.map((r) => [r.name, r.help]));\n\
return report.violations\n\
  .filter((v) => v.status === \"new\" && v.file === \"src/lib.rs\")\n\
  .map((v) => `${v.rule} ${v.file}:${v.line} ${JSON.stringify(v.bindings)}\\n  ${why[v.rule]}`)\n\
  .join(\"\\n\");\n\
```\n\n\
The script has these globals:\n\n";

/// The declarations a script is written against.
const DECLARATIONS: &str = include_str!("mcp/anvil.d.ts");

/// `execute`, as `tools/list` has it.
fn tool() -> Value {
    json!({
        "name": "execute",
        "description": format!("{DESCRIPTION}```ts\n{DECLARATIONS}```\n"),
        "inputSchema": {
            "type": "object",
            "properties": {
                "code": {
                    "type": "string",
                    "description": "JavaScript: the body of an async function.",
                },
                "root": {
                    "type": "string",
                    "description": "The project's root, if not the one anvil mcp was started in. Relative to that one.",
                },
            },
            "required": ["code"],
            "additionalProperties": false,
        },
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Execute {
    code: String,
    root: Option<PathBuf>,
}

/// A tool's answer: what the script said, flagged as an error if it failed, as MCP has
/// tool errors reported to the model rather than as protocol errors.
fn call(cx: &Context, params: &Value) -> std::result::Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("tools/call needs a tool's `name`")?;
    if name != "execute" {
        return Err(format!("anvil has no tool `{name}`; it has `execute`"));
    }
    let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
    let execute: Execute =
        serde_json::from_value(arguments).map_err(|err| format!("arguments: {err}"))?;
    let root = match &execute.root {
        Some(root) => std::path::absolute(cx.root.join(root)).map_err(|err| err.to_string())?,
        None => cx.root.clone(),
    };
    let cache = cx.cache.clone();
    let host = move |function: &str, arguments: Value| {
        let asked = api::Asked {
            root: &root,
            cache: &cache,
        };
        api::call(&asked, function, arguments)
    };
    let functions = script::Api {
        namespace: "anvil",
        functions: api::FUNCTIONS,
    };
    let ran = script::run(&execute.code, &functions, Rc::new(host));
    let mut text = ran.output;
    if let Some(error) = &ran.error {
        let _ = writeln!(text, "Error: {error}");
    }
    if text.is_empty() {
        text.push_str("The script said nothing: `return` or `text()` what you want to see.\n");
    }
    Ok(json!({
        "content": [{ "type": "text", "text": text }],
        "isError": ran.error.is_some(),
    }))
}

fn result(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
