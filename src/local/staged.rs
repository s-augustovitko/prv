use std::collections::{HashMap, HashSet};

use super::{DIFF_FLAGS, file, git, nul_separated};
use crate::diff::{FileContent, FileDiff, Hunk, StagedSplit, parse_unified_diff};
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

/// The staged and unstaged hunks of each file of `files` that is partly staged and has text
/// changes, by path.
pub(super) fn split_hunks(
    runner: &dyn CommandRunner,
    root: &str,
    files: &[FileDiff],
    partly_staged: &HashSet<String>,
) -> Result<HashMap<String, StagedSplit>, String> {
    let split_files: Vec<&FileDiff> = files
        .iter()
        .filter(|file| partly_staged.contains(&file.path))
        .filter(|file| matches!(file.content, FileContent::Hunks(_)))
        .collect();
    if split_files.is_empty() {
        return Ok(HashMap::new());
    }
    let paths: Vec<&str> = split_files
        .iter()
        .flat_map(|file| file_paths(file))
        .collect();
    let staged = parse_unified_diff(&diff_of_paths(runner, root, &["--cached"], &paths)?);
    let unstaged = parse_unified_diff(&diff_of_paths(runner, root, &[], &paths)?);
    let splits = split_files
        .into_iter()
        .map(|file| {
            let split = StagedSplit {
                staged: hunks_of(file, &staged),
                unstaged: hunks_of(file, &unstaged),
            };
            (file.path.clone(), split)
        })
        .collect();
    Ok(splits)
}

/// The file's new path, and its old path when it was renamed.
fn file_paths(file: &FileDiff) -> Vec<&str> {
    [Some(file.path.as_str()), file.old_path.as_deref()]
        .into_iter()
        .flatten()
        .collect()
}

/// `git diff` with `options`, limited to the exact `paths`.
fn diff_of_paths(
    runner: &dyn CommandRunner,
    root: &str,
    options: &[&str],
    paths: &[&str],
) -> Result<String, String> {
    let args: Vec<&str> = ["--literal-pathspecs", "diff"]
        .into_iter()
        .chain(options.iter().copied())
        .chain(DIFF_FLAGS)
        .chain(["--"])
        .chain(paths.iter().copied())
        .collect();
    git(runner, root, &args)
}

/// The hunks in `diffs` of the file, found by its new or old path.
fn hunks_of(file: &FileDiff, diffs: &[FileDiff]) -> Vec<Hunk> {
    let names = file_paths(file);
    diffs
        .iter()
        .filter(|diff| file_paths(diff).iter().any(|path| names.contains(path)))
        .flat_map(|diff| match &diff.content {
            FileContent::Hunks(hunks) => hunks.clone(),
            _ => Vec::new(),
        })
        .collect()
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
pub(super) fn unmerged_paths(
    runner: &dyn CommandRunner,
    root: &str,
) -> Result<HashSet<String>, String> {
    let listing = git(
        runner,
        root,
        &["diff", "--name-only", "-z", "--diff-filter=U"],
    )?;
    Ok(nul_separated(&listing).map(str::to_string).collect())
}

#[cfg(test)]
mod tests;
