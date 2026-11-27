//! `anvil mcp`: anvil as a Model Context Protocol server on stdin and stdout (RFD0011).
//!
//! An agent starts it in its project and asks, with its tools, what the project's rules
//! are and why, which packs there are, what relations a rule can read, how a rule is
//! written, what a draft rule finds, and what a check finds. A check is answered by
//! `anvil server`, started if none runs, as `anvil check`'s is. The rest is this binary's,
//! which is the server's build.
//!
//! The protocol is JSON-RPC 2.0, a message a line. anvil answers `initialize`, `ping`,
//! `tools/list` and `tools/call`, and has no resources, prompts or notifications of its
//! own.

mod tools;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anvil_check::CacheMode;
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
        "tools/list" => result(&id, &json!({ "tools": tools::list() })),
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
graph and syntax. `check` says what breaks them now. `rules` and `rule` say what the \
project's rules are and why. `relations` and `language` say how to write one, `facts` \
shows a file's facts, and `query` runs a draft rule without writing it.";

/// A tool's answer: its text, flagged as an error if the tool failed, as MCP has tool
/// errors reported to the model rather than as protocol errors.
fn call(cx: &Context, params: &Value) -> std::result::Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("tools/call needs a tool's `name`")?;
    let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
    let (text, failed) = match tools::call(cx, name, arguments)? {
        Ok(text) => (text, false),
        Err(err) => (err, true),
    };
    Ok(json!({
        "content": [{ "type": "text", "text": text }],
        "isError": failed,
    }))
}

fn result(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
