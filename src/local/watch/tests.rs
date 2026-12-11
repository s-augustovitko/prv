use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;

use notify::EventKind;
use notify::event::{CreateKind, Flag, ModifyKind, RemoveKind, RenameMode};

use super::*;
use crate::test_support::{FakeRunner, TempDir, string_set};

const INDEX: &str = "/repo/.git/index";

fn event(paths: &[&str]) -> Event {
    paths.iter().fold(
        Event::new(EventKind::Modify(ModifyKind::Any)),
        |event, path| event.add_path(PathBuf::from(path)),
    )
}

fn changes_of(event: notify::Result<Event>) -> Changes {
    let mut changes = Changes::default();
    changes.add("/repo", Path::new(INDEX), event);
    changes
}

fn paths(changes: &[&str]) -> Changes {
    Changes {
        paths: string_set(changes),
        ..Changes::default()
    }
}

#[test]
fn changed_paths_are_relative_to_the_repository() {
    let changes = changes_of(Ok(event(&["/repo/src/a.rs", "/repo/notes.txt"])));
    assert_eq!(changes, paths(&["src/a.rs", "notes.txt"]));
}

#[test]
fn changes_inside_git_folders_are_skipped_but_the_index() {
    let changes = changes_of(Ok(event(&[
        "/repo/.git/HEAD",
        "/repo/.git/index.lock",
        "/repo/vendor/lib/.git/HEAD",
        "/repo/a.rs",
    ])));
    assert_eq!(changes, paths(&["a.rs"]));
    let changes = changes_of(Ok(event(&[INDEX])));
    assert_eq!(
        changes,
        Changes {
            index: true,
            ..Changes::default()
        }
    );
}

#[test]
fn the_repository_itself_and_paths_outside_it_are_skipped() {
    let changes = changes_of(Ok(event(&["/repo", "/other/a.rs", "/repository/b.rs"])));
    assert!(changes.is_empty());
}

#[test]
fn unicode_paths_are_kept() {
    let created = Event::new(EventKind::Create(CreateKind::File))
        .add_path(PathBuf::from("/repo/docs/año ñ.md"));
    assert_eq!(changes_of(Ok(created)), paths(&["docs/año ñ.md"]));
}

#[test]
fn watch_errors_change_nothing() {
    let error = notify::Error::generic("inotify queue overflow");
    assert!(changes_of(Err(error)).is_empty());
}

#[test]
fn a_burst_of_events_is_gathered_into_one_change() {
    let (tx, rx) = channel();
    tx.send(Ok(event(&["/repo/a.rs"]))).unwrap();
    tx.send(Ok(event(&["/repo/a.rs", "/repo/b.rs", INDEX])))
        .unwrap();
    let expected = Changes {
        paths: string_set(&["a.rs", "b.rs"]),
        index: true,
        ..Changes::default()
    };
    assert_eq!(next_changes(&rx, "/repo", Path::new(INDEX)), Some(expected));
}

#[test]
fn events_with_only_skipped_paths_wait_for_a_real_change() {
    let (tx, rx) = channel();
    tx.send(Ok(event(&["/repo/.git/HEAD"]))).unwrap();
    let sender = thread::spawn(move || {
        thread::sleep(GATHER_TIME * 2);
        tx.send(Ok(event(&["/repo/a.rs"]))).unwrap();
    });
    let changes = next_changes(&rx, "/repo", Path::new(INDEX));
    assert_eq!(changes, Some(paths(&["a.rs"])));
    sender.join().unwrap();
}

#[test]
fn changes_gathered_before_the_watcher_goes_are_still_returned() {
    let (tx, rx) = channel();
    tx.send(Ok(event(&["/repo/a.rs"]))).unwrap();
    drop(tx);
    let index = Path::new(INDEX);
    assert_eq!(next_changes(&rx, "/repo", index), Some(paths(&["a.rs"])));
    assert_eq!(next_changes(&rx, "/repo", index), None);
}

#[test]
fn a_gone_watcher_has_no_next_changes() {
    let (tx, rx) = channel::<notify::Result<Event>>();
    drop(tx);
    assert_eq!(next_changes(&rx, "/repo", Path::new(INDEX)), None);
}

