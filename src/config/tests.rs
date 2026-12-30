use std::time::Duration;

use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::test_support::{TempDir, strings, vars};

/// Writes `yaml` as the private `config.yaml` of the user config folder `dir`.
fn write_config(dir: &TempDir, yaml: &str) {
    let path = dir.path().join("config.yaml");
    std::fs::write(&path, yaml).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn provider_has_a_label() {
    assert_eq!(Provider::Local.label(), "local");
    assert_eq!(Provider::Cloud.label(), "cloud");
}

#[test]
fn missing_vars_use_defaults() {
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.provider, Provider::Local);
    assert_eq!(config.host, DEFAULT_LOCAL_HOST);
    let cloud = Config::from_vars(vars(&[("DECISION_DEFAULT", "cloud")])).unwrap();
    assert_eq!(cloud.host, DEFAULT_CLOUD_HOST);
    assert_eq!(config.api_key, "");
    assert_eq!(config.model, DEFAULT_MODEL);
}

#[test]
fn blank_vars_count_as_missing() {
    let config =
        Config::from_vars(vars(&[("DECISION_MODEL", "  "), ("DECISION_DEFAULT", "")])).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
    assert_eq!(config.provider, Provider::Local);
}

#[test]
fn values_are_trimmed_and_hosts_lose_trailing_slashes() {
    let pairs = [
        ("DECISION_LOCAL_HOST", " http://x:1// "),
        ("DECISION_CLOUD_HOST", "https://cloud/"),
        ("DECISION_API_KEY", " key "),
        ("DECISION_MODEL", " m "),
    ];
    let config = Config::from_vars(vars(&pairs)).unwrap();
    assert_eq!(config.host, "http://x:1");
    let cloud = Config::from_vars(vars(
        &[pairs.as_slice(), &[("DECISION_DEFAULT", "cloud")]].concat(),
    ))
    .unwrap();
    assert_eq!(cloud.host, "https://cloud");
    assert_eq!(cloud.api_key, "key");
    assert_eq!(config.model, "m");
}

#[test]
fn provider_is_case_insensitive() {
    let cloud = Config::from_vars(vars(&[("DECISION_DEFAULT", " Cloud ")])).unwrap();
    let local = Config::from_vars(vars(&[("DECISION_DEFAULT", "LOCAL")])).unwrap();
    assert_eq!(cloud.provider, Provider::Cloud);
    assert_eq!(local.provider, Provider::Local);
}

#[test]
fn unknown_provider_is_an_error() {
    let error = Config::from_vars(vars(&[("DECISION_DEFAULT", "remote")])).unwrap_err();
    assert_eq!(
        error,
        "decision.default (DECISION_DEFAULT) must be local or cloud, got \"remote\""
    );
}

#[test]
fn only_the_cloud_gets_the_api_key() {
    let local = Config::from_vars(vars(&[("DECISION_API_KEY", "secret")])).unwrap();
    assert_eq!(local.api_key, "");
    let cloud = Config::from_vars(vars(&[
        ("DECISION_API_KEY", "secret"),
        ("DECISION_DEFAULT", "cloud"),
    ]))
    .unwrap();
    assert_eq!(cloud.api_key, "secret");
}

#[test]
fn user_config_dir_prefers_xdg_config_home_then_needs_a_home() {
    let xdg = vars(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/me")]);
    assert_eq!(user_config_dir(xdg), Some(PathBuf::from("/xdg/prv")));
    let home = vars(&[("XDG_CONFIG_HOME", ""), ("HOME", "/home/me")]);
    assert_eq!(
        user_config_dir(home),
        Some(PathBuf::from("/home/me/.config/prv"))
    );
    assert_eq!(user_config_dir(vars(&[("HOME", "")])), None);
    assert_eq!(user_config_dir(|_| None), None);
}

#[test]
fn env_wins_over_the_user_file() {
    let dir = TempDir::new();
    write_config(
        &dir,
        "decision:\n  model: user\n  api_key: user-key\n  default: cloud\n",
    );
    let config = Config::load(vars(&[("DECISION_MODEL", "env")]), Some(dir.path())).unwrap();
    assert_eq!(config.model, "env");
    assert_eq!(config.api_key, "user-key");
    assert_eq!(config.provider, Provider::Cloud);
}

#[test]
fn a_missing_user_file_or_folder_is_ignored() {
    let dir = TempDir::new();
    let config = Config::load(|_| None, Some(dir.path())).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
    let config = Config::load(|_| None, Some(&dir.path().join("missing"))).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
    let config = Config::load(|_| None, None).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
}

#[test]
fn an_old_env_file_stops_the_app_and_says_where_its_settings_go() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join(".env"), "DECISION_MODEL=m\n").unwrap();
    write_config(&dir, "decision:\n  model: m\n");
    let error = Config::load(|_| None, Some(dir.path())).unwrap_err();
    assert_eq!(
        error,
        format!(
            "{} is no longer read: move its settings to {} (see .example.yaml), then delete it",
            dir.path().join(".env").display(),
            dir.path().join("config.yaml").display()
        )
    );
}

