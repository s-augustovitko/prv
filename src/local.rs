use std::collections::HashSet;
use std::path::Path;

use crate::diff::{FileContent, FileDiff, parse_unified_diff};
use crate::github::PullRequest;
use crate::github::source::Source;
use crate::runner::CommandRunner;
use staged::{fully_staged, index_only_changes, partly_staged, split_hunks, unmerged_paths};
use untracked::untracked_files;
use watch::IndexStamp;

pub mod actions;
mod staged;
#[cfg(test)]
mod test_helpers;
mod untracked;
pub mod watch;

const LOCAL_TITLE: &str = "Uncommitted changes";
/// Fixed prefixes, whatever `diff.noprefix` or `diff.mnemonicPrefix` say, and no external diff
/// or textconv program.
const DIFF_FLAGS: [&str; 5] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// How many untracked files are listed, and how many of them (and how many bytes) are read at
/// most: a missing `.gitignore` could otherwise list and send a whole `node_modules` to the check.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct UntrackedLimits {
    pub listed: usize,
    pub read_files: usize,
    pub read_bytes: u64,
}

impl Default for UntrackedLimits {
    fn default() -> UntrackedLimits {
        UntrackedLimits {
            listed: 1000,
            read_files: 300,
            read_bytes: 10 * 1024 * 1024,
        }
    }
}

/// The uncommitted changes of the repository in the current directory: everything since the
/// last commit, staged or not (`git diff HEAD`), plus the untracked files when there are any.
pub fn fetch_local_changes(
    runner: &dyn CommandRunner,
    limits: UntrackedLimits,
) -> Result<PullRequest, String> {
    let (root, index_stamp) = repository(runner)?;
    let diff = diff_since_last_commit(runner, &root)?;
    let listings = Listings::fetch(runner, &root)?;
    let unstaged: HashSet<&str> = nul_separated(&listings.unstaged).collect();
    let staged_paths: HashSet<&str> = nul_separated(&listings.staged).collect();
    let all_untracked = untracked_paths(&listings.untracked);
    let unlisted = all_untracked.len().saturating_sub(limits.listed);
    let untracked = &all_untracked[..all_untracked.len() - unlisted];

    let mut files = tracked_files(&diff, untracked);
    let staged = fully_staged(&files, &unstaged);
    files.extend(index_only_changes(&files, &unstaged));
    let mut partly_staged = partly_staged(&files, &staged_paths, &unstaged);
    // Git lists a conflict as staged and unstaged, but nothing of it is ready yet.
    partly_staged.retain(|path| !listings.conflicted.contains(path));
    let split_hunks = split_hunks(runner, &root, &files, &partly_staged)?;
    // Its staged deletion is hidden, but a commit takes it.
    let removed_from_index = untracked.iter().filter(|path| staged_paths.contains(*path));
    partly_staged.extend(removed_from_index.map(|path| (*path).to_string()));
    let (untracked_files, unread) = untracked_files(runner, &root, untracked, limits);
    files.extend(untracked_files);
    Ok(PullRequest {
        source: Source::Local(root),
        title: LOCAL_TITLE.to_string(),
        files,
        notice: untracked_notice(unread, unlisted),
        staged: Some(staged),
        partly_staged,
        split_hunks,
        index_stamp,
        conflicted: listings.conflicted,
    })
}

/// The top-level folder of the repository in the current directory, and its index as it is now.
fn repository(runner: &dyn CommandRunner) -> Result<(String, Option<IndexStamp>), String> {
    let output = runner.run(
        "git",
        &[
            "rev-parse",
            "--show-toplevel",
            "--path-format=absolute",
            "--git-path",
            "index",
        ],
        None,
    )?;
    let mut lines = output.lines();
    let root = lines.next().unwrap_or_default().trim().to_string();
    let index_stamp = lines
        .next()
        .and_then(|index| watch::index_stamp(Path::new(index.trim())));
    Ok((root, index_stamp))
}

