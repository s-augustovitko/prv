use super::*;
use crate::test_support::{TempDir, vars};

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
    let cloud = Config::from_vars(vars(&[("OLLAMA_DEFAULT", "cloud")])).unwrap();
    assert_eq!(cloud.host, DEFAULT_CLOUD_HOST);
    assert_eq!(config.api_key, "");
    assert_eq!(config.model, DEFAULT_MODEL);
}

#[test]
fn blank_vars_count_as_missing() {
    let config =
        Config::from_vars(vars(&[("OLLAMA_MODEL", "  "), ("OLLAMA_DEFAULT", "")])).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
    assert_eq!(config.provider, Provider::Local);
}

#[test]
fn values_are_trimmed_and_hosts_lose_trailing_slashes() {
    let pairs = [
        ("OLLAMA_LOCAL_HOST", " http://x:1// "),
        ("OLLAMA_CLOUD_HOST", "https://cloud/"),
        ("OLLAMA_API_KEY", " key "),
        ("OLLAMA_MODEL", " m "),
    ];
    let config = Config::from_vars(vars(&pairs)).unwrap();
    assert_eq!(config.host, "http://x:1");
    let cloud = Config::from_vars(vars(
        &[pairs.as_slice(), &[("OLLAMA_DEFAULT", "cloud")]].concat(),
    ))
    .unwrap();
    assert_eq!(cloud.host, "https://cloud");
    assert_eq!(cloud.api_key, "key");
    assert_eq!(config.model, "m");
}

#[test]
fn provider_is_case_insensitive() {
    let cloud = Config::from_vars(vars(&[("OLLAMA_DEFAULT", " Cloud ")])).unwrap();
    let local = Config::from_vars(vars(&[("OLLAMA_DEFAULT", "LOCAL")])).unwrap();
    assert_eq!(cloud.provider, Provider::Cloud);
    assert_eq!(local.provider, Provider::Local);
}

#[test]
fn unknown_provider_is_an_error() {
    let error = Config::from_vars(vars(&[("OLLAMA_DEFAULT", "remote")])).unwrap_err();
    assert_eq!(
        error,
        "OLLAMA_DEFAULT must be local or cloud, got \"remote\""
    );
}

#[test]
fn only_the_cloud_gets_the_api_key() {
    let local = Config::from_vars(vars(&[("OLLAMA_API_KEY", "secret")])).unwrap();
    assert_eq!(local.api_key, "");
    let cloud = Config::from_vars(vars(&[
        ("OLLAMA_API_KEY", "secret"),
        ("OLLAMA_DEFAULT", "cloud"),
    ]))
    .unwrap();
    assert_eq!(cloud.api_key, "secret");
}

