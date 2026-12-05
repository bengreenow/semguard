//! Offer Git hooks only to a person, or when a script names them explicitly.

use std::fs;
use std::io::{self, ErrorKind, IsTerminal as _, Write as _};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Output;

use clap::ValueEnum;

use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GitHooks {
    None,
    PreCommit,
    PrePush,
    Both,
}

impl GitHooks {
    fn names(self) -> &'static [&'static str] {
        match self {
            Self::None => &[],
            Self::PreCommit => &["pre-commit"],
            Self::PrePush => &["pre-push"],
            Self::Both => &["pre-commit", "pre-push"],
        }
    }
}

pub fn setup(root: &Path, requested: Option<GitHooks>) -> Result<()> {
    if requested == Some(GitHooks::None) || (requested.is_none() && !interactive()) {
        return Ok(());
    }
    let Some(project) = Project::discover(root)? else {
        if requested.is_some() {
            return Err("Git hooks need a Git working tree; no hooks installed".into());
        }
        return Ok(());
    };
    let choice = match requested {
        Some(choice) => choice,
        None => prompt(&mut io::stdin().lock(), &mut io::stderr().lock())?,
    };
    if choice != GitHooks::None {
        project.install(root, choice)?;
    }
    Ok(())
}

fn interactive() -> bool {
    !semguard_cache::in_ci()
        && io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
}

fn prompt(input: &mut impl io::BufRead, out: &mut impl io::Write) -> io::Result<GitHooks> {
    writeln!(
        out,
        "Run semguard on the working tree before committing or pushing HEAD?"
    )?;
    loop {
        write!(out, "Git hooks: [none] / pre-commit / pre-push / both: ")?;
        out.flush()?;
        let mut line = String::new();
        input.read_line(&mut line)?;
        match line.trim() {
            "" => return Ok(GitHooks::None),
            name => match GitHooks::from_str(name, true) {
                Ok(choice) => return Ok(choice),
                Err(_) => writeln!(out, "Choose none, pre-commit, pre-push, or both.")?,
            },
        }
    }
}

/// The initialized project, relative to the repository root where Git runs its hooks.
/// Linked worktrees share hooks, but each must check its own copy of the project.
struct Project {
    relative: PathBuf,
}

impl Project {
    fn discover(root: &Path) -> Result<Option<Self>> {
        let output = match query(root, &["rev-parse", "--show-toplevel"]) {
            Ok(output) if output.status.success() => output,
            Ok(_) => return Ok(None),
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let repo = absolute_path(output)?.canonicalize()?;
        let relative = root.canonicalize()?.strip_prefix(repo)?.to_owned();
        Ok(Some(Self { relative }))
    }

    fn install(&self, root: &Path, choice: GitHooks) -> Result<()> {
        let directory = hooks_directory(root)?;
        for name in choice.names() {
            let hook = directory.join(name);
            let script = self.script(name)?;
            if write_new_hook(&hook, &script)? {
                println!("Installed {}.", hook.display());
            } else {
                println!("{} already exists; left it unchanged.", hook.display());
            }
        }
        Ok(())
    }

    fn script(&self, name: &str) -> Result<String> {
        // Use a relative POSIX shell path in a single-quoted literal, also on Git for Windows.
        let mut path = String::from(".");
        for component in &self.relative {
            path.push('/');
            path.push_str(
                component
                    .to_str()
                    .ok_or("Git hook project path is not UTF-8")?,
            );
        }
        let path = path.replace('\'', "'\\''");
        let push = if name == "pre-push" {
            include_str!("pre-push.sh")
        } else {
            ""
        };
        Ok(format!(
            "#!/bin/sh\n# Installed by semguard init.\nproject='{path}'\n{push}{}",
            include_str!("check.sh")
        ))
    }
}

fn query(root: &Path, args: &[&str]) -> io::Result<Output> {
    std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
}

fn absolute_path(output: Output) -> Result<PathBuf> {
    if !output.status.success() {
        return Err(format!(
            "git: {}",
            String::from_utf8_lossy(&output.stderr).trim_end()
        )
        .into());
    }
    let raw = String::from_utf8(output.stdout)?;
    let path = Path::new(raw.strip_suffix('\n').unwrap_or(&raw));
    if !path.is_absolute() {
        return Err("Git did not return an absolute path".into());
    }
    Ok(path.to_owned())
}

fn hooks_directory(root: &Path) -> Result<PathBuf> {
    // A hook manager or a global hooks directory may be responsible for many repositories.
    let setting = query(root, &["config", "--get", "core.hooksPath"])?;
    match setting.status.code() {
        Some(1) => {}
        Some(0) => return Err("core.hooksPath is set; add `semguard check` to your hook manager instead. No hooks installed".into()),
        _ => return Err("could not read Git's core.hooksPath; no hooks installed".into()),
    }
    let dir = absolute_path(query(
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", "hooks"],
    )?)?;
    if dir.is_symlink() {
        return Err("Git's hooks directory is a symlink; add `semguard check` to your existing hooks instead".into());
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Publish the complete, executable hook without ever replacing another hook or symlink.
fn write_new_hook(path: &Path, script: &str) -> io::Result<bool> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("missing Git hooks directory"))?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(script.as_bytes())?;
    #[cfg(unix)]
    {
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    match file.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(err) if err.error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_or_eof_declines_and_a_typo_needs_an_explicit_choice() {
        for (answer, expected) in [
            ("", GitHooks::None),
            ("\n", GitHooks::None),
            ("nope\npre-push\n", GitHooks::PrePush),
        ] {
            let mut out = Vec::new();
            assert_eq!(prompt(&mut answer.as_bytes(), &mut out).unwrap(), expected);
            assert!(String::from_utf8(out).unwrap().contains("[none]"));
        }
    }
}
