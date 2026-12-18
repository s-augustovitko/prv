use std::fs::{self, File};
use std::os::unix::fs::symlink;

use super::*;
use crate::local::test_helpers::root_of;
use crate::local::watch::index_stamp;
use crate::test_support::{FakeRunner, TempDir, hunk, string_set};
use untracked::{BINARY_CHECK_BYTES, MAX_HASHED_BYTES, MAX_UNTRACKED_FILE_BYTES, NO_NEWLINE};

const DIFF: &str =
    "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new";

/// A runner answering like git in a repository at `root` with `untracked` files and `unstaged`
/// paths, then giving `blob_ids` to `git hash-object` in order.
fn git_in(root: &str, untracked: &str, unstaged: &str, blob_ids: &[&str]) -> FakeRunner {
    let root_line = format!("{root}\n");
    let replies = [
        root_line.as_str(),
        "abc123\n",
        DIFF,
        untracked,
        unstaged,
        "",
        "",
    ]
    .into_iter()
    .chain(blob_ids.iter().copied())
    .map(Ok)
    .collect();
    FakeRunner::new(replies)
}

/// A runner answering like git in `/repo` with the rename diff and the given unstaged path.
fn renamed_diff_in(unstaged: &str) -> FakeRunner {
    let replies = ["/repo\n", "abc123\n", RENAME_DIFF, "", unstaged, "", ""];
    FakeRunner::new(replies.into_iter().map(Ok).collect())
}

/// A runner answering like git in `/repo` with `diff` and no untracked files, where the
/// `unstaged`, `staged` and `unmerged` listings are as given.
fn git_with_index(diff: &str, unstaged: &str, staged: &str, unmerged: &str) -> FakeRunner {
    let replies = ["/repo\n", "abc123\n", diff, "", unstaged, staged, unmerged];
    FakeRunner::new(replies.into_iter().map(Ok).collect())
}

#[derive(Default)]
struct SplitDiffs<'a> {
    staged: &'a str,
    unstaged: &'a str,
}

/// Like `git_with_index`, then answering `git diff --cached` and `git diff` of the partly staged
/// files with `split`.
fn git_with_split(diff: &str, unstaged: &str, staged: &str, split: &SplitDiffs<'_>) -> FakeRunner {
    let replies = [
        "/repo\n",
        "abc123\n",
        diff,
        "",
        unstaged,
        staged,
        "",
        split.staged,
        split.unstaged,
    ];
    FakeRunner::new(replies.into_iter().map(Ok).collect())
}

/// Limits small enough to reach in a test.
fn small_limits() -> UntrackedLimits {
    UntrackedLimits {
        listed: 3,
        read_files: 2,
        read_bytes: 2 * MAX_UNTRACKED_FILE_BYTES,
    }
}

fn file_named<'a>(changes: &'a PullRequest, path: &str) -> &'a FileDiff {
    changes.files.iter().find(|file| file.path == path).unwrap()
}

#[test]
fn local_changes_are_the_diff_since_head_plus_untracked_files() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    fs::write(dir.path().join("notes.txt"), "first\nsecond\n").unwrap();
    let runner = git_in(&root, "notes.txt\0", "", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.source, Source::Local(root.clone()));
    assert_eq!(changes.title, LOCAL_TITLE);
    assert_eq!(changes.notice, None);
    let paths: Vec<&str> = changes
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["src/a.rs", "notes.txt"]);
    assert_eq!(
        file_named(&changes, "notes.txt").content,
        FileContent::Hunks(vec![hunk("@@ -0,0 +1,2 @@", &["+first", "+second"])])
    );
    let args = runner.args();
    assert_eq!(
        args[0],
        [
            "rev-parse",
            "--show-toplevel",
            "--path-format=absolute",
            "--git-path",
            "index"
        ]
    );
    assert_eq!(
        args[1],
        ["-C", &root, "rev-parse", "--verify", "--quiet", "HEAD"]
    );
    assert_eq!(
        args[3],
        [
            "-C",
            &root,
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z"
        ]
    );
}

