use std::collections::HashSet;

use super::{file, git, nul_separated};
use crate::diff::{FileContent, FileDiff};
use crate::runner::CommandRunner;

/// The paths of `files` with nothing unstaged, under their new or old path.
pub(super) fn fully_staged(files: &[FileDiff], unstaged: &HashSet<&str>) -> HashSet<String> {
    files
        .iter()
        .filter(|file| !listed(file, unstaged))
        .map(|file| file.path.clone())
        .collect()
}

/// The paths of `files` with a change both staged and unstaged, under their new or old path.
pub(super) fn partly_staged(
    files: &[FileDiff],
    staged: &HashSet<&str>,
    unstaged: &HashSet<&str>,
) -> HashSet<String> {
    files
        .iter()
        .filter(|file| listed(file, staged) && listed(file, unstaged))
        .map(|file| file.path.clone())
        .collect()
}

/// Whether `paths` holds the file's new or old path.
fn listed(file: &FileDiff, paths: &HashSet<&str>) -> bool {
    let old_path_listed = file
        .old_path
        .as_deref()
        .is_some_and(|old_path| paths.contains(old_path));
    paths.contains(file.path.as_str()) || old_path_listed
}

/// Files whose staged change `git diff HEAD` cannot show, because the working tree undoes it
/// (like a file added and then deleted from disk), so a commit never includes a hidden change.
pub(super) fn index_only_changes(files: &[FileDiff], unstaged: &HashSet<&str>) -> Vec<FileDiff> {
    let shown: HashSet<&str> = files
        .iter()
        .flat_map(|file| [Some(file.path.as_str()), file.old_path.as_deref()])
        .flatten()
        .collect();
    let mut paths: Vec<&str> = unstaged.difference(&shown).copied().collect();
    paths.sort_unstable();
    paths
        .into_iter()
        .map(|path| file(path, FileContent::NoTextChanges, None))
        .collect()
}

/// The paths git has in conflict, in a merge, rebase or pull that stopped on them.
pub(super) fn unmerged_paths(runner: &dyn CommandRunner, root: &str) -> HashSet<String> {
    let listing = git(
        runner,
        root,
        &["diff", "--name-only", "-z", "--diff-filter=U"],
    )
    .unwrap_or_default();
    nul_separated(&listing).map(str::to_string).collect()
}

#[cfg(test)]
mod tests;
