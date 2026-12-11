use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{DirEntryExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{
    Config, ErrorKind, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher,
};

use super::{git, git_with_stdin, nul_separated};
use crate::runner::CommandRunner;
use crate::worker::WorkerMessage;

/// How long changes are gathered into one refresh, so a save or a build refreshes once.
const GATHER_TIME: Duration = Duration::from_millis(300);

/// What changed in a burst of events.
#[derive(Debug, Default, PartialEq)]
struct Changes {
    /// Paths relative to the repository, outside `.git`.
    paths: HashSet<String>,
    /// Whether git's index changed, like after a `git add` outside prv.
    index: bool,
    /// Whether a folder came or went, so the watched folders need a new scan.
    folders_changed: bool,
    /// Whether the system dropped events, like when its queue overflows.
    events_lost: bool,
}

impl Changes {
    /// Adds the paths of `event`: git's `index`, and those inside `root` but outside `.git`.
    fn add(&mut self, root: &str, index: &Path, event: notify::Result<Event>) {
        let Ok(event) = event else {
            return;
        };
        self.events_lost |= event.need_rescan();
        for path in &event.paths {
            if path == index {
                self.index = true;
            } else if let Some(relative) = relative_path(root, path) {
                self.paths.insert(relative);
                self.folders_changed |= adds_or_removes_folder(event.kind, path);
            }
        }
    }

    fn is_empty(&self) -> bool {
        !self.index && self.paths.is_empty() && !self.events_lost
    }
}

/// Whether an event of `kind` on `path` adds, removes or renames a folder.
fn adds_or_removes_folder(kind: EventKind, path: &Path) -> bool {
    match kind {
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => true,
        EventKind::Modify(ModifyKind::Name(_)) => path.is_dir(),
        _ => false,
    }
}

/// Watches the repository at `root` until prv quits, sending `FilesChanged` when git's index or
/// a file git does not ignore changes. Returns why watching stopped.
pub fn watch_files(
    root: &str,
    runner: &dyn CommandRunner,
    tx: &Sender<WorkerMessage>,
) -> Result<(), String> {
    let cannot_watch = |e: notify::Error| format!("cannot watch {root} for changes: {e}");
    let index_path = git(
        runner,
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?;
    let index = PathBuf::from(index_path.trim());
    let (events_tx, events) = mpsc::channel();
    // Without access events, which prv itself causes by reading the files.
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let mut watcher = RecommendedWatcher::new(events_tx, config).map_err(cannot_watch)?;
    // Git replaces the index file, so its folder is watched.
    let index_folder = index.parent().unwrap_or(&index);
    watcher
        .watch(index_folder, RecursiveMode::NonRecursive)
        .map_err(cannot_watch)?;
    let mut watched_folders = HashMap::new();
    watch_new_folders(&mut watcher, &mut watched_folders, runner, root).map_err(cannot_watch)?;
    while let Some(changes) = next_changes(&events, root, &index) {
        if changes.folders_changed || changes.events_lost {
            watch_new_folders(&mut watcher, &mut watched_folders, runner, root)
                .map_err(cannot_watch)?;
        }
        let files_changed = changes.events_lost || files_changed(runner, root, &changes.paths);
        if !files_changed && !changes.index {
            continue;
        }
        let change = match index_stamp(&index) {
            Some(stamp) if !files_changed => Change::Index(stamp),
            _ => Change::Files,
        };
        if tx.send(WorkerMessage::FilesChanged(Ok(change))).is_err() {
            return Ok(());
        }
    }
    Err(format!("stopped watching {root} for changes"))
}

/// Watches the folders git does not ignore that are new or created again, and forgets the gone
/// ones. A folder that cannot be watched is tried again on the next scan.
fn watch_new_folders(
    watcher: &mut RecommendedWatcher,
    watched_folders: &mut HashMap<PathBuf, u64>,
    runner: &dyn CommandRunner,
    root: &str,
) -> notify::Result<()> {
    let folders = unignored_folders(runner, root);
    for gone in watched_folders
        .keys()
        .filter(|folder| !folders.contains_key(*folder))
    {
        // A deleted folder's watch is already gone.
        let _ = watcher.unwatch(gone);
    }
    let mut skipped = Vec::new();
    for new in folders_to_watch(watched_folders, &folders) {
        match watcher.watch(new, RecursiveMode::NonRecursive) {
            Ok(()) => {}
            // Out of watches, auto-update would miss folders, so it stops and says why.
            Err(error) if matches!(error.kind, ErrorKind::MaxFilesWatch) => return Err(error),
            Err(_) => skipped.push(new.clone()),
        }
    }
    *watched_folders = folders;
    for folder in skipped {
        watched_folders.remove(&folder);
    }
    Ok(())
}

/// What changed in the next burst of events; `None` once the watcher is gone.
fn next_changes(
    events: &Receiver<notify::Result<Event>>,
    root: &str,
    index: &Path,
) -> Option<Changes> {
    let mut changes = Changes::default();
    while changes.is_empty() {
        changes.add(root, index, events.recv().ok()?);
    }
    let gather_end = Instant::now() + GATHER_TIME;
    while let Some(time_left) = gather_end.checked_duration_since(Instant::now()) {
        let Ok(event) = events.recv_timeout(time_left) else {
            break;
        };
        changes.add(root, index, event);
    }
    Some(changes)
}

/// What changed: files, or only git's index, as `stamp` tells.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Files,
    Index(IndexStamp),
}

/// The `folders` not in `watched`, or there with another inode because they were created again.
fn folders_to_watch<'a>(
    watched: &HashMap<PathBuf, u64>,
    folders: &'a HashMap<PathBuf, u64>,
) -> Vec<&'a PathBuf> {
    folders
        .iter()
        .filter(|(folder, inode)| watched.get(*folder) != Some(*inode))
        .map(|(folder, _)| folder)
        .collect()
}