#[test]
fn the_diff_has_fixed_prefixes_and_runs_no_external_program() {
    let dir = TempDir::new();
    let runner = git_in(&root_of(&dir), "", "", &[]);
    fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    let diff_args = &runner.args()[2];
    for flag in [
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--no-ext-diff",
        "--no-textconv",
    ] {
        assert!(
            diff_args.contains(&flag.to_string()),
            "{flag} in {diff_args:?}"
        );
    }
}

const RENAME_DIFF: &str = "diff --git a/old.rs b/new.rs\nsimilarity index 90%\nrename from old.rs\nrename to new.rs\n--- a/old.rs\n+++ b/new.rs\n@@ -1 +1 @@\n-a\n+b";

fn staged_in(runner: &FakeRunner) -> Option<HashSet<String>> {
    fetch_local_changes(runner, UntrackedLimits::default())
        .unwrap()
        .staged
}

#[test]
fn a_file_with_nothing_unstaged_is_staged() {
    let runner = git_in("/repo", "", "", &[]);
    assert_eq!(staged_in(&runner), Some(string_set(&["src/a.rs"])));
    assert_eq!(
        runner.args()[4],
        ["-C", "/repo", "diff", "--name-only", "-z", "--no-renames"]
    );
}

#[test]
fn a_file_with_unstaged_changes_is_not_staged() {
    let runner = git_in("/repo", "", "src/a.rs\0", &[]);
    assert_eq!(staged_in(&runner), Some(string_set(&[])));
}

#[test]
fn a_rename_with_its_old_path_unstaged_is_not_staged() {
    let runner = renamed_diff_in("old.rs\0");
    assert_eq!(staged_in(&runner), Some(string_set(&[])));
}

#[test]
fn a_rename_with_nothing_unstaged_is_staged() {
    let runner = renamed_diff_in("");
    assert_eq!(staged_in(&runner), Some(string_set(&["new.rs"])));
}

#[test]
fn a_staged_file_gone_from_disk_is_shown_unstaged() {
    // Added to the index, then deleted: `git diff HEAD` shows nothing, `git diff` the deletion.
    let runner = git_in("/repo", "", "secret.txt\0", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(
        file_named(&changes, "secret.txt").content,
        FileContent::NoTextChanges
    );
    assert_eq!(changes.staged, Some(string_set(&["src/a.rs"])));
}

#[test]
fn a_renamed_files_old_path_is_not_shown_again() {
    let runner = renamed_diff_in("old.rs\0");
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    let paths: Vec<&str> = changes
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["new.rs"]);
}

#[test]
fn a_file_with_staged_and_unstaged_changes_is_partly_staged() {
    let runner = git_with_split(
        DIFF,
        "src/a.rs\0",
        "src/a.rs\0",
        &SplitDiffs {
            staged: DIFF,
            unstaged: "",
        },
    );
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.partly_staged, string_set(&["src/a.rs"]));
    let split = &changes.split_hunks["src/a.rs"];
    assert_eq!(split.staged, [hunk("@@ -1 +1 @@", &["-old", "+new"])]);
    assert_eq!(split.unstaged, []);
    assert_eq!(changes.staged, Some(string_set(&[])));
    let args = runner.args();
    assert_eq!(
        args[5],
        [
            "-C",
            "/repo",
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames"
        ]
    );
    assert_eq!(
        args[6],
        [
            "-C",
            "/repo",
            "diff",
            "--name-only",
            "-z",
            "--diff-filter=U"
        ]
    );
}

#[test]
fn a_file_changed_only_on_one_side_is_not_partly_staged() {
    for (unstaged, staged) in [("", "src/a.rs\0"), ("src/a.rs\0", "")] {
        let runner = git_with_index(DIFF, unstaged, staged, "");
        let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
        assert_eq!(
            changes.partly_staged,
            string_set(&[]),
            "{unstaged:?} {staged:?}"
        );
    }
}