#[test]
fn an_old_environment_variable_stops_the_app_and_names_its_new_name() {
    let cases = [
        ("OLLAMA_DEFAULT", "DECISION_DEFAULT"),
        ("OLLAMA_LOCAL_HOST", "DECISION_LOCAL_HOST"),
        ("OLLAMA_CLOUD_HOST", "DECISION_CLOUD_HOST"),
        ("OLLAMA_MODEL", "DECISION_MODEL"),
        ("CLEF_WORKERS", "CHECK_WORKERS"),
        ("CLEF_TIMEOUT_SECONDS", "CHECK_TIMEOUT_SECONDS"),
    ];
    for (old_name, new_name) in cases {
        let error = Config::load(vars(&[(old_name, "secret-value")]), None).unwrap_err();
        assert_eq!(
            error,
            format!("{old_name} is no longer read: rename it to {new_name}"),
            "{old_name}"
        );
    }
}

#[test]
fn blank_old_variables_and_ollamas_own_variables_do_not_stop_the_app() {
    let cases = [
        ("OLLAMA_DEFAULT", " "),
        ("OLLAMA_CONTEXT_LENGTH", "65536"),
        ("OLLAMA_API_KEY", "ollama-cli-key"),
    ];
    for (name, value) in cases {
        let config = Config::load(vars(&[(name, value)]), None);
        assert!(config.is_ok(), "{name}={value:?}: {config:?}");
    }
    let cloud = vars(&[
        ("DECISION_DEFAULT", "cloud"),
        ("OLLAMA_API_KEY", "ollama-cli-key"),
    ]);
    let config = Config::load(cloud, None).unwrap();
    assert_eq!(config.api_key, "", "Ollama's key is not sent by prv");
}

#[test]
fn an_unreadable_user_file_is_an_error() {
    let dir = TempDir::new();
    std::fs::create_dir(dir.path().join("config.yaml")).unwrap();
    let error = Config::load(|_| None, Some(dir.path())).unwrap_err();
    let path = dir.path().join("config.yaml");
    assert!(
        error.starts_with(&format!("cannot read {}", path.display())),
        "{error}"
    );
}

#[test]
fn invalid_value_in_a_file_is_an_error_naming_its_key() {
    let dir = TempDir::new();
    write_config(&dir, "decision:\n  default: sideways\n");
    assert_eq!(
        Config::load(|_| None, Some(dir.path())).unwrap_err(),
        "decision.default (DECISION_DEFAULT) must be local or cloud, got \"sideways\""
    );
}

#[test]
fn debug_output_hides_the_api_key() {
    let config = Config::from_vars(vars(&[
        ("DECISION_API_KEY", "secret"),
        ("DECISION_DEFAULT", "cloud"),
    ]))
    .unwrap();
    let shown = format!("{config:?}");
    assert!(!shown.contains("secret"), "{shown}");
    assert!(shown.contains("api_key: \"set\""), "{shown}");
    let empty = format!("{:?}", Config::from_vars(|_| None).unwrap());
    assert!(empty.contains("api_key: \"empty\""), "{empty}");
}

#[test]
fn thresholds_default_to_95_and_90_percent() {
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.thresholds, Thresholds::default());
}

#[test]
fn thresholds_are_read_as_percentages() {
    let config = Config::from_vars(vars(&[
        ("NOOP_THRESHOLD", "90"),
        ("WARNING_THRESHOLD", " 80% "),
    ]))
    .unwrap();
    assert_eq!(config.thresholds.noop, 0.9);
    assert_eq!(config.thresholds.warning, 0.8);
}

#[test]
fn thresholds_outside_0_to_100_or_not_plain_numbers_are_errors() {
    for value in ["0", "101", "-1", "high", "NaN", "1e2", "95%%", "%"] {
        let error = Config::from_vars(vars(&[("NOOP_THRESHOLD", value)])).unwrap_err();
        assert_eq!(
            error,
            format!(
                "thresholds.noop (NOOP_THRESHOLD) must be a percentage above 0 and up to 100, \
                 got {value:?}"
            )
        );
    }
}