fn diff_since_last_commit(runner: &dyn CommandRunner, root: &str) -> Result<String, String> {
    let base = base_commit(runner, root)?;
    let args: Vec<&str> = ["diff", base.as_str()]
        .into_iter()
        .chain(DIFF_FLAGS)
        .collect();
    git(runner, root, &args)
}

/// Git's `-z` listings of the changed paths, and the paths in conflict.
struct Listings {
    untracked: String,
    unstaged: String,
    staged: String,
    conflicted: HashSet<String>,
}

impl Listings {
    fn fetch(runner: &dyn CommandRunner, root: &str) -> Result<Listings, String> {
        Ok(Listings {
            untracked: git(
                runner,
                root,
                &["ls-files", "--others", "--exclude-standard", "-z"],
            )?,
            unstaged: git(runner, root, &["diff", "--name-only", "-z", "--no-renames"])?,
            staged: git(
                runner,
                root,
                &["diff", "--cached", "--name-only", "-z", "--no-renames"],
            )?,
            conflicted: unmerged_paths(runner, root)?,
        })
    }
}

/// The paths of an untracked listing. Git lists a nested repository as a folder, with a
/// trailing `/`.
fn untracked_paths(listing: &str) -> Vec<&str> {
    nul_separated(listing)
        .map(|path| path.trim_end_matches('/'))
        .filter(|path| !path.is_empty())
        .collect()
}

/// The files of `diff` that are not in `untracked`: a file removed from the index but still on
/// disk is in both, and is shown once, as the untracked file it is now.
fn tracked_files(diff: &str, untracked: &[&str]) -> Vec<FileDiff> {
    let untracked: HashSet<&str> = untracked.iter().copied().collect();
    parse_unified_diff(diff)
        .into_iter()
        .filter(|file| !untracked.contains(file.path.as_str()))
        .collect()
}

/// Says how many untracked files were left unread or unlisted, if any.
fn untracked_notice(unread: usize, unlisted: usize) -> Option<String> {
    let mut parts = Vec::new();
    if unread > 0 {
        parts.push(format!("{} not read", untracked_count(unread)));
    }
    if unlisted > 0 {
        parts.push(format!("{} not listed", untracked_count(unlisted)));
    }
    (!parts.is_empty()).then(|| format!("{}: add generated files to .gitignore", parts.join(", ")))
}

fn untracked_count(count: usize) -> String {
    match count {
        1 => "1 untracked file".to_string(),
        count => format!("{count} untracked files"),
    }
}

/// Runs git inside `root`, so paths are relative to the repository's top-level folder.
fn git(runner: &dyn CommandRunner, root: &str, args: &[&str]) -> Result<String, String> {
    git_with_stdin(runner, root, args, None)
}

fn git_with_stdin(
    runner: &dyn CommandRunner,
    root: &str,
    args: &[&str],
    stdin: Option<&str>,
) -> Result<String, String> {
    let args: Vec<&str> = ["-C", root]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    runner.run("git", &args, stdin)
}

/// Whether git knows the ref `name`, like `HEAD` or `MERGE_HEAD`.
fn ref_exists(runner: &dyn CommandRunner, root: &str, name: &str) -> bool {
    git(runner, root, &["rev-parse", "--verify", "--quiet", name]).is_ok()
}

/// The entries of a `-z` listing, without empty ones.
fn nul_separated(listing: &str) -> impl Iterator<Item = &str> {
    listing.split('\0').filter(|entry| !entry.is_empty())
}

/// `HEAD`, or git's empty tree in a repository without commits, so every file shows as added.
fn base_commit(runner: &dyn CommandRunner, root: &str) -> Result<String, String> {
    if ref_exists(runner, root, "HEAD") {
        return Ok("HEAD".to_string());
    }
    let empty_tree = git(runner, root, &["hash-object", "-t", "tree", "/dev/null"])?;
    Ok(empty_tree.trim().to_string())
}

fn file(path: &str, content: FileContent, content_id: Option<String>) -> FileDiff {
    FileDiff {
        path: path.to_string(),
        old_path: None,
        content,
        content_id,
    }
}

#[cfg(test)]
mod tests;