#[test]
fn a_rename_is_partly_staged_under_its_old_or_new_path() {
    let runner = git_with_split(
        RENAME_DIFF,
        "new.rs\0",
        "old.rs\0new.rs\0",
        &SplitDiffs::default(),
    );
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.partly_staged, string_set(&["new.rs"]));
    let runner = git_with_split(RENAME_DIFF, "old.rs\0", "new.rs\0", &SplitDiffs::default());
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.partly_staged, string_set(&["new.rs"]));
}

#[test]
fn a_file_removed_from_the_index_but_on_disk_is_partly_staged() {
    // Staged as deleted, and untracked.
    let dir = TempDir::new();
    fs::write(dir.path().join("keep.txt"), "still here\n").unwrap();
    let deleted = "diff --git a/keep.txt b/keep.txt\ndeleted file mode 100644\n--- a/keep.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-still here";
    let root = root_of(&dir);
    let replies = [&root, "abc", deleted, "keep.txt\0", "", "keep.txt\0", ""];
    let runner = FakeRunner::new(replies.into_iter().map(Ok).collect());
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.files.len(), 1);
    assert_eq!(changes.partly_staged, string_set(&["keep.txt"]));
    assert_eq!(changes.staged, Some(string_set(&[])));
}

#[test]
fn an_untracked_file_not_in_the_staged_listing_is_not_partly_staged() {
    let dir = TempDir::new();
    fs::write(dir.path().join("notes.txt"), "text\n").unwrap();
    let root = root_of(&dir);
    let replies = [&root, "abc", DIFF, "notes.txt\0", "", "src/a.rs\0", ""];
    let runner = FakeRunner::new(replies.into_iter().map(Ok).collect());
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.partly_staged, string_set(&[]));
}

#[test]
fn files_in_conflict_are_read_from_the_unmerged_listing() {
    let runner = git_with_index(DIFF, "src/a.rs\0", "src/a.rs\0", "src/a.rs\0");
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.conflicted, string_set(&["src/a.rs"]));
    let runner = git_with_index(DIFF, "", "src/a.rs\0", "");
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(
        changes.conflicted,
        string_set(&[]),
        "once staged it is resolved"
    );
}

#[test]
fn a_file_in_conflict_is_not_partly_staged() {
    let runner = git_with_index(DIFF, "src/a.rs\0", "src/a.rs\0", "src/a.rs\0");
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.partly_staged, string_set(&[]));
    assert_eq!(changes.staged, Some(string_set(&[])));
}

#[test]
fn a_failing_unmerged_listing_means_no_conflicts() {
    let runner = FakeRunner::new(vec![
        Ok("/repo\n"),
        Ok("abc"),
        Ok(DIFF),
        Ok(""),
        Ok(""),
        Ok(""),
        Err("listing failed"),
    ]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.conflicted, string_set(&[]));
}

#[test]
fn a_failing_staged_listing_is_an_error() {
    let runner = FakeRunner::new(vec![
        Ok("/repo\n"),
        Ok("abc"),
        Ok(DIFF),
        Ok(""),
        Ok(""),
        Err("cached failed"),
    ]);
    assert_eq!(
        fetch_local_changes(&runner, UntrackedLimits::default()).unwrap_err(),
        "cached failed"
    );
}

#[test]
fn an_untracked_file_is_never_staged() {
    let dir = TempDir::new();
    fs::write(dir.path().join("notes.txt"), "text\n").unwrap();
    let runner = git_in(&root_of(&dir), "notes.txt\0", "", &[]);
    assert_eq!(staged_in(&runner), Some(string_set(&["src/a.rs"])));
}

#[test]
fn without_untracked_files_only_the_diff_is_shown() {
    let dir = TempDir::new();
    let changes = fetch_local_changes(
        &git_in(&root_of(&dir), "", "", &[]),
        UntrackedLimits::default(),
    )
    .unwrap();
    assert_eq!(changes.files.len(), 1);
}