#[test]
fn paths_git_ignores_are_read_from_check_ignore() {
    let runner = FakeRunner::new(vec![Ok("target/a\0target/b\0")]);
    let paths = string_set(&["target/a", "target/b", "src/a.rs"]);
    assert_eq!(
        ignored_paths(&runner, "/repo", &paths),
        string_set(&["target/a", "target/b"])
    );
    let call = &runner.calls.lock().unwrap()[0];
    assert_eq!(call.args, ["-C", "/repo", "check-ignore", "-z", "--stdin"]);
    let mut sent: Vec<&str> = call.stdin.as_deref().unwrap().split('\0').collect();
    sent.sort_unstable();
    assert_eq!(sent, ["src/a.rs", "target/a", "target/b"]);
}

#[test]
fn a_failing_check_ignore_means_nothing_is_ignored() {
    // Git exits with 1 when it ignores none of the paths.
    let runner = FakeRunner::new(vec![Err("")]);
    assert_eq!(
        ignored_paths(&runner, "/repo", &string_set(&["src/a.rs"])),
        HashSet::new()
    );
}

#[test]
fn no_paths_need_no_git() {
    let runner = FakeRunner::new(Vec::new());
    assert_eq!(
        ignored_paths(&runner, "/repo", &HashSet::new()),
        HashSet::new()
    );
    assert_eq!(runner.args(), Vec::<Vec<String>>::new());
}

#[test]
fn changed_files_count_unless_git_ignores_all_of_them() {
    let ignored_build = FakeRunner::new(vec![Ok("target/a\0")]);
    assert!(!files_changed(
        &ignored_build,
        "/repo",
        &string_set(&["target/a"])
    ));
    let source_edit = FakeRunner::new(vec![Ok("target/a\0")]);
    assert!(files_changed(
        &source_edit,
        "/repo",
        &string_set(&["target/a", "src/a.rs"])
    ));
}

#[test]
fn no_changed_files_need_no_git() {
    let runner = FakeRunner::new(Vec::new());
    assert!(!files_changed(&runner, "/repo", &HashSet::new()));
    assert_eq!(runner.args(), Vec::<Vec<String>>::new());
}

#[test]
fn the_index_stamp_changes_when_git_replaces_the_index() {
    let dir = TempDir::new();
    let index = dir.path().join("index");
    fs::write(&index, "same").unwrap();
    let first = index_stamp(&index);
    assert!(first.is_some());
    assert_eq!(index_stamp(&index), first, "reading it again");
    // Git writes `index.lock` and renames it over the index.
    let lock = dir.path().join("index.lock");
    fs::write(&lock, "same").unwrap();
    fs::rename(&lock, &index).unwrap();
    assert_ne!(index_stamp(&index), first);
}

#[test]
fn a_missing_index_has_no_stamp() {
    let dir = TempDir::new();
    assert_eq!(index_stamp(&dir.path().join("index")), None);
}

#[test]
fn only_folders_git_does_not_ignore_are_watched_and_ignored_ones_are_never_read() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    for folder in [
        "src/app",
        "target/debug",
        "node_modules/pkg",
        ".git/objects",
    ] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    fs::write(dir.path().join("src/a.rs"), "a").unwrap();
    // The first level ignores two folders; `src/app` is the only second level folder.
    let runner = FakeRunner::new(vec![Ok("target\0node_modules\0"), Err("")]);
    let folders: HashSet<PathBuf> = unignored_folders(&runner, root).into_keys().collect();
    let expected: HashSet<PathBuf> = ["", "src", "src/app"]
        .iter()
        .map(|folder| dir.path().join(folder).components().collect())
        .collect();
    assert_eq!(folders, expected);
    let calls = runner.calls.lock().unwrap();
    let mut first_level: Vec<&str> = calls[0].stdin.as_deref().unwrap().split('\0').collect();
    first_level.sort_unstable();
    assert_eq!(first_level, ["node_modules", "src", "target"], "no .git");
    assert_eq!(calls[1].stdin.as_deref(), Some("src/app"));
    assert_eq!(calls.len(), 2, "no folders below src/app");
}

#[test]
fn symlinked_folders_are_not_followed() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    symlink(dir.path(), dir.path().join("src/loop")).unwrap();
    let runner = FakeRunner::new(vec![Err("")]);
    let folders = unignored_folders(&runner, root);
    assert_eq!(folders.len(), 2, "{folders:?}");
}

#[test]
fn lost_events_count_as_a_change() {
    let overflow = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    let changes = changes_of(Ok(overflow));
    assert!(changes.events_lost);
    assert!(!changes.is_empty());
}

