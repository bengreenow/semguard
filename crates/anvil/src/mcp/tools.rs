//! The tools `anvil mcp` has: what each takes, and its answer, as text for a model.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anvil_cache::{Home, Inputs, ServerMode};
use anvil_check::catalog::{self, Documented};
use anvil_check::rules::Scope;
use anvil_check::{CacheMode, Project, Report};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::Context;
use crate::{Place, render};

/// The rule language, as the `language` tool answers it.
const LANGUAGE: &str = include_str!("language.md");

/// The most answers `query` shows, unless it's asked for more.
const ANSWERS: usize = 100;
/// The most facts `facts` shows, unless it's asked for more.
const FACTS: usize = 400;

/// A tool as `tools/list` has it.
struct Tool {
    name: &'static str,
    description: &'static str,
    /// Its arguments' JSON Schema properties, and which are required.
    properties: fn() -> Value,
    required: &'static [&'static str],
}

fn root_property() -> Value {
    json!({
        "type": "string",
        "description": "The project's root, if not the one anvil mcp was started in. \
                        Relative to that one.",
    })
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "check",
        description: "Check the project's rules now, as `anvil check` does: each violation \
                      (rule, file:line, what it bound) and why its rule exists. Answered \
                      by anvil server, which keeps each project's last report.",
        properties: || json!({ "root": root_property() }),
        required: &[],
    },
    Tool {
        name: "rules",
        description: "List the project's rules, its own and its packs': what each does to \
                      a check (error, warning, off), its name, and what it asks.",
        properties: || json!({ "root": root_property() }),
        required: &[],
    },
    Tool {
        name: "rule",
        description: "One rule: what it asks and why, its severity, whether it's checked a \
                      file at a time or over the project, what it reads, and its source.",
        properties: || {
            json!({
                "name": { "type": "string", "description": "The rule's name: `no-unwrap`, or a pack's `rust/no-unwrap`." },
                "root": root_property(),
            })
        },
        required: &["name"],
    },
    Tool {
        name: "packs",
        description: "List the rule packs anvil ships, which the project has on, and where \
                      each pack's rules come from. A project turns one on with \
                      `[rules] packs = [\"rust\"]` in anvil.toml.",
        properties: || json!({ "root": root_property() }),
        required: &[],
    },
    Tool {
        name: "relations",
        description: "The relations rules read, with their arguments and what a fact of \
                      each says: the core ones (symbol, ref, dep, ...) and each language's \
                      (rust:, ts:, swift:, cs:, cargo:). Says which are a file's syntax, \
                      and the kinds of each `*:syntax`.",
        properties: || {
            json!({
                "prefix": { "type": "string", "description": "Only relations whose name starts with this: `swift:`, `ts:type`. `core` for the core ones." },
                "search": { "type": "string", "description": "Only relations whose name or description has this, case-insensitively." },
            })
        },
        required: &[],
    },
    Tool {
        name: "language",
        description: "How a rule is written: the file's shape, terms, negation, \
                      comparisons, string tests, aggregates, the library, file and project \
                      scope, base revisions, severity and packs.",
        properties: || json!({}),
        required: &[],
    },
    Tool {
        name: "query",
        description: "Run a query, or a whole draft rule (its facts and rules, then its \
                      queries), over the project's facts, without writing it. Answers each \
                      binding of its variables.",
        properties: || {
            json!({
                "query": { "type": "string", "description": "Datalog, as a rule file has it: `ref(From, To, call, File, Line), startsWith(To, \"std::env\")`." },
                "limit": { "type": "integer", "description": "The most answers shown. Default 100." },
                "root": root_property(),
            })
        },
        required: &["query"],
    },
    Tool {
        name: "facts",
        description: "A file's facts as rules see them, extracted now: a TypeScript, \
                      Swift or C# file's symbols and syntax, a Rust file's syntax. The way \
                      to learn what a relation holds before writing a rule.",
        properties: || {
            json!({
                "file": { "type": "string", "description": "The file, relative to the project's root." },
                "relations": { "type": "array", "items": { "type": "string" }, "description": "Only these relations." },
                "limit": { "type": "integer", "description": "The most facts shown. Default 400." },
                "root": root_property(),
            })
        },
        required: &["file"],
    },
    Tool {
        name: "server_status",
        description: "What anvil server runs, and the projects it keeps a report of.",
        properties: || json!({}),
        required: &[],
    },
];

/// Every tool, as `tools/list` answers.
pub fn list() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": {
                    "type": "object",
                    "properties": (tool.properties)(),
                    "required": tool.required,
                    "additionalProperties": false,
                },
            })
        })
        .collect()
}

