//! The functions a script's `semguard` has (`semguard.d.ts`), each answering JSON.

use std::path::Path;

use semguard_cache::{Home, Inputs, ServerMode};
use semguard_check::catalog;
use semguard_check::rules::{Rule, Scope};
use semguard_check::{CacheMode, Project};
use semguard_graph::FactValue;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Place, render};

/// The rule language, as `semguard.language()` answers it.
pub const LANGUAGE: &str = include_str!("language.md");

/// Each function's name and its parameters' names, as `semguard.d.ts` declares them.
pub const FUNCTIONS: &[(&str, &[&str])] = &[
    ("check", &[]),
    ("rules", &[]),
    ("rule", &["name"]),
    ("packs", &[]),
    ("relations", &[]),
    ("language", &[]),
    ("query", &["source"]),
    ("facts", &["file", "relations"]),
    ("server", &[]),
];

/// The project a script asks about, and where its checks go.
pub struct Asked<'a> {
    pub root: &'a Path,
    pub cache: &'a CacheMode,
}

/// The answer of the function `name` to `arguments`, or why it failed.
pub fn call(at: &Asked<'_>, name: &str, arguments: Value) -> Result<Value, String> {
    let answer = match name {
        "check" => check(at),
        "rules" => rules(at.root),
        "rule" => rule(at.root, &parse::<Named>(arguments)?.name),
        "packs" => packs(at.root),
        "relations" => Ok(relations()),
        "language" => Ok(json!(LANGUAGE)),
        "query" => query(at, &parse::<Source>(arguments)?.source),
        "facts" => facts(at.root, &parse::<Facts>(arguments)?),
        "server" => server(),
        other => return Err(format!("semguard has no function `{other}`")),
    };
    answer.map_err(|err| err.to_string())
}

fn parse<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|err| format!("arguments: {err}"))
}

type Answer = crate::Result<Value>;

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Source {
    source: String,
}

#[derive(Deserialize)]
struct Facts {
    file: String,
    #[serde(default)]
    relations: Option<Vec<String>>,
}

fn check(at: &Asked<'_>) -> Answer {
    let place = match at.cache {
        CacheMode::Home(home) if ServerMode::from_env() == ServerMode::On => Place::Server(home),
        _ => Place::Here,
    };
    let (report, served) = crate::checked(at.root, at.cache, &place)?;
    let served = served.as_ref().map(render::Served::json);
    Ok(serde_json::to_value(semguard_check::json::report(
        &report,
        served.as_ref(),
    ))?)
}

fn rules(root: &Path) -> Answer {
    let project = Project::open(root, &Inputs::new())?;
    Ok(project.rules.iter().map(rule_json).collect())
}

fn rule_json(rule: &Rule) -> Value {
    let scope = match rule.scope {
        Scope::Project => "project",
        Scope::File(language) => language.id(),
    };
    json!({
        "name": rule.name,
        "severity": rule.severity.as_str(),
        "summary": rule.summary,
        "help": rule.help,
        "path": rule.path.to_string_lossy(),
        "scope": scope,
        "reads": rule.relations,
    })
}

fn rule(root: &Path, name: &str) -> Answer {
    let project = Project::open(root, &Inputs::new())?;
    let Some(rule) = project.rules.iter().find(|rule| rule.name == name) else {
        let names: Vec<&str> = project.rules.iter().map(|r| r.name.as_str()).collect();
        return Err(format!(
            "the project has no rule `{name}`; it has: {}",
            names.join(", ")
        )
        .into());
    };
    let mut answer = rule_json(rule);
    answer["source"] = json!(source(root, &rule.name, &rule.path)?);
    Ok(answer)
}

/// A rule's source: its pack's, for a pack's rule, else its file's.
fn source(root: &Path, name: &str, path: &Path) -> crate::Result<String> {
    if let Some((pack, rule)) = name.split_once('/') {
        let found = semguard_check::packs::find(pack)
            .and_then(|pack| pack.rules.iter().find(|(n, _)| *n == rule))
            .map(|(_, source)| (*source).to_owned());
        return found.ok_or_else(|| format!("pack `{pack}` has no rule `{rule}`").into());
    }
    Ok(std::fs::read_to_string(root.join(path))?)
}