#[test]
fn created_or_removed_folders_are_noticed() {
    let created =
        Event::new(EventKind::Create(CreateKind::Folder)).add_path(PathBuf::from("/repo/src/new"));
    let changes = changes_of(Ok(created));
    assert!(changes.folders_changed);
    assert_eq!(changes.paths, string_set(&["src/new"]));
    let removed =
        Event::new(EventKind::Remove(RemoveKind::Folder)).add_path(PathBuf::from("/repo/docs"));
    assert!(changes_of(Ok(removed)).folders_changed);
}

#[test]
fn files_and_git_folders_do_not_change_the_folders() {
    let file =
        Event::new(EventKind::Create(CreateKind::File)).add_path(PathBuf::from("/repo/a.rs"));
    assert!(!changes_of(Ok(file)).folders_changed);
    let in_git = Event::new(EventKind::Create(CreateKind::Folder))
        .add_path(PathBuf::from("/repo/.git/rebase-merge"));
    assert!(!changes_of(Ok(in_git)).folders_changed);
}

#[test]
fn a_renamed_folder_is_noticed_but_a_renamed_file_is_not() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    fs::create_dir(dir.path().join("docs")).unwrap();
    fs::write(dir.path().join("a.rs"), "a").unwrap();
    let renamed = |name: &str| {
        Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To)))
            .add_path(dir.path().join(name))
    };
    let mut changes = Changes::default();
    changes.add(root, Path::new(INDEX), Ok(renamed("a.rs")));
    assert!(!changes.folders_changed, "a file");
    changes.add(root, Path::new(INDEX), Ok(renamed("docs")));
    assert!(changes.folders_changed, "a folder");
}

#[test]
fn a_folder_created_again_is_watched_again() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    fs::create_dir(dir.path().join("docs")).unwrap();
    let watched = unignored_folders(&FakeRunner::new(vec![Err("")]), root);
    assert_eq!(folders_to_watch(&watched, &watched), Vec::<&PathBuf>::new());
    // Moved out, it keeps its inode, so the new folder cannot reuse it.
    let elsewhere = TempDir::new();
    fs::rename(dir.path().join("docs"), elsewhere.path().join("docs")).unwrap();
    fs::create_dir(dir.path().join("docs")).unwrap();
    let folders = unignored_folders(&FakeRunner::new(vec![Err("")]), root);
    assert_eq!(
        folders_to_watch(&watched, &folders),
        [&dir.path().join("docs")]
    );
}

#[test]
fn new_folders_are_watched_and_known_ones_are_not() {
    let watched = HashMap::from([(PathBuf::from("/repo"), 1), (PathBuf::from("/repo/src"), 2)]);
    let folders = HashMap::from([
        (PathBuf::from("/repo"), 1),
        (PathBuf::from("/repo/docs"), 3),
    ]);
    assert_eq!(
        folders_to_watch(&watched, &folders),
        [&PathBuf::from("/repo/docs")]
    );
    assert_eq!(
        folders_to_watch(&HashMap::new(), &HashMap::new()),
        Vec::<&PathBuf>::new()
    );
}

#[test]
fn submodules_are_not_read_or_watched() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    fs::create_dir_all(dir.path().join("vendor/lib/src")).unwrap();
    fs::write(
        dir.path().join("vendor/lib/.git"),
        "gitdir: ../../.git/modules/lib",
    )
    .unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let runner = FakeRunner::new(vec![Err("")]);
    let folders: HashSet<PathBuf> = unignored_folders(&runner, root).into_keys().collect();
    let expected: HashSet<PathBuf> = ["", "src", "vendor"]
        .iter()
        .map(|folder| dir.path().join(folder).components().collect())
        .collect();
    assert_eq!(folders, expected);
    let calls = runner.calls.lock().unwrap();
    assert_eq!(
        calls.len(),
        1,
        "check-ignore never gets paths inside the submodule"
    );
}

#[test]
fn a_folder_that_cannot_be_watched_is_skipped_and_the_rest_are_watched() {
    let dir = TempDir::new();
    let root = dir.path().to_str().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let (events_tx, _events) = channel();
    let mut watcher = RecommendedWatcher::new(events_tx, Config::default()).unwrap();
    let mut watched_folders = HashMap::new();
    let runner = FakeRunner::new(vec![Err("")]);
    let result = watch_new_folders(&mut watcher, &mut watched_folders, &runner, root);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_ok(), "{result:?}");
    let mut folders: Vec<&PathBuf> = watched_folders.keys().collect();
    folders.sort();
    assert_eq!(folders, [&PathBuf::from(root), &dir.path().join("src")]);
}
