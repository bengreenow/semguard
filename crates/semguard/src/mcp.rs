//! `semguard mcp`: semguard as a Model Context Protocol server on stdin and stdout (RFD0011).
//!
//! It has one tool, `execute`, in code mode (RFD0012): an agent writes a script that
//! calls `semguard.check()`, `semguard.rules()`, `semguard.query(..)` and the rest (`semguard.d.ts`,
//! which the tool's description is), and only what the script says reaches the model. So
//! an agent filters a check to the file it edited, or joins a rule to its relations, in
//! one call, and reads a few lines instead of every violation. A check is answered by
//! `semguard server`, started if none runs, as `semguard check`'s is. The rest is this
//! binary's, which is the server's build.
//!
//! The protocol is the official Rust SDK's (`rmcp`), on stdin and stdout: semguard is a
//! `ServerHandler` with one tool, and has no resources, prompts or notifications of its
//! own.

mod api;
mod script;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use semguard_check::CacheMode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Result;

/// What every script runs in: the project it's about, unless it names another, and
/// where checks go.
#[derive(Clone)]
pub struct Semguard {
    pub root: PathBuf,
    pub cache: CacheMode,
}

/// Answers messages on stdin until it closes.
///
/// # Errors
/// If stdin or stdout fail, or the client's first message isn't `initialize`.
pub fn run(root: PathBuf, cache: CacheMode) -> Result<ExitCode> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let server = Semguard { root, cache }
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|err| err.to_string())?;
        server.waiting().await.map_err(|err| err.to_string())?;
        Ok(ExitCode::SUCCESS)
    })
}

impl ServerHandler for Semguard {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("semguard", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = std::result::Result<ListToolsResult, ErrorData>> + Send + '_ {
        std::future::ready(Ok(ListToolsResult::with_all_items(vec![tool()])))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        if request.name != "execute" {
            return Err(ErrorData::invalid_params(
                format!("semguard has no tool `{}`; it has `execute`", request.name),
                None,
            ));
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let execute: Execute = serde_json::from_value(arguments)
            .map_err(|err| ErrorData::invalid_params(format!("arguments: {err}"), None))?;
        let semguard = self.clone();
        // A script blocks while it runs, and its engine isn't `Send`: it runs, and is
        // made, on a thread of its own.
        let said = tokio::task::spawn_blocking(move || semguard.execute(&execute))
            .await
            .map_err(|err| ErrorData::internal_error(err.to_string(), None))?
            .map_err(|err| ErrorData::invalid_params(err, None))?;
        Ok(said.into())
    }
}

const INSTRUCTIONS: &str = "semguard checks a project's rules: Datalog over its program's \
graph and syntax. Its one tool, `execute`, runs a JavaScript script against `semguard`: \
`semguard.check()` says what breaks the rules now, `semguard.rules()` and `semguard.rule(name)` \
what they are and why, `semguard.relations()` and `semguard.language()` how to write one, \
`semguard.facts(file)` a file's facts, and `semguard.query(source)` runs a draft rule. Filter \
in the script, and say only what you need.";

/// What the tool's description says, before the declarations.
const DESCRIPTION: &str = "Run a JavaScript script against semguard, the project's rule \
checker. The input is the body of an async function, in a QuickJS sandbox without Node, \
files, network or timers: `return` and top-level `await` work. Only what the script says \
(`text(value)`, `console.log(...)`, a `return`ed value) reaches you, cut at 40000 \
characters, so filter, count and join in the script. For example, the new errors in one \
file, with why their rules exist:\n\n\
```js\n\
const report = semguard.check();\n\
const why = Object.fromEntries(report.rules.map((r) => [r.name, r.help]));\n\
return report.violations\n\
  .filter((v) => v.status === \"new\" && v.file === \"src/lib.rs\")\n\
  .map((v) => `${v.rule} ${v.file}:${v.line} ${JSON.stringify(v.bindings)}\\n  ${why[v.rule]}`)\n\
  .join(\"\\n\");\n\
```\n\n\
The script has these globals:\n\n";

/// The declarations a script is written against.
const DECLARATIONS: &str = include_str!("mcp/semguard.d.ts");

/// `execute`, as `tools/list` has it.
fn tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "code": {
                "type": "string",
                "description": "JavaScript: the body of an async function.",
            },
            "root": {
                "type": "string",
                "description": "The project's root, if not the one semguard mcp was started in. Relative to that one.",
            },
        },
        "required": ["code"],
        "additionalProperties": false,
    });
    let Value::Object(schema) = schema else {
        unreachable!("a schema is an object")
    };
    Tool::new(
        "execute",
        format!("{DESCRIPTION}```ts\n{DECLARATIONS}```\n"),
        Arc::new(schema),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Execute {
    code: String,
    root: Option<PathBuf>,
}

impl Semguard {
    /// What the script said, flagged as an error if it failed, as MCP has tool errors
    /// reported to the model rather than as protocol errors; or why it couldn't run.
    fn execute(&self, execute: &Execute) -> std::result::Result<CallToolResult, String> {
        let root = match &execute.root {
            Some(root) => {
                std::path::absolute(self.root.join(root)).map_err(|err| err.to_string())?
            }
            None => self.root.clone(),
        };
        let cache = self.cache.clone();
        let host = move |function: &str, arguments: Value| {
            let asked = api::Asked {
                root: &root,
                cache: &cache,
            };
            api::call(&asked, function, arguments)
        };
        let functions = script::Api {
            namespace: "semguard",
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
        let content = vec![ContentBlock::text(text)];
        Ok(if ran.error.is_some() {
            CallToolResult::error(content)
        } else {
            CallToolResult::success(content)
        })
    }
}
