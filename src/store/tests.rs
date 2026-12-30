use super::*;
use crate::test_support::{TempDir, group, hunk, vars};

#[test]
fn data_dir_prefers_xdg_data_home() {
    let get = vars(&[("XDG_DATA_HOME", "/xdg"), ("HOME", "/home/me")]);
    assert_eq!(data_dir(get), Some(PathBuf::from("/xdg/prv")));
}

#[test]
fn data_dir_falls_back_to_home() {
    let get = vars(&[("XDG_DATA_HOME", ""), ("HOME", "/home/me")]);
    assert_eq!(
        data_dir(get),
        Some(PathBuf::from("/home/me/.local/share/prv"))
    );
}

#[test]
fn data_dir_is_none_without_home() {
    assert_eq!(data_dir(vars(&[("HOME", "")])), None);
    assert_eq!(data_dir(|_| None), None);
}

#[test]
fn cache_key_ignores_line_numbers_but_not_other_inputs() {
    let a = hunk("@@ -1 +1 @@ ctx", &["+x"]);
    let moved = hunk("@@ -9 +9 @@ ctx", &["+x"]);
    let other = hunk("@@ -1 +1 @@ ctx", &["+y"]);
    let checker = |host: &str, model: &str, question_hash: &str| Checker {
        host: host.to_string(),
        model: model.to_string(),
        question_hash: question_hash.to_string(),
    };
    let base = checker("host", "model", "question");
    let key = cache_key(&base, "path", &a);
    assert_eq!(key, cache_key(&base, "path", &moved));
    assert_ne!(key, cache_key(&base, "path", &other));
    assert_ne!(
        key,
        cache_key(&checker("other", "model", "question"), "path", &a)
    );
    assert_ne!(
        key,
        cache_key(&checker("host", "other", "question"), "path", &a)
    );
    assert_ne!(
        key,
        cache_key(&checker("host", "model", "other"), "path", &a)
    );
    assert_ne!(key, cache_key(&base, "other", &a));
}

#[test]
fn cache_keys_stay_the_same_as_before_checkers() {
    let a = hunk("@@ -1 +1 @@ ctx", &["+x"]);
    let checker = Checker {
        host: "host".to_string(),
        model: "model".to_string(),
        question_hash: "question".to_string(),
    };
    assert_eq!(
        cache_key(&checker, "path", &a),
        sha256_hex(&[
            "host",
            "model",
            "question",
            "path",
            &a.content_without_line_numbers()
        ]),
        "answers cached by an older prv are still found"
    );
}

#[test]
fn nothing_saved_loads_empty() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    assert!(store.load_cache().is_empty());
    assert!(store.load_marks("owner/repo#1").unwrap().is_empty());
}

#[test]
fn cache_round_trips() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().join("nested"));
    let cache = CheckCache::from([(
        "key".to_string(),
        CachedCheck {
            probability: 0.5,
            last_used: 7,
        },
    )]);
    store.save_cache(&cache).unwrap();
    assert_eq!(store.load_cache(), cache);
    let names: Vec<String> = fs::read_dir(dir.path().join("nested"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["clef_cache.json"], "no temp file is left");
}

#[test]
fn marks_round_trip_per_pr() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let marks = Marks::from([(
        "src/a.rs".to_string(),
        FileMarks {
            real: Some("hash".to_string()),
            noop: None,
        },
    )]);
    store.save_marks("owner/repo#1", &marks).unwrap();
    assert_eq!(store.load_marks("owner/repo#1").unwrap(), marks);
    assert!(store.load_marks("owner/repo#2").unwrap().is_empty());
}

#[test]
fn marks_file_name_is_sanitized() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("own.er/re_po-x#1", &Marks::new()).unwrap();
    assert!(dir.path().join("marks/own.er_re_po-x_1.json").exists());
}

#[test]
fn corrupt_file_loads_empty() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    fs::write(dir.path().join("clef_cache.json"), "not json").unwrap();
    assert!(store.load_cache().is_empty());
}

