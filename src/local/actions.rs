use std::fs;
use std::path::Path;

use super::staged::unmerged_paths;
use super::{git, git_with_stdin, ref_exists};
use crate::runner::CommandRunner;

const NOTHING_STAGED: &str = "Nothing is staged to commit";
const PULL_CONFLICTS: &str =
    "The pull stopped on conflicts: resolve them, stage the files and commit";
const REBASE_CONFLICTS: &str =
    "The pull stopped on conflicts: resolve them, stage the files and run git rebase --continue";

#[derive(Clone, Debug, PartialEq)]
pub enum GitAction {
    Stage(Vec<String>),
    Unstage(Vec<String>),
    Commit(String),
    Pull,
    Push,
}

impl GitAction {
    /// Whether git may ask on the terminal: for an SSH passphrase or password on pull and push,
    /// or for a signing PIN on commit.
    pub fn may_prompt(&self) -> bool {
        matches!(
            self,
            GitAction::Commit(_) | GitAction::Pull | GitAction::Push
        )
    }
}

/// Runs `action` in the repository at `root`; `Ok` is the text for the status bar.
pub fn run_git_action(
    runner: &dyn CommandRunner,
    root: &str,
    action: &GitAction,
) -> Result<String, String> {
    run(runner, root, action).map_err(|error| one_line_error(&error))
}

fn run(runner: &dyn CommandRunner, root: &str, action: &GitAction) -> Result<String, String> {
    match action {
        GitAction::Stage(paths) => stage(runner, root, paths),
        GitAction::Unstage(paths) => unstage(runner, root, paths),
        GitAction::Commit(message) => commit(runner, root, message),
        GitAction::Pull => pull(runner, root),
        GitAction::Push => git(runner, root, &["push"]).map(|_| "Pushed".to_string()),
    }
}

fn stage(runner: &dyn CommandRunner, root: &str, paths: &[String]) -> Result<String, String> {
    if let Some(path) = with_conflict_markers(runner, root, paths)? {
        return Err(format!("Resolve the conflict in {path} first"));
    }
    let args = ["update-index", "--add", "--remove", "-z", "--stdin"];
    git_with_paths(runner, root, &args, paths)?;
    Ok(String::new())
}

fn unstage(runner: &dyn CommandRunner, root: &str, paths: &[String]) -> Result<String, String> {
    let args: &[&str] = if ref_exists(runner, root, "HEAD") {
        &[
            "--literal-pathspecs",
            "restore",
            "--staged",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ]
    } else {
        &[
            "--literal-pathspecs",
            "rm",
            "--cached",
            "-r",
            "--quiet",
            "--ignore-unmatch",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ]
    };
    git_with_paths(runner, root, args, paths)?;
    Ok(String::new())
}

fn commit(runner: &dyn CommandRunner, root: &str, message: &str) -> Result<String, String> {
    // A merge resolved by keeping this side stages nothing, but still needs its commit.
    if !ref_exists(runner, root, "MERGE_HEAD")
        && git(runner, root, &["diff", "--cached", "--quiet"]).is_ok()
    {
        return Err(NOTHING_STAGED.to_string());
    }
    git(runner, root, &["commit", "-m", message])?;
    Ok("Committed".to_string())
}

fn pull(runner: &dyn CommandRunner, root: &str) -> Result<String, String> {
    let conflicts_before = !unmerged_paths(runner, root)?.is_empty();
    if let Err(error) = git(runner, root, &["pull", "--no-edit"]) {
        // Git tells about conflicts on stdout, which is lost when stderr has text.
        let stopped_on_conflicts =
            !conflicts_before && unmerged_paths(runner, root).is_ok_and(|paths| !paths.is_empty());
        if !stopped_on_conflicts {
            return Err(error);
        }
        if ref_exists(runner, root, "REBASE_HEAD") {
            return Err(REBASE_CONFLICTS.to_string());
        }
        return Err(PULL_CONFLICTS.to_string());
    }
    Ok("Pulled".to_string())
}

/// The first of `paths` git has in conflict and that still holds conflict markers, which
/// staging would mark resolved. Other files may hold lines that look like markers.
fn with_conflict_markers<'a>(
    runner: &dyn CommandRunner,
    root: &str,
    paths: &'a [String],
) -> Result<Option<&'a str>, String> {
    let unmerged = unmerged_paths(runner, root)?;
    let unresolved = paths
        .iter()
        .filter(|path| unmerged.contains(*path))
        .find(|path| has_conflict_markers(&Path::new(root).join(path)))
        .map(String::as_str);
    Ok(unresolved)
}

/// Whether the file has a line starting with `<<<<<<<` and one starting with `>>>>>>>`; a file
/// that cannot be read has none.
fn has_conflict_markers(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let has_line_starting_with = |marker: &[u8]| {
        bytes
            .split(|&byte| byte == b'\n')
            .any(|line| line.starts_with(marker))
    };
    has_line_starting_with(b"<<<<<<<") && has_line_starting_with(b">>>>>>>")
}

/// Runs git with `paths` on stdin, each followed by a NUL.
fn git_with_paths(
    runner: &dyn CommandRunner,
    root: &str,
    args: &[&str],
    paths: &[String],
) -> Result<String, String> {
    let stdin: String = paths.iter().map(|path| format!("{path}\0")).collect();
    git_with_stdin(runner, root, args, Some(&stdin))
}

/// The first `fatal:` or `error:` line of git's output, or else its first non-empty line.
fn one_line_error(error: &str) -> String {
    let lines = || error.lines().map(str::trim);
    lines()
        .find(|line| line.starts_with("fatal:") || line.starts_with("error:"))
        .or_else(|| lines().find(|line| !line.is_empty()))
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests;