#[test]
fn thresholds_accept_100_and_values_just_above_0() {
    let config = Config::from_vars(vars(&[
        ("NOOP_THRESHOLD", "100"),
        ("WARNING_THRESHOLD", "0.5"),
    ]))
    .unwrap();
    assert_eq!(config.thresholds.noop, 1.0);
    assert_eq!(config.thresholds.warning, 0.005);
}

#[test]
fn warning_threshold_above_noop_threshold_is_an_error_with_both_values() {
    let error = Config::from_vars(vars(&[("WARNING_THRESHOLD", "96")])).unwrap_err();
    assert_eq!(
        error,
        "thresholds.warning (WARNING_THRESHOLD) at 96% must not be above thresholds.noop \
         (NOOP_THRESHOLD) at 95%"
    );
    let same = Config::from_vars(vars(&[
        ("NOOP_THRESHOLD", "90"),
        ("WARNING_THRESHOLD", "90"),
    ]));
    assert!(same.is_ok(), "equal thresholds turn the warning band off");
}

#[test]
fn a_low_noop_threshold_alone_lowers_the_warning_default() {
    let config = Config::from_vars(vars(&[("NOOP_THRESHOLD", "85")])).unwrap();
    assert_eq!(config.thresholds.noop, 0.85);
    assert_eq!(
        config.thresholds.warning, 0.85,
        "no warning band rather than an error"
    );
    let config = Config::from_vars(vars(&[("NOOP_THRESHOLD", "99")])).unwrap();
    assert_eq!(
        config.thresholds.warning, 0.9,
        "a higher one keeps the default"
    );
}

#[test]
fn percentages_in_messages_are_rounded() {
    assert_eq!(as_percent(0.9), 90.0);
    assert_eq!(as_percent(0.925), 92.5);
}

#[test]
fn a_blank_environment_variable_falls_back_to_the_user_file() {
    let dir = TempDir::new();
    write_config(&dir, "decision:\n  api_key: from-file\n  default: cloud\n");
    let config = Config::load(vars(&[("DECISION_API_KEY", "  ")]), Some(dir.path())).unwrap();
    assert_eq!(config.api_key, "from-file");
}

#[test]
fn debug_output_hides_the_grouping_api_key_too() {
    let config = Config::from_vars(vars(&[
        ("GROUPING_PROVIDER", "openai"),
        ("GROUPING_URL", "http://x"),
        ("GROUPING_MODEL", "m"),
        ("GROUPING_API_KEY", "grouping-secret"),
    ]))
    .unwrap();
    assert!(!format!("{config:?}").contains("grouping-secret"));
}

#[test]
fn workers_timeouts_and_test_folders_default_when_missing() {
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.check_workers, 4);
    assert_eq!(config.check_batch_size, 10);
    assert_eq!(config.check_timeout, Duration::from_secs(180));
    assert_eq!(config.test_folders, TestFolders::default());
}

#[test]
fn test_folders_are_read_as_comma_separated_lists() {
    let config = Config::from_vars(vars(&[
        ("FUNCTIONAL_TEST_FOLDERS", "e2e, acceptance"),
        ("BLACKBOX_TEST_FOLDERS", "black"),
        ("UNIT_TEST_FOLDERS", "unit,specs"),
        ("UNIT_TEST_SUFFIXES", "_check, .unit"),
    ]))
    .unwrap();
    assert_eq!(
        config.test_folders,
        TestFolders {
            functional: strings(&["e2e", "acceptance"]),
            functional_top_level_guess: false,
            blackbox: strings(&["black"]),
            unit: strings(&["unit", "specs"]),
            unit_suffixes: strings(&["_check", ".unit"]),
        }
    );
}

#[test]
fn only_functional_test_folders_turns_off_the_top_level_guess() {
    let config = Config::from_vars(vars(&[("UNIT_TEST_FOLDERS", "unit")])).unwrap();
    assert!(config.test_folders.functional_top_level_guess);
}

#[test]
fn test_folder_lists_without_names_or_with_paths_are_errors() {
    for key in [
        "FUNCTIONAL_TEST_FOLDERS",
        "BLACKBOX_TEST_FOLDERS",
        "UNIT_TEST_FOLDERS",
        "UNIT_TEST_SUFFIXES",
    ] {
        for value in [",", ", ,", "src/e2e"] {
            let error = Config::from_vars(vars(&[(key, value)])).unwrap_err();
            assert_eq!(
                error,
                format!(
                    "{} must be a list of names without /, got {value:?}",
                    setting_name(key)
                )
            );
        }
    }
}
