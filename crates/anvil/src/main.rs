//! `anvil`: check a project's rules, ask its graph questions, and print its facts.

mod init;
mod render;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anvil_cache::{Home, Inputs};
use anvil_check::evaluate::Store;
use anvil_check::rules::{Relations, parse};
use anvil_check::{CacheMode, Project, Severity, find_root};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    version,
    about = "Keep your program's shape: rules over its graph, checked on every change."
)]
struct Cli {
    /// The project's root. Default: the nearest directory with an anvil.toml or an .anvil
    /// directory, from the current one.
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    /// Compute everything, keeping nothing in ~/.anvil.
    #[arg(long, global = true)]
    no_cache: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run every rule; exit 1 if a rule that denies has a violation.
    Check {
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
    /// Answer a Datalog query over the project's facts.
    Query {
        /// One or more datafox queries, separated by `;`.
        query: String,
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
    /// Print the facts rules see: every relation, or the ones named.
    Facts { relations: Vec<String> },
    /// List the project's rules.
    Rules,
    /// Write an anvil.toml and a first rule, if the project has neither.
    Init,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Human,
    Json,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("anvil: {err}");
            let mut source = std::error::Error::source(&*err);
            while let Some(cause) = source {
                eprintln!("  caused by: {cause}");
                source = cause.source();
            }
            ExitCode::from(2)
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(cli: Cli) -> Result<ExitCode> {
    let root = match cli.root {
        Some(root) => root,
        None => find_root(&std::env::current_dir()?),
    };
    let cache = match (cli.no_cache, Home::from_env()) {
        (false, Some(home)) => CacheMode::Home(home),
        _ => CacheMode::Disabled,
    };
    match cli.command {
        Command::Check { format } => check(&root, &cache, format),
        Command::Query { query, format } => query_command(&root, &cache, &query, format),
        Command::Facts { relations } => facts(&root, &cache, &relations),
        Command::Rules => rules(&root),
        Command::Init => init::run(&root).map(|()| ExitCode::SUCCESS),
    }
}

fn check(root: &Path, cache: &CacheMode, format: Format) -> Result<ExitCode> {
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs)?;
    let analysis = project.analyze(cache, &inputs)?;
    let report = project.evaluate(&analysis)?;
    // The process is about to exit, and freeing the graph and its facts one allocation at a
    // time costs more than the rest of a cached check (140 ms of rust-analyzer's 500).
    std::mem::forget(analysis);
    match format {
        Format::Human => print!("{}", render::human(&report)),
        Format::Json => println!("{}", render::json(&report)),
    }
    Ok(if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn query_command(root: &Path, cache: &CacheMode, query: &str, format: Format) -> Result<ExitCode> {
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs)?;
    let rule = parse(
        "query",
        Path::new("<query>"),
        query,
        Severity::Deny,
        &Relations::known(),
    )?;
    let analysis = project.analyze(cache, &inputs)?;
    let store = Store::new(&analysis.facts, rule.relations.iter().map(String::as_str));
    let mut answers = Vec::new();
    for query in &rule.queries {
        answers.extend(store.answers(query, &rule.variables)?);
    }
    match format {
        Format::Human => print!("{}", render::answers(&answers)),
        Format::Json => println!("{}", render::answers_json(&answers)),
    }
    Ok(ExitCode::SUCCESS)
}

fn facts(root: &Path, cache: &CacheMode, relations: &[String]) -> Result<ExitCode> {
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs)?;
    let analysis = project.analyze(cache, &inputs)?;
    let mut out = String::new();
    for (relation, tuples) in analysis.facts.relations() {
        if relations.is_empty() || relations.iter().any(|wanted| wanted == relation) {
            for tuple in tuples {
                out.push_str(&render::fact(relation, tuple));
                out.push('\n');
            }
        }
    }
    print!("{out}");
    Ok(ExitCode::SUCCESS)
}

fn rules(root: &Path) -> Result<ExitCode> {
    let inputs = Inputs::new();
    let project = Project::open(root, &inputs)?;
    for rule in &project.rules {
        println!(
            "{:<8} {:<24} {}",
            rule.severity.as_str(),
            rule.name,
            rule.summary
        );
    }
    Ok(ExitCode::SUCCESS)
}