#[test]
fn unwritable_dir_is_an_error() {
    let dir = TempDir::new();
    let blocker = dir.path().join("file");
    fs::write(&blocker, "").unwrap();
    let store = Store::new(blocker.clone());
    let error = store.save_cache(&CheckCache::new()).unwrap_err();
    assert!(
        error.starts_with(&format!(
            "cannot write {}",
            blocker.join("clef_cache.json").display()
        )),
        "{error}"
    );
}

#[test]
fn groups_round_trip_per_pr() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    assert_eq!(store.load_groups("o/r#1"), SavedGroups::default());
    let groups = vec![group("Core", &["a.rs"])];
    store.save_groups("o/r#1", Tab::Changes, &groups).unwrap();
    let saved = store.load_groups("o/r#1");
    assert_eq!(saved.tabs.get(&Tab::Changes), Some(&groups));
    assert_eq!(store.load_groups("o/r#2"), SavedGroups::default());
    assert!(dir.path().join("groups/o_r_1.json").exists());
}

#[test]
fn corrupt_groups_load_as_nothing_saved() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    fs::create_dir_all(dir.path().join("groups")).unwrap();
    fs::write(dir.path().join("groups/o_r_1.json"), "{\"tabs\": 3}").unwrap();
    assert_eq!(store.load_groups("o/r#1"), SavedGroups::default());
}

#[test]
fn groups_that_cannot_be_read_are_not_overwritten() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let path = dir.path().join("groups/o_r_1.json");
    fs::create_dir_all(dir.path().join("groups")).unwrap();
    for content in [&b"not json"[..], b"", b"\xff\xfe"] {
        fs::write(&path, content).unwrap();
        for tab in [Tab::Changes, Tab::Unit] {
            let error = store.save_groups("o/r#1", tab, &[]).unwrap_err();
            assert!(
                error.starts_with(&format!("cannot read {}", path.display())),
                "{content:?}, {tab:?}: {error}"
            );
            assert_eq!(fs::read(&path).unwrap(), content, "{tab:?}");
        }
    }
}

#[test]
fn saving_one_tab_keeps_the_groups_of_the_others() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let tabs = [
        (Tab::Changes, vec![group("Code", &["a.rs"])]),
        (Tab::Unit, vec![group("Tests", &["a_test.go"])]),
    ];
    for (tab, groups) in &tabs {
        store.save_groups("o/r#1", *tab, groups).unwrap();
    }
    let saved = store.load_groups("o/r#1");
    for (tab, groups) in &tabs {
        assert_eq!(saved.tabs.get(tab), Some(groups), "{tab:?}");
    }
    assert_eq!(saved.tabs.get(&Tab::Blackbox), None);
}

const DAY: u64 = 24 * 60 * 60;

fn check(last_used: u64) -> CachedCheck {
    CachedCheck {
        probability: 0.5,
        last_used,
    }
}

#[test]
fn prune_forgets_old_cached_answers() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let now = 100 * DAY;
    let cache = CheckCache::from([
        ("old".to_string(), check(now - 31 * DAY)),
        ("recent".to_string(), check(now - 29 * DAY)),
    ]);
    store.save_cache(&cache).unwrap();
    store.prune(now);
    let kept: Vec<String> = store.load_cache().into_keys().collect();
    assert_eq!(kept, ["recent"]);
}

#[test]
fn prune_deletes_old_marks_and_groups_files() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("o/r#1", &Marks::new()).unwrap();
    store.save_groups("o/r#1", Tab::Changes, &[]).unwrap();
    store.prune(unix_now() + 29 * DAY);
    assert!(dir.path().join("marks/o_r_1.json").exists());
    assert!(dir.path().join("groups/o_r_1.json").exists());
    store.prune(unix_now() + 31 * DAY);
    assert!(!dir.path().join("marks/o_r_1.json").exists());
    assert!(!dir.path().join("groups/o_r_1.json").exists());
}

#[test]
fn prune_without_saved_data_does_nothing() {
    let dir = TempDir::new();
    Store::new(dir.path().join("missing")).prune(unix_now());
    assert!(!dir.path().join("missing").exists());
}

#[test]
fn times_before_the_epoch_count_as_zero() {
    assert_eq!(seconds_since_epoch(UNIX_EPOCH - Duration::from_secs(5)), 0);
    assert!(unix_now() > 1_700_000_000);
}

