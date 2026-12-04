//! `semguard server`, and `semguard check` asking it (RFD0002).

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use semguard_cache::Home;
use semguard_check::Violation;
use semguard_server::{CallError, CheckFailure, Checked, Client, Launcher, Reply, Status};

use crate::{Result, ServerCommand};

/// Checks `root` in the server of this build, starting it if none runs: the report in the
/// form `T` reads it, or the check's own error.
///
/// # Errors
/// If no server answers; the check is to be done in this process.
pub fn check<T: Reply>(
    home: &Home,
    root: &Path,
) -> std::result::Result<std::result::Result<T, CheckFailure>, CallError> {
    Launcher::new(home).connect()?.check(root)
}

pub fn check_streaming(
    home: &Home,
    root: &Path,
    receive: &mut dyn FnMut(&[Violation]),
) -> std::result::Result<std::result::Result<Checked, CheckFailure>, CallError> {
    Launcher::new(home)
        .connect()?
        .check_streaming(root, receive)
}

pub fn run(home: &Home, command: Option<ServerCommand>) -> Result<ExitCode> {
    let Some(command) = command else {
        semguard_server::server::serve(home, |socket| {
            println!("semguard server: answering on {}", socket.display());
        })?;
        return Ok(ExitCode::SUCCESS);
    };
    let Ok(mut client) = Client::connect(home) else {
        println!("No server is running.");
        return Ok(ExitCode::SUCCESS);
    };
    match command {
        ServerCommand::Status => print!("{}", status(&client.status()?)),
        ServerCommand::Stop => {
            let pid = client.about()?.pid;
            client.stop()?;
            println!("Stopped the server (pid {pid}).");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn status(status: &Status) -> String {
    use std::fmt::Write as _;
    let about = &status.about;
    let mut out = format!(
        "semguard server {}, pid {}, up {}.\n",
        about.version,
        about.pid,
        ago(about.up)
    );
    for project in &status.projects {
        let kept = match (project.inputs, project.checked_ago) {
            (Some(inputs), Some(ago_)) => format!("{inputs} inputs, checked {} ago", ago(ago_)),
            _ => "no report".to_owned(),
        };
        let _ = writeln!(
            out,
            "{}\n  {kept}; {} checks, {} reused{}",
            project.root.display(),
            project.checks,
            project.reused,
            if project.watching { "; watching" } else { "" }
        );
    }
    if status.projects.is_empty() {
        out.push_str("No projects yet.\n");
    }
    out
}

/// A duration, to the second, as a person says it: `3m12s`.
fn ago(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m{s}s"),
        (h, m, _) => format!("{h}h{m}m"),
    }
}