fn packs(root: &Path) -> Answer {
    let config = semguard_check::config::Config::load(root, &Inputs::new())?;
    let packs = semguard_check::packs::all().iter().map(|pack| {
        let rules: Vec<Value> = pack
            .rules
            .iter()
            .map(|(name, _)| json!({ "name": name, "severity": pack.manifest.severity(name).as_str() }))
            .collect();
        json!({
            "name": pack.name,
            "on": config.packs.iter().any(|name| name == pack.name),
            "summary": pack.manifest.summary,
            "languages": pack.manifest.languages,
            "sources": pack.manifest.sources,
            "rules": rules,
        })
    });
    Ok(packs.collect())
}

fn relations() -> Value {
    catalog::relations()
        .iter()
        .map(|documented| {
            let relation = documented.relation;
            json!({
                "name": relation.name,
                "args": relation.args,
                "doc": relation.doc,
                "syntax": documented.syntax_of.map(semguard_check::rules::Language::id),
                "kinds": documented.kinds,
            })
        })
        .collect()
}

fn query(at: &Asked<'_>, source: &str) -> Answer {
    let answers = crate::query_answers(at.root, at.cache, source)?;
    Ok(render::answers_json(&answers))
}

fn facts(root: &Path, args: &Facts) -> Answer {
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs)?;
    let facts = project.file_facts(&args.file, &inputs)?;
    let wanted = |relation: &str| {
        args.relations
            .as_ref()
            .is_none_or(|wanted| wanted.iter().any(|w| w == relation))
    };
    let mut out = Vec::new();
    for (relation, tuples) in facts.relations().filter(|(r, _)| wanted(r)) {
        for tuple in tuples {
            let values: Vec<Value> = tuple
                .iter()
                .map(|value| match value {
                    FactValue::Str(text) => json!(text.as_ref()),
                    FactValue::Int(number) => json!(number),
                })
                .collect();
            out.push(json!({ "relation": relation, "args": values }));
        }
    }
    Ok(Value::Array(out))
}

fn server() -> Answer {
    let home = Home::from_env().ok_or("no semguard home: set SEMGUARD_HOME, or HOME")?;
    let Ok(mut client) = semguard_server::Client::connect(&home) else {
        return Ok(Value::Null);
    };
    let status = client.status()?;
    let projects: Vec<Value> = status
        .projects
        .iter()
        .map(|project| {
            json!({
                "root": project.root.to_string_lossy(),
                "inputs": project.inputs,
                "checked_ago_s": project.checked_ago.map(|ago| ago.as_secs_f64()),
                "checks": project.checks,
                "reused": project.reused,
                "watching": project.watching,
            })
        })
        .collect();
    Ok(json!({
        "version": status.about.version,
        "pid": status.about.pid,
        "up_s": status.about.up.as_secs_f64(),
        "projects": projects,
    }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use semguard_check::Severity;
    use semguard_check::rules::{Library, Relations, parse};

    use super::{FUNCTIONS, LANGUAGE};

    /// The declarations a script is told about.
    const DECLARED: &str = include_str!("semguard.d.ts");

    #[test]
    fn every_function_is_declared_with_its_parameters() {
        let block = DECLARED
            .split("declare const semguard: {")
            .nth(1)
            .and_then(|rest| rest.split("\n};").next())
            .unwrap();
        let declared: Vec<&str> = block
            .lines()
            .filter(|line| !line.trim_start().starts_with("/**"))
            .filter_map(|line| line.trim().split('(').next())
            .filter(|name| !name.is_empty())
            .collect();
        let names: Vec<&str> = FUNCTIONS.iter().map(|(name, _)| *name).collect();
        assert_eq!(declared, names);
        for (name, params) in FUNCTIONS {
            let line = block
                .lines()
                .find(|line| line.trim().starts_with(&format!("{name}(")))
                .unwrap();
            for param in *params {
                assert!(line.contains(param), "{line} lacks {param}");
            }
        }
    }

    #[test]
    fn every_example_in_the_language_guide_is_a_rule() {
        let examples: Vec<&str> = LANGUAGE
            .split("```prolog\n")
            .skip(1)
            .map(|block| block.split("```").next().unwrap())
            .collect();
        assert!(examples.len() >= 3);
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
}