#[test]
fn user_env_path_prefers_xdg_config_home_then_needs_a_home() {
    let both = vars(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/me")]);
    assert_eq!(user_env_path(both), Some(PathBuf::from("/xdg/prv/.env")));
    assert_eq!(
        user_env_path(vars(&[("XDG_CONFIG_HOME", ""), ("HOME", "/home/me")])),
        Some(PathBuf::from("/home/me/.config/prv/.env"))
    );
    assert_eq!(user_env_path(vars(&[("HOME", "")])), None);
    assert_eq!(user_env_path(|_| None), None);
}

#[test]
fn env_wins_over_the_user_file() {
    let dir = TempDir::new();
    let user = dir.path().join("user.env");
    std::fs::write(
        &user,
        "OLLAMA_MODEL=user\nOLLAMA_API_KEY=user-key\nOLLAMA_DEFAULT=cloud\n",
    )
    .unwrap();
    let config = Config::load(vars(&[("OLLAMA_MODEL", "env")]), Some(&user)).unwrap();
    assert_eq!(config.model, "env");
    assert_eq!(config.api_key, "user-key");
    assert_eq!(config.provider, Provider::Cloud);
}

#[test]
fn a_missing_or_absent_user_file_is_ignored() {
    let dir = TempDir::new();
    let missing = dir.path().join("missing.env");
    let config = Config::load(|_| None, Some(&missing)).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
    let config = Config::load(|_| None, None).unwrap();
    assert_eq!(config.model, DEFAULT_MODEL);
}

#[test]
fn unreadable_file_is_an_error() {
    let dir = TempDir::new();
    let error = Config::load(|_| None, Some(dir.path())).unwrap_err();
    assert!(
        error.starts_with(&format!("cannot read {}", dir.path().display())),
        "{error}"
    );
}

#[test]
fn unopenable_file_is_an_error() {
    let dir = TempDir::new();
    let not_a_dir = dir.path().join("file");
    std::fs::write(&not_a_dir, "").unwrap();
    let path = not_a_dir.join(".env");
    let error = Config::load(|_| None, Some(&path)).unwrap_err();
    assert!(
        error.starts_with(&format!("cannot read {}", path.display())),
        "{error}"
    );
}

#[test]
fn malformed_file_is_an_error() {
    let dir = TempDir::new();
    let file = dir.path().join(".env");
    std::fs::write(&file, "NOT A VALID LINE\n").unwrap();
    let error = Config::load(|_| None, Some(&file)).unwrap_err();
    assert!(error.starts_with("cannot read"), "{error}");
}

#[test]
fn invalid_value_in_a_file_is_an_error() {
    let dir = TempDir::new();
    let file = dir.path().join(".env");
    std::fs::write(&file, "OLLAMA_DEFAULT=sideways\n").unwrap();
    assert!(Config::load(|_| None, Some(&file)).is_err());
}

#[test]
fn debug_output_hides_the_api_key() {
    let config = Config::from_vars(vars(&[
        ("OLLAMA_API_KEY", "secret"),
        ("OLLAMA_DEFAULT", "cloud"),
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
            format!("NOOP_THRESHOLD must be a percentage above 0 and up to 100, got {value:?}")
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
        "WARNING_THRESHOLD (96%) must not be above NOOP_THRESHOLD (95%)"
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
    let user = dir.path().join("user.env");
    std::fs::write(&user, "OLLAMA_API_KEY=from-file\nOLLAMA_DEFAULT=cloud\n").unwrap();
    let config = Config::load(vars(&[("OLLAMA_API_KEY", "  ")]), Some(&user)).unwrap();
    assert_eq!(config.api_key, "from-file");
}

#[test]
fn grouping_uses_claude_by_default() {
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.grouping, GroupingProvider::Claude);
    let config = Config::from_vars(vars(&[("GROUPING_PROVIDER", "Claude")])).unwrap();
    assert_eq!(config.grouping, GroupingProvider::Claude);
}

#[test]
fn an_openai_grouping_provider_needs_a_url_and_a_model() {
    let config = Config::from_vars(vars(&[
        ("GROUPING_PROVIDER", "OpenAI"),
        ("GROUPING_URL", "http://localhost:11434/v1/"),
        ("GROUPING_MODEL", "llama3"),
    ]))
    .unwrap();
    assert_eq!(
        config.grouping,
        GroupingProvider::OpenAi {
            url: "http://localhost:11434/v1".to_string(),
            api_key: String::new(),
            model: "llama3".to_string(),
        }
    );
    let missing_url = vars(&[("GROUPING_PROVIDER", "openai"), ("GROUPING_MODEL", "m")]);
    assert_eq!(
        Config::from_vars(missing_url).unwrap_err(),
        "GROUPING_URL is required when GROUPING_PROVIDER is openai"
    );
    let missing_model = vars(&[
        ("GROUPING_PROVIDER", "openai"),
        ("GROUPING_URL", "http://x"),
    ]);
    assert_eq!(
        Config::from_vars(missing_model).unwrap_err(),
        "GROUPING_MODEL is required when GROUPING_PROVIDER is openai"
    );
}

#[test]
fn an_unknown_grouping_provider_is_an_error() {
    let error = Config::from_vars(vars(&[("GROUPING_PROVIDER", "gemini")])).unwrap_err();
    assert_eq!(
        error,
        "GROUPING_PROVIDER must be claude or openai, got \"gemini\""
    );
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
fn limits_default_when_missing() {
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.untracked_limits, UntrackedLimits::default());
    assert_eq!(config.prompt_limits, PromptLimits::default());
}

#[test]
fn limits_are_read_from_the_vars() {
    let config = Config::from_vars(vars(&[
        ("MAX_UNTRACKED_LISTED", "2000"),
        ("MAX_UNTRACKED_FILES", " 500 "),
        ("MAX_UNTRACKED_TOTAL_BYTES", "20971520"),
        ("GROUPING_MAX_FILES", "400"),
        ("GROUPING_MAX_CHARS", "800000"),
    ]))
    .unwrap();
    assert_eq!(
        config.untracked_limits,
        UntrackedLimits {
            listed: 2000,
            read_files: 500,
            read_bytes: 20_971_520,
        }
    );
    assert_eq!(
        config.prompt_limits,
        PromptLimits {
            files: 400,
            chars: 800_000,
        }
    );
}

#[test]
fn limits_that_are_not_whole_numbers_above_0_are_errors() {
    let keys = [
        "MAX_UNTRACKED_LISTED",
        "MAX_UNTRACKED_FILES",
        "MAX_UNTRACKED_TOTAL_BYTES",
        "GROUPING_MAX_FILES",
        "GROUPING_MAX_CHARS",
    ];
    for key in keys {
        for value in ["0", "-5", "+5", "1.5", "10k", "99999999999999999999999"] {
            let error = Config::from_vars(vars(&[(key, value)])).unwrap_err();
            assert_eq!(
                error,
                format!("{key} must be a whole number above 0, got {value:?}")
            );
        }
    }
}