#[test]
fn binary_and_big_untracked_files_get_gits_blob_id() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    fs::write(dir.path().join("logo.bin"), b"PNG\0data").unwrap();
    let big = vec![b'x'; usize::try_from(MAX_UNTRACKED_FILE_BYTES).unwrap() + 1];
    fs::write(dir.path().join("big.log"), big).unwrap();
    let runner = git_in(
        &root,
        "logo.bin\0big.log\0",
        "",
        &["1111111aaaa\n", "2222222bbbb\n"],
    );
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    let logo = file_named(&changes, "logo.bin");
    assert_eq!(
        (&logo.content, logo.content_id.as_deref()),
        (&FileContent::Binary, Some("1111111"))
    );
    let big = file_named(&changes, "big.log");
    assert_eq!(
        (&big.content, big.content_id.as_deref()),
        (&FileContent::TooLarge, Some("2222222"))
    );
    assert_eq!(
        runner.args()[7],
        ["-C", &root, "hash-object", "--", "logo.bin"]
    );
}

#[test]
fn a_big_file_counts_as_1_mib_towards_the_byte_limit() {
    let dir = TempDir::new();
    let limits = UntrackedLimits {
        read_files: 10,
        ..small_limits()
    };
    let files = limits.read_bytes / MAX_UNTRACKED_FILE_BYTES;
    let mut listing = String::new();
    for index in 0..files {
        let name = format!("{index:02}.log");
        let big = File::create(dir.path().join(&name)).unwrap();
        big.set_len(MAX_UNTRACKED_FILE_BYTES * 2).unwrap();
        listing.push_str(&name);
        listing.push('\0');
    }
    let blob_ids = vec!["1111111aaaa\n"; usize::try_from(files).unwrap()];
    let changes =
        fetch_local_changes(&git_in(&root_of(&dir), &listing, "", &blob_ids), limits).unwrap();
    assert_eq!(changes.notice, None, "{files} MiB counted");
    let last = file_named(&changes, &format!("{:02}.log", files - 1));
    assert_eq!(last.content, FileContent::TooLarge);
}

#[test]
fn binary_follows_gits_rule_of_a_nul_in_the_first_8000_bytes() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let mut late_nul = vec![b'x'; BINARY_CHECK_BYTES];
    late_nul.push(0);
    fs::write(dir.path().join("late.txt"), late_nul).unwrap();
    let mut early_nul = vec![b'x'; BINARY_CHECK_BYTES - 1];
    early_nul.push(0);
    fs::write(dir.path().join("early.bin"), early_nul).unwrap();
    fs::write(dir.path().join("latin1.txt"), [0xE9, b'a', b'\n']).unwrap();
    let runner = git_in(
        &root,
        "late.txt\0early.bin\0latin1.txt\0",
        "",
        &["3333333\n"],
    );
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert!(matches!(
        file_named(&changes, "late.txt").content,
        FileContent::Hunks(_)
    ));
    assert_eq!(
        file_named(&changes, "early.bin").content,
        FileContent::Binary
    );
    assert_eq!(
        file_named(&changes, "latin1.txt").content,
        FileContent::Hunks(vec![hunk("@@ -0,0 +1 @@", &["+\u{FFFD}a"])]),
        "decoded the way prv reads git's own diff"
    );
}

#[test]
fn files_too_big_to_hash_are_told_apart_by_their_size() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let huge = File::create(dir.path().join("huge.iso")).unwrap();
    huge.set_len(MAX_HASHED_BYTES + 1).unwrap();
    let runner = git_in(&root, "huge.iso\0", "", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    let huge = file_named(&changes, "huge.iso");
    assert_eq!(huge.content, FileContent::TooLarge);
    assert_eq!(
        huge.content_id,
        Some(format!("{} bytes", MAX_HASHED_BYTES + 1))
    );
    assert_eq!(runner.args().len(), 7, "git hash-object was not run");
}