/// Tells one write of git's index from another: git writes a new file and renames it over the
/// index, so the inode changes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct IndexStamp {
    inode: u64,
    modified: Option<SystemTime>,
}

pub fn index_stamp(index: &Path) -> Option<IndexStamp> {
    let metadata = fs::metadata(index).ok()?;
    Some(IndexStamp {
        inode: metadata.ino(),
        modified: metadata.modified().ok(),
    })
}

/// Whether any of the changed `paths` is a file git does not ignore.
fn files_changed(runner: &dyn CommandRunner, root: &str, paths: &HashSet<String>) -> bool {
    ignored_paths(runner, root, paths).len() < paths.len()
}

/// The folders of the repository at `root` that git does not ignore, outside `.git`, with their
/// inodes. They are read level by level, so an ignored folder like `node_modules` is never read.
fn unignored_folders(runner: &dyn CommandRunner, root: &str) -> HashMap<PathBuf, u64> {
    let root_inode = fs::metadata(root).map_or(0, |metadata| metadata.ino());
    let mut folders = HashMap::from([(PathBuf::from(root), root_inode)]);
    let mut level = vec![PathBuf::from(root)];
    while !level.is_empty() {
        let found: HashMap<PathBuf, u64> =
            level.iter().flat_map(|folder| subfolders(folder)).collect();
        let relative: HashSet<String> = found
            .keys()
            .filter_map(|folder| relative_path(root, folder))
            .collect();
        let ignored = ignored_paths(runner, root, &relative);
        level = Vec::new();
        for (folder, inode) in found {
            if relative_path(root, &folder).is_some_and(|path| !ignored.contains(&path)) {
                level.push(folder.clone());
                folders.insert(folder, inode);
            }
        }
    }
    folders
}

/// The folders right inside `folder` with their inodes, without links to folders and submodules,
/// whose changes git does not show file by file.
fn subfolders(folder: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| fs::symlink_metadata(entry.path().join(".git")).is_err())
        .map(|entry| (entry.path(), entry.ino()))
        .collect()
}

/// `path` relative to `root`, unless it is `root` itself, outside it or inside a `.git` folder.
fn relative_path(root: &str, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let in_git = relative.components().any(|part| part.as_os_str() == ".git");
    if relative.as_os_str().is_empty() || in_git {
        return None;
    }
    Some(relative.to_string_lossy().into_owned())
}

/// Which of `paths` git ignores, like build output.
fn ignored_paths(
    runner: &dyn CommandRunner,
    root: &str,
    paths: &HashSet<String>,
) -> HashSet<String> {
    if paths.is_empty() {
        return HashSet::new();
    }
    let listing: Vec<&str> = paths.iter().map(String::as_str).collect();
    let args = ["check-ignore", "-z", "--stdin"];
    // Git also fails when it ignores none of the paths.
    let Ok(ignored) = git_with_stdin(runner, root, &args, Some(&listing.join("\0"))) else {
        return HashSet::new();
    };
    nul_separated(&ignored).map(str::to_string).collect()
}

#[cfg(test)]
mod tests;
