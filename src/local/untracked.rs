use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use super::{UntrackedLimits, file, git};
use crate::diff::{BLOB_ID_LENGTH, FileContent, FileDiff, Hunk};
use crate::runner::CommandRunner;

/// An untracked file bigger than this is listed but not shown.
pub(super) const MAX_UNTRACKED_FILE_BYTES: u64 = 1024 * 1024;
/// Files bigger than this are not hashed either; their size tells them apart.
pub(super) const MAX_HASHED_BYTES: u64 = 100 * 1024 * 1024;
/// Git calls a file binary when a NUL byte is in its first this many bytes.
pub(super) const BINARY_CHECK_BYTES: usize = 8000;
/// The line git adds under a hunk whose last line has no newline.
pub(super) const NO_NEWLINE: &str = "\\ No newline at end of file";

/// The untracked files shown as added, and how many were only listed because the limits on
/// how much is read were reached.
pub(super) fn untracked_files(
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

/// A regular untracked file, shown the way `git diff` will show it once added so a mark survives
/// `git add`: one added hunk, or binary (git's NUL byte rule) with git's blob id.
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