#[test]
fn a_failing_hash_object_leaves_no_id() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    fs::write(dir.path().join("logo.bin"), b"\0").unwrap();
    let runner = FakeRunner::new(vec![
        Ok(&root),
        Ok("abc"),
        Ok(""),
        Ok("logo.bin\0"),
        Ok(""),
        Ok(""),
        Ok(""),
        Err("hash failed"),
    ]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(file_named(&changes, "logo.bin").content_id, None);
}

#[test]
fn symlinks_show_where_they_point_and_are_never_followed() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    fs::write(dir.path().join("secret.env"), "PASSWORD=hunter2\n").unwrap();
    symlink(dir.path().join("secret.env"), dir.path().join("link")).unwrap();
    symlink("/dev/zero", dir.path().join("zero")).unwrap();
    let runner = git_in(&root, "link\0zero\0", "", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    let target = dir.path().join("secret.env").to_str().unwrap().to_string();
    assert_eq!(
        file_named(&changes, "link").content,
        FileContent::Hunks(vec![hunk(
            "@@ -0,0 +1 @@",
            &[&format!("+{target}"), NO_NEWLINE]
        )])
    );
    assert_eq!(
        file_named(&changes, "zero").content,
        FileContent::Hunks(vec![hunk("@@ -0,0 +1 @@", &["+/dev/zero", NO_NEWLINE])])
    );
}

#[test]
fn a_nested_repository_is_named_without_its_trailing_slash() {
    let dir = TempDir::new();
    fs::create_dir(dir.path().join("nested")).unwrap();
    let changes = fetch_local_changes(
        &git_in(&root_of(&dir), "nested/\0", "", &[]),
        UntrackedLimits::default(),
    )
    .unwrap();
    let paths: Vec<&str> = changes
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["src/a.rs", "nested"]);
}

#[test]
fn folders_and_vanished_files_have_no_content() {
    let dir = TempDir::new();
    fs::create_dir(dir.path().join("nested")).unwrap();
    let changes = fetch_local_changes(
        &git_in(&root_of(&dir), "nested/\0gone.txt\0", "", &[]),
        UntrackedLimits::default(),
    )
    .unwrap();
    assert_eq!(
        file_named(&changes, "nested").content,
        FileContent::NoTextChanges
    );
    assert_eq!(
        file_named(&changes, "gone.txt").content,
        FileContent::NoTextChanges
    );
}

#[test]
fn only_the_first_untracked_files_are_read() {
    let dir = TempDir::new();
    let mut listing = String::new();
    for index in 0..3 {
        let name = format!("f{index}.txt");
        fs::write(dir.path().join(&name), "x\n").unwrap();
        listing.push_str(&name);
        listing.push('\0');
    }
    let changes =
        fetch_local_changes(&git_in(&root_of(&dir), &listing, "", &[]), small_limits()).unwrap();
    let last = file_named(&changes, "f2.txt");
    assert_eq!(
        (&last.content, &last.content_id),
        (&FileContent::NotRead, &None)
    );
    assert!(matches!(
        file_named(&changes, "f1.txt").content,
        FileContent::Hunks(_)
    ));
    assert_eq!(
        changes.notice.as_deref(),
        Some("1 untracked file not read: add generated files to .gitignore")
    );
}

#[test]
fn only_so_many_bytes_of_untracked_files_are_read() {
    let dir = TempDir::new();
    let one_mib = vec![b'x'; usize::try_from(MAX_UNTRACKED_FILE_BYTES).unwrap()];
    let limits = UntrackedLimits {
        read_files: 10,
        ..small_limits()
    };
    let files = limits.read_bytes / MAX_UNTRACKED_FILE_BYTES + 1;
    let mut listing = String::new();
    for index in 0..files {
        let name = format!("{index:02}.txt");
        fs::write(dir.path().join(&name), &one_mib).unwrap();
        listing.push_str(&name);
        listing.push('\0');
    }
    let changes = fetch_local_changes(&git_in(&root_of(&dir), &listing, "", &[]), limits).unwrap();
    assert_eq!(
        file_named(&changes, &format!("{:02}.txt", files - 1)).content,
        FileContent::NotRead
    );
    assert!(changes.notice.is_some());
}

