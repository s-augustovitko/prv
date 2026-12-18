use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use super::*;
use crate::config::Config;
use crate::test_support::TempDir;

/// Writes `yaml` to a private `config.yaml` in `dir` and returns its path.
fn config_file(dir: &TempDir, yaml: &str) -> PathBuf {
    let path = dir.path().join("config.yaml");
    std::fs::write(&path, yaml).unwrap();
    set_mode(&path, 0o600);
    path
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn read(dir: &TempDir, yaml: &str) -> Result<HashMap<&'static str, String>, String> {
    read_config_file(&config_file(dir, yaml))
}

#[test]
fn every_setting_can_be_set_in_the_file() {
    for (key, name) in SETTINGS {
        let dir = TempDir::new();
        let (section, field) = name.split_once('.').unwrap();
        let value = if section == "test_folders" {
            "[x]"
        } else {
            "x"
        };
        let vars = read(&dir, &format!("{section}:\n  {field}: {value}\n")).unwrap();
        assert_eq!(vars, HashMap::from([(key, "x".to_string())]), "{name}");
    }
}

#[test]
fn every_setting_has_one_name_in_the_file() {
    let mut keys: Vec<&str> = SETTINGS.iter().map(|(key, _)| *key).collect();
    let mut names: Vec<&str> = SETTINGS.iter().map(|(_, name)| *name).collect();
    keys.sort_unstable();
    keys.dedup();
    names.sort_unstable();
    names.dedup();
    assert_eq!((keys.len(), names.len()), (SETTINGS.len(), SETTINGS.len()));
}

#[test]
fn numbers_keep_their_spelling() {
    let dir = TempDir::new();
    let vars = read(&dir, "thresholds:\n  noop: 90.50\ncheck:\n  workers: 007\n").unwrap();
    assert_eq!(vars["NOOP_THRESHOLD"], "90.50");
    assert_eq!(vars["CHECK_WORKERS"], "007");
}

#[test]
fn lists_become_comma_separated_names() {
    let dir = TempDir::new();
    let yaml =
        "test_folders:\n  unit: [test, spëc, 測試]\n  unit_suffixes:\n    - .test\n    - _test\n";
    let vars = read(&dir, yaml).unwrap();
    assert_eq!(vars["UNIT_TEST_FOLDERS"], "test,spëc,測試");
    assert_eq!(vars["UNIT_TEST_SUFFIXES"], ".test,_test");
}

#[test]
fn empty_values_and_lists_count_as_unset() {
    let dir = TempDir::new();
    let yaml = "decision:\n  model:\n  api_key: ''\ntest_folders:\n  unit: []\ngrouping:\n";
    let vars = read(&dir, yaml).unwrap();
    assert_eq!(vars.get("DECISION_MODEL"), None);
    assert_eq!(vars.get("GROUPING_PROVIDER"), None);
    assert_eq!(vars["DECISION_API_KEY"], "");
    assert_eq!(vars["UNIT_TEST_FOLDERS"], "");
}

#[test]
fn an_empty_or_missing_file_has_no_settings() {
    let dir = TempDir::new();
    assert_eq!(read(&dir, ""), Ok(HashMap::new()));
    let missing = dir.path().join("missing.yaml");
    assert_eq!(read_config_file(&missing), Ok(HashMap::new()));
}

#[test]
fn unknown_or_repeated_settings_and_bad_yaml_are_errors_with_the_line() {
    let cases = [
        (
            "decision:\n  modle: x\n",
            "unknown field `modle`",
            "line 2, column 3",
        ),
        (
            "decison:\n  model: x\n",
            "unknown field `decison`",
            "line 1, column 1",
        ),
        (
            "decision:\n  model: a\n  model: b\n",
            "duplicate mapping key",
            "line 3, column 3",
        ),
        ("decision:\n  model: [a\n", "", "line 2, column 10"),
        ("decision: x\n", "", "line 1, column 11"),
        ("test_folders:\n  unit: x\n", "", "line 2, column 9"),
    ];
    for (yaml, reason, location) in cases {
        let dir = TempDir::new();
        let path = config_file(&dir, yaml);
        let error = read_config_file(&path).unwrap_err();
        let start = format!("cannot read {}: ", path.display());
        assert!(error.starts_with(&start), "{error}");
        assert!(error.contains(reason), "{yaml:?}: {error}");
        assert!(
            error.ends_with(&format!("at {location}")),
            "{yaml:?}: {error}"
        );
    }
}

#[test]
fn a_folder_instead_of_a_file_is_an_error() {
    let dir = TempDir::new();
    let error = read_config_file(dir.path()).unwrap_err();
    assert!(
        error.starts_with(&format!("cannot read {}: ", dir.path().display())),
        "{error}"
    );
}

