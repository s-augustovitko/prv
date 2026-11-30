use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::diff::{BLOB_ID_LENGTH, FileContent, FileDiff, Hunk, parse_unified_diff};
use crate::github::{PullRequest, Source};
use crate::runner::CommandRunner;

const LOCAL_TITLE: &str = "Uncommitted changes";
/// An untracked file bigger than this is listed but not shown.
const MAX_UNTRACKED_FILE_BYTES: u64 = 1024 * 1024;
/// Files bigger than this are not hashed either; their size tells them apart.
const MAX_HASHED_BYTES: u64 = 100 * 1024 * 1024;
/// Git calls a file binary when a NUL byte is in its first this many bytes.
const BINARY_CHECK_BYTES: usize = 8000;
/// The line git adds under a hunk whose last line has no newline.
const NO_NEWLINE: &str = "\\ No newline at end of file";

/// How many untracked files are listed, and how many of them (and how many bytes) are read at
/// most: a missing `.gitignore` could otherwise list and send a whole `node_modules` to Clef.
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
    let root = runner
        .run("git", &["rev-parse", "--show-toplevel"], None)?
        .trim()
        .to_string();
    let base = base_commit(runner, &root)?;
    // Fixed prefixes, whatever `diff.noprefix` or `diff.mnemonicPrefix` say, and no external
    // diff or textconv program.
    let diff = git(
        runner,
        &root,
        &[
            "diff",
            &base,
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ],
    )?;
    let listing = git(
        runner,
        &root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?;
    let all_untracked: Vec<&str> = listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .collect();
    let unlisted = all_untracked.len().saturating_sub(limits.listed);
    let untracked = &all_untracked[..all_untracked.len() - unlisted];
    // A file removed from the index but still on disk is both deleted and untracked: it is
    // shown once, as the untracked file it is now.
    let untracked_paths: HashSet<&str> = untracked.iter().copied().collect();
    let mut files: Vec<FileDiff> = parse_unified_diff(&diff)
        .into_iter()
        .filter(|file| !untracked_paths.contains(file.path.as_str()))
        .collect();
    let (untracked_files, unread) = untracked_files(runner, &root, untracked, limits);
    files.extend(untracked_files);
    let notice = untracked_notice(unread, unlisted);
    Ok(PullRequest {
        source: Source::Local(root),
        title: LOCAL_TITLE.to_string(),
        files,
        notice,
    })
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
    let args: Vec<&str> = ["-C", root]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    runner.run("git", &args, None)
}

/// `HEAD`, or git's empty tree in a repository without commits, so every file shows as added.
fn base_commit(runner: &dyn CommandRunner, root: &str) -> Result<String, String> {
    if git(runner, root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        return Ok("HEAD".to_string());
    }
    let empty_tree = git(runner, root, &["hash-object", "-t", "tree", "/dev/null"])?;
    Ok(empty_tree.trim().to_string())
}

/// The untracked files shown as added, and how many were only listed because the limits on
/// how much is read were reached.
fn untracked_files(
    runner: &dyn CommandRunner,
    root: &str,
    paths: &[&str],
    limits: UntrackedLimits,
) -> (Vec<FileDiff>, usize) {
    let (mut read_files, mut read_bytes, mut unread) = (0, 0, 0);
    let files = paths
        .iter()
        .map(|&path| {
            let full_path = Path::new(root).join(path);
            // Links are never followed: git shows a link as the path it points to.
            match fs::symlink_metadata(&full_path) {
                Ok(metadata) if metadata.is_symlink() => {
                    let target = fs::read_link(&full_path).unwrap_or_default();
                    file(path, added_lines(&target.to_string_lossy()), None)
                }
                Ok(metadata) if metadata.is_file() => {
                    let size = metadata.len();
                    let counted = size.min(MAX_UNTRACKED_FILE_BYTES);
                    if read_files >= limits.read_files || read_bytes + counted > limits.read_bytes {
                        unread += 1;
                        return file(path, FileContent::NotRead, None);
                    }
                    read_files += 1;
                    read_bytes += counted;
                    regular_file(runner, root, path, &full_path, size)
                }
                // A folder (like a nested repository) or a file gone since the listing.
                _ => file(path, FileContent::NoTextChanges, None),
            }
        })
        .collect();
    (files, unread)
}

/// A regular untracked file, shown the way `git diff` will show it once added, so a mark
/// survives `git add`: its lines as one added hunk, or binary (by git's NUL byte rule) with the
/// id git gives it. Text files too large to show and files `.gitattributes` treats differently
/// are the exceptions; an unreadable file is not read.
fn regular_file(
    runner: &dyn CommandRunner,
    root: &str,
    path: &str,
    full_path: &Path,
    size: u64,
) -> FileDiff {
    if size > MAX_HASHED_BYTES {
        return file(path, FileContent::TooLarge, Some(format!("{size} bytes")));
    }
    if size > MAX_UNTRACKED_FILE_BYTES {
        return file(path, FileContent::TooLarge, blob_id(runner, root, path));
    }
    let Ok(bytes) = read_at_most(full_path, MAX_UNTRACKED_FILE_BYTES + 1) else {
        return file(path, FileContent::NotRead, None);
    };
    // The file grew since its size was read.
    if bytes.len() as u64 > MAX_UNTRACKED_FILE_BYTES {
        return file(path, FileContent::TooLarge, blob_id(runner, root, path));
    }
    if bytes.iter().take(BINARY_CHECK_BYTES).any(|&byte| byte == 0) {
        return file(path, FileContent::Binary, blob_id(runner, root, path));
    }
    // Decoded like prv reads git's own output, so both show the same text.
    file(path, added_lines(&String::from_utf8_lossy(&bytes)), None)
}

fn read_at_most(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The blob id git gives the file, cut to `BLOB_ID_LENGTH` like the id in `git diff`.
fn blob_id(runner: &dyn CommandRunner, root: &str, path: &str) -> Option<String> {
    let id = git(runner, root, &["hash-object", "--", path]).ok()?;
    Some(id.trim().chars().take(BLOB_ID_LENGTH).collect())
}

fn file(path: &str, content: FileContent, content_id: Option<String>) -> FileDiff {
    FileDiff {
        path: path.to_string(),
        old_path: None,
        content,
        content_id,
    }
}

/// Every line of a new file as one added hunk, the way `git diff` shows it once the file is
/// added; an empty file has no text changes.
fn added_lines(text: &str) -> FileContent {
    let mut lines: Vec<String> = text.lines().map(|line| format!("+{line}")).collect();
    if lines.is_empty() {
        return FileContent::NoTextChanges;
    }
    // Git leaves out a count of one.
    let header = match lines.len() {
        1 => "@@ -0,0 +1 @@".to_string(),
        count => format!("@@ -0,0 +1,{count} @@"),
    };
    if !text.ends_with('\n') {
        // `lines` keeps a lone `\r` at the very end, but git's `\r\n` there drops it.
        if let Some(last) = lines.last_mut()
            && last.ends_with('\r')
        {
            last.pop();
        }
        lines.push(NO_NEWLINE.to_string());
    }
    FileContent::Hunks(vec![Hunk { header, lines }])
}

#[cfg(test)]
mod tests;