#[test]
fn a_file_both_deleted_and_untracked_shows_once_as_untracked() {
    let dir = TempDir::new();
    fs::write(dir.path().join("keep.txt"), "still here\n").unwrap();
    let deleted = "diff --git a/keep.txt b/keep.txt\ndeleted file mode 100644\n--- a/keep.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-still here";
    let runner = FakeRunner::new(vec![
        Ok(&root_of(&dir)),
        Ok("abc"),
        Ok(deleted),
        Ok("keep.txt\0"),
        Ok(""),
        Ok(""),
        Ok(""),
    ]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.files.len(), 1);
    assert_eq!(
        changes.files[0].content,
        FileContent::Hunks(vec![hunk("@@ -0,0 +1 @@", &["+still here"])])
    );
}

#[test]
fn a_repository_without_commits_compares_with_the_empty_tree() {
    let runner = FakeRunner::new(vec![
        Ok("/repo\n"),
        Err(""),
        Ok("4b825dc642cb6eb9a060e54bf8d69288fbee4904\n"),
        Ok(DIFF),
        Ok(""),
        Ok(""),
        Ok(""),
        Ok(""),
    ]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.files.len(), 1);
    let args = runner.args();
    assert_eq!(
        args[2],
        ["-C", "/repo", "hash-object", "-t", "tree", "/dev/null"]
    );
    assert_eq!(args[3][3], "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
}

#[test]
fn outside_a_repository_gits_error_is_shown() {
    let runner = FakeRunner::new(vec![Err("fatal: not a git repository")]);
    assert_eq!(
        fetch_local_changes(&runner, UntrackedLimits::default()).unwrap_err(),
        "fatal: not a git repository"
    );
}

#[test]
fn a_failing_git_diff_is_an_error() {
    let runner = FakeRunner::new(vec![Ok("/repo"), Ok("abc"), Err("diff failed")]);
    assert_eq!(
        fetch_local_changes(&runner, UntrackedLimits::default()).unwrap_err(),
        "diff failed"
    );
}

#[test]
fn only_the_first_untracked_files_are_listed() {
    let dir = TempDir::new();
    let limits = small_limits();
    let listing: String = (0..=limits.listed)
        .map(|index| format!("gone{index}\0"))
        .collect();
    let changes = fetch_local_changes(&git_in(&root_of(&dir), &listing, "", &[]), limits).unwrap();
    assert_eq!(changes.files.len(), 1 + limits.listed);
    assert_eq!(
        changes.notice.as_deref(),
        Some("1 untracked file not listed: add generated files to .gitignore")
    );
}

#[test]
fn by_default_300_of_1000_listed_untracked_files_and_10_mib_are_read() {
    assert_eq!(
        UntrackedLimits::default(),
        UntrackedLimits {
            listed: 1000,
            read_files: 300,
            read_bytes: 10 * 1024 * 1024,
        }
    );
}

#[test]
fn the_notice_names_what_was_left_out() {
    assert_eq!(untracked_notice(0, 0), None);
    assert_eq!(
        untracked_notice(3, 5).as_deref(),
        Some(
            "3 untracked files not read, 5 untracked files not listed: add generated files to .gitignore"
        )
    );
}

#[test]
fn the_index_stamp_is_read_from_the_index_git_names() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let index = dir.path().join("index");
    fs::write(&index, "index").unwrap();
    let top_level = format!("{root}\n{}\n", index.display());
    let runner = git_in(&top_level, "", "", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.source, Source::Local(root));
    assert!(changes.index_stamp.is_some());
    assert_eq!(changes.index_stamp, index_stamp(&index));
}

#[test]
fn a_missing_index_path_gives_no_index_stamp() {
    let dir = TempDir::new();
    let root = root_of(&dir);
    let runner = git_in(&root, "", "", &[]);
    let changes = fetch_local_changes(&runner, UntrackedLimits::default()).unwrap();
    assert_eq!(changes.index_stamp, None);
}