#[test]
fn an_api_key_in_a_file_others_can_open_is_an_error_that_says_how_to_fix_it() {
    for (yaml, mode) in [
        ("decision:\n  api_key: secret\n", 0o644),
        ("grouping:\n  api_key: secret\n", 0o640),
        ("check:\n  api_key: secret\n", 0o604),
        ("decision:\n  api_key: secret\n", 0o602),
    ] {
        let dir = TempDir::new();
        let path = config_file(&dir, yaml);
        set_mode(&path, mode);
        let error = read_config_file(&path).unwrap_err();
        assert_eq!(
            error,
            format!(
                "{} holds an API key, but other users can open it (permissions {mode:o}).\n\
                 Make it private with:\n\n    chmod 600 '{}'",
                path.display(),
                path.display()
            )
        );
    }
}

#[test]
fn a_private_file_or_a_file_without_api_keys_may_be_open_to_others() {
    let dir = TempDir::new();
    let path = config_file(&dir, "decision:\n  api_key: secret\n");
    assert_eq!(
        read_config_file(&path).unwrap()["DECISION_API_KEY"],
        "secret"
    );
    set_mode(&path, 0o400);
    assert!(read_config_file(&path).is_ok());
    for yaml in ["decision:\n  model: m\n", "decision:\n  api_key: '  '\n"] {
        let dir = TempDir::new();
        let path = config_file(&dir, yaml);
        set_mode(&path, 0o644);
        assert!(read_config_file(&path).is_ok(), "{yaml:?}");
    }
}

#[test]
fn the_old_clef_and_ollama_sections_are_unknown_settings() {
    for (yaml, section) in [
        ("clef:\n  workers: 2\n", "clef"),
        ("ollama:\n  model: clef\n", "ollama"),
    ] {
        let dir = TempDir::new();
        let error = read(&dir, yaml).unwrap_err();
        assert!(
            error.contains(&format!("unknown field `{section}`")),
            "{error}"
        );
    }
}

#[test]
fn the_fix_quotes_paths_with_spaces_and_quotes() {
    assert_eq!(shell_quoted(Path::new("/a b/c")), "'/a b/c'");
    assert_eq!(shell_quoted(Path::new("/it's")), r"'/it'\''s'");
}

#[test]
fn settings_are_named_by_their_file_key_and_variable() {
    assert_eq!(
        setting_name("NOOP_THRESHOLD"),
        "thresholds.noop (NOOP_THRESHOLD)"
    );
}

#[test]
fn the_example_file_shows_every_setting_and_reads_cleanly() {
    let example = include_str!("../../../.example.yaml");
    let dir = TempDir::new();
    let vars = read(&dir, example).unwrap();
    for (key, name) in SETTINGS {
        let (section, field) = name.split_once('.').unwrap();
        assert!(example.contains(&format!("\n{section}:")), "{section}");
        assert!(example.contains(&format!("\n  {field}:")), "{name}");
        assert!(!vars.get(key).is_some_and(|v| v.contains('#')), "{key}");
    }
    let example_config = Config::from_vars(|key| vars.get(key).cloned()).unwrap();
    let default_config = Config::from_vars(|_| None).unwrap();
    assert_eq!(format!("{example_config:?}"), format!("{default_config:?}"));
}

#[test]
fn an_empty_config_needs_nothing_to_start() {
    let dir = TempDir::new();
    let vars = read(&dir, "").unwrap();
    assert!(Config::from_vars(|key| vars.get(key).cloned()).is_ok());
}

#[test]
fn errors_do_not_show_the_file_so_api_keys_stay_hidden() {
    let dir = TempDir::new();
    let yaml = "decision:\n  api_key: s3cret\n  api_key: s3cret\n";
    let error = read(&dir, yaml).unwrap_err();
    assert!(error.contains("duplicate mapping key: api_key"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
}

#[test]
fn list_items_that_are_blank_or_hold_a_comma_are_errors() {
    for (items, shown) in [
        ("['']", r#"[""]"#),
        ("[' ', a]", r#"[" ", "a"]"#),
        ("['a,b']", r#"["a,b"]"#),
    ] {
        let dir = TempDir::new();
        let path = config_file(&dir, &format!("test_folders:\n  unit: {items}\n"));
        assert_eq!(
            read_config_file(&path).unwrap_err(),
            format!(
                "cannot read {}: test_folders.unit (UNIT_TEST_FOLDERS) must list names that \
                 are not blank and hold no comma, got {shown}",
                path.display()
            )
        );
    }
}