#[test]
fn saving_the_cache_keeps_answers_saved_by_another_window() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store
        .save_cache(&CheckCache::from([("theirs".to_string(), check(1))]))
        .unwrap();
    store
        .save_cache(&CheckCache::from([("mine".to_string(), check(2))]))
        .unwrap();
    let mut keys: Vec<String> = store.load_cache().into_keys().collect();
    keys.sort();
    assert_eq!(keys, ["mine", "theirs"]);
}

#[test]
fn saving_marks_keeps_marks_of_other_files() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let mark = |hash: &str| FileMarks {
        real: Some(hash.to_string()),
        noop: None,
    };
    store
        .save_marks("o/r#1", &Marks::from([("a.rs".to_string(), mark("a"))]))
        .unwrap();
    store
        .save_marks("o/r#1", &Marks::from([("b.rs".to_string(), mark("b"))]))
        .unwrap();
    store
        .save_marks(
            "o/r#1",
            &Marks::from([("a.rs".to_string(), FileMarks::default())]),
        )
        .unwrap();
    let saved = store.load_marks("o/r#1").unwrap();
    assert_eq!(saved["a.rs"], FileMarks::default());
    assert_eq!(saved["b.rs"], mark("b"));
}

#[test]
fn saving_leaves_no_temp_file() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("o/r#1", &Marks::new()).unwrap();
    let names: Vec<String> = fs::read_dir(dir.path().join("marks"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["o_r_1.json"]);
}

#[test]
fn opening_a_pr_keeps_its_files_from_being_pruned() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("o/r#1", &Marks::new()).unwrap();
    let path = dir.path().join("marks/o_r_1.json");
    let long_ago = SystemTime::now() - Duration::from_secs(40 * DAY);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    store.touch_pr("o/r#1");
    store.touch_pr("o/r#2");
    store.prune(unix_now());
    assert!(path.exists());
}

#[test]
fn pr_keys_keep_their_plain_file_names() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    store.save_marks("own.er/re_po-x#1", &Marks::new()).unwrap();
    assert!(dir.path().join("marks/own.er_re_po-x_1.json").exists());
}

#[test]
fn local_keys_that_would_share_a_file_name_do_not() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let mark = FileMarks {
        real: Some("hash".to_string()),
        noop: None,
    };
    let marks = Marks::from([("a.rs".to_string(), mark)]);
    for key in ["local:/p/日本", "local:/a/foo_bar"] {
        store.save_marks(key, &marks).unwrap();
    }
    for key in ["local:/p/中国", "local:/a/foo/bar"] {
        assert!(
            store.load_marks(key).unwrap().is_empty(),
            "{key} has its own file"
        );
    }
    assert_eq!(store.load_marks("local:/p/日本").unwrap(), marks);
}

#[test]
fn groups_saved_by_older_versions_are_ignored_and_replaced() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    fs::create_dir_all(dir.path().join("groups")).unwrap();
    fs::write(
        dir.path().join("groups/o_r_1.json"),
        r#"{"content_hash":"hash","groups":[{"name":"Core","files":["a.rs"]}]}"#,
    )
    .unwrap();
    assert_eq!(store.load_groups("o/r#1"), SavedGroups::default());
    let unit = vec![group("Tests", &["a_test.go"])];
    store.save_groups("o/r#1", Tab::Unit, &unit).unwrap();
    let saved = store.load_groups("o/r#1");
    assert_eq!(saved.tabs, HashMap::from([(Tab::Unit, unit)]));
}

#[test]
fn marks_that_cannot_be_read_are_not_overwritten() {
    let dir = TempDir::new();
    let store = Store::new(dir.path().to_path_buf());
    let path = dir.path().join("marks/o_r_1.json");
    fs::create_dir_all(dir.path().join("marks")).unwrap();
    for content in [&b"not json"[..], b"", b"\xff\xfe"] {
        fs::write(&path, content).unwrap();
        let error = store.save_marks("o/r#1", &Marks::new()).unwrap_err();
        assert!(
            error.starts_with(&format!("cannot read {}", path.display())),
            "{content:?}: {error}"
        );
        assert_eq!(fs::read(&path).unwrap(), content);
    }
}