/// The answer of the tool `name`: its text, or why it failed. An unknown tool, or
/// arguments it doesn't take, are the outer error.
pub fn call(cx: &Context, name: &str, arguments: Value) -> Result<Result<String, String>, String> {
    let answer = match name {
        "check" => check(cx, &parse::<Rooted>(arguments)?),
        "rules" => rules(cx, &parse::<Rooted>(arguments)?),
        "rule" => rule(cx, &parse::<Named>(arguments)?),
        "packs" => packs(cx, &parse::<Rooted>(arguments)?),
        "relations" => Ok(relations(&parse::<Filter>(arguments)?)),
        "language" => {
            parse::<Nothing>(arguments)?;
            Ok(LANGUAGE.to_owned())
        }
        "query" => query(cx, &parse::<Query>(arguments)?),
        "facts" => facts(cx, &parse::<Facts>(arguments)?),
        "server_status" => {
            parse::<Nothing>(arguments)?;
            server_status()
        }
        other => return Err(format!("anvil has no tool `{other}`")),
    };
    Ok(answer.map_err(|err| err.to_string()))
}

fn parse<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|err| format!("arguments: {err}"))
}

type Answer = crate::Result<String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rooted {
    root: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    name: String,
    root: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    prefix: Option<String>,
    search: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    #[serde(rename = "query")]
    text: String,
    limit: Option<usize>,
    root: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Facts {
    file: String,
    #[serde(default)]
    relations: Vec<String>,
    limit: Option<usize>,
    root: Option<PathBuf>,
}

impl Context {
    /// The root a tool is asked about: `root` against the server's, or the server's.
    fn root(&self, root: Option<&Path>) -> crate::Result<PathBuf> {
        Ok(match root {
            Some(root) => std::path::absolute(self.root.join(root))?,
            None => self.root.clone(),
        })
    }
}

fn check(cx: &Context, args: &Rooted) -> Answer {
    let root = cx.root(args.root.as_deref())?;
    let place = match &cx.cache {
        CacheMode::Home(home) if ServerMode::from_env() == ServerMode::On => Place::Server(home),
        _ => Place::Here,
    };
    let (report, served) = crate::checked(&root, &cx.cache, &place)?;
    let mut out = render::human(&report, served.as_ref());
    why(&report, &mut out);
    Ok(out)
}

/// Why each rule that has a new violation exists, after the violations.
fn why(report: &Report, out: &mut String) {
    let violated: std::collections::BTreeSet<&str> = report
        .violations
        .iter()
        .filter(|violation| violation.status == anvil_check::Status::New)
        .map(|violation| violation.rule.as_str())
        .collect();
    for rule in report
        .rules
        .iter()
        .filter(|rule| violated.contains(rule.name.as_str()))
    {
        if rule.help.is_empty() {
            continue;
        }
        let _ = write!(out, "\nWhy {}: {}\n", rule.name, rule.help);
    }
}

fn rules(cx: &Context, args: &Rooted) -> Answer {
    crate::rules_text(&cx.root(args.root.as_deref())?)
}

fn packs(cx: &Context, args: &Rooted) -> Answer {
    let root = cx.root(args.root.as_deref())?;
    let mut out = crate::packs_text(&root)?;
    for pack in anvil_check::packs::all() {
        let _ = write!(out, "\n{}: ", pack.name());
        if !pack.manifest.languages.is_empty() {
            let _ = write!(out, "for {}; ", pack.manifest.languages.join(", "));
        }
        let _ = writeln!(out, "from {}", pack.manifest.sources.join("; "));
    }
    Ok(out)
}

fn rule(cx: &Context, args: &Named) -> Answer {
    let root = cx.root(args.root.as_deref())?;
    let project = Project::open(&root, &Inputs::new())?;
    let Some(rule) = project.rules.iter().find(|rule| rule.name == args.name) else {
        let names: Vec<&str> = project.rules.iter().map(|r| r.name.as_str()).collect();
        return Err(format!(
            "the project has no rule `{}`; it has: {}",
            args.name,
            names.join(", ")
        )
        .into());
    };
    let scope = match rule.scope {
        Scope::Project => "over the project".to_owned(),
        Scope::File(language) => format!("one {} file at a time", language.as_str()),
    };
    let mut out = format!(
        "{} ({}, checked {scope})\n\n{}\n",
        rule.name,
        rule.severity.as_str(),
        rule.summary
    );
    if !rule.help.is_empty() {
        let _ = writeln!(out, "\n{}", rule.help);
    }
    let _ = writeln!(out, "\nReads: {}", rule.relations.join(", "));
    let _ = write!(
        out,
        "\n{}:\n```prolog\n{}```\n",
        rule.path.display(),
        source(&root, &rule.name, &rule.path)?
    );
    Ok(out)
}

/// A rule's source: its pack's, for a pack's rule, else its file's.
fn source(root: &Path, name: &str, path: &Path) -> crate::Result<String> {
    if let Some((pack, rule)) = name.split_once('/') {
        let found = anvil_check::packs::find(pack)
            .and_then(|pack| pack.embedded.rules.iter().find(|(n, _)| *n == rule))
            .map(|(_, source)| (*source).to_owned());
        return found.ok_or_else(|| format!("pack `{pack}` has no rule `{rule}`").into());
    }
    Ok(std::fs::read_to_string(root.join(path))?)
}

fn relations(args: &Filter) -> String {
    let search = args.search.as_deref().map(str::to_lowercase);
    let wanted = |documented: &Documented| {
        let relation = documented.relation;
        let prefixed = match args.prefix.as_deref() {
            None => true,
            Some("core") => !relation.name.contains(':'),
            Some(prefix) => relation.name.starts_with(prefix),
        };
        let found = search.as_deref().is_none_or(|search| {
            relation.name.contains(search) || relation.doc.to_lowercase().contains(search)
        });
        prefixed && found
    };
    let mut out = String::new();
    for documented in catalog::relations().iter().filter(|d| wanted(d)) {
        describe(documented, &mut out);
    }
    if out.is_empty() {
        out.push_str("No relation is named or described so.\n");
    }
    out
}

fn describe(documented: &Documented, out: &mut String) {
    let relation = documented.relation;
    let scope = documented.syntax_of.map_or_else(
        || "the project's".to_owned(),
        |language| format!("a {} file's syntax", language.as_str()),
    );
    let _ = writeln!(
        out,
        "{}  [{scope}]\n  {}",
        relation.signature(),
        relation.doc
    );
    if !documented.kinds.is_empty() {
        let _ = writeln!(out, "  Kinds: {}", documented.kinds.join(", "));
    }
}

fn query(cx: &Context, args: &Query) -> Answer {
    let root = cx.root(args.root.as_deref())?;
    let answers = crate::query_answers(&root, &cx.cache, &args.text)?;
    let limit = args.limit.unwrap_or(ANSWERS);
    let mut out = render::answers(&answers[..answers.len().min(limit)]);
    if answers.len() > limit {
        let _ = writeln!(out, "Showing {limit} of {}.", answers.len());
    }
    Ok(out)
}

fn facts(cx: &Context, args: &Facts) -> Answer {
    let root = cx.root(args.root.as_deref())?;
    let text = crate::facts_text(
        &root,
        &cx.cache,
        &args.relations,
        std::slice::from_ref(&args.file),
    )?;
    let limit = args.limit.unwrap_or(FACTS);
    let total = text.lines().count();
    let mut out: String = text.lines().take(limit).flat_map(|l| [l, "\n"]).collect();
    if total > limit {
        let _ = writeln!(out, "Showing {limit} of {total} facts.");
    }
    if total == 0 {
        out.push_str("No facts: is the file the project's, and in a language anvil reads?\n");
    }
    Ok(out)
}

fn server_status() -> Answer {
    let home = Home::from_env().ok_or("no anvil home: set ANVIL_HOME, or HOME")?;
    match anvil_server::Client::connect(&home) {
        Ok(mut client) => Ok(crate::server::status(&client.status()?)),
        Err(_) => Ok("No server is running; `check` starts one.\n".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use anvil_check::Severity;
    use anvil_check::rules::{Library, Relations, parse};

    #[test]
    fn every_example_in_the_language_guide_is_a_rule() {
        let examples: Vec<&str> = super::LANGUAGE
            .split("```prolog\n")
            .skip(1)
            .map(|block| block.split("```").next().unwrap())
            .collect();
        assert!(examples.len() >= 4);
        for example in examples {
            parse(
                "example",
                Path::new("<guide>"),
                example,
                Severity::Deny,
                &Relations::known(),
                &Library::default(),
            )
            .unwrap_or_else(|err| panic!("{err}:\n{example}"));
        }
    }

    #[test]
    fn every_tool_has_an_object_schema_naming_what_it_requires() {
        for tool in super::list() {
            let schema = &tool["inputSchema"];
            let properties = schema["properties"].as_object().unwrap();
            for required in schema["required"].as_array().unwrap() {
                assert!(
                    properties.contains_key(required.as_str().unwrap()),
                    "{tool}"
                );
            }
        }
    }
}
