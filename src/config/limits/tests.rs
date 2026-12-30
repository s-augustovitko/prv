use super::*;
use crate::config::Config;
use crate::test_support::vars;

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
        "CHECK_WORKERS",
        "CHECK_BATCH_SIZE",
        "CHECK_TIMEOUT_SECONDS",
        "GROUPING_TIMEOUT_SECONDS",
    ];
    for key in keys {
        for value in ["0", "-5", "+5", "1.5", "10k", "99999999999999999999999"] {
            let error = Config::from_vars(vars(&[(key, value)])).unwrap_err();
            assert_eq!(
                error,
                format!(
                    "{} must be a whole number above 0, got {value:?}",
                    setting_name(key)
                )
            );
        }
    }
}

#[test]
fn workers_and_timeouts_are_read_from_the_vars() {
    let config = Config::from_vars(vars(&[
        ("CHECK_WORKERS", "1"),
        ("CHECK_BATCH_SIZE", "1"),
        ("CHECK_TIMEOUT_SECONDS", " 600 "),
    ]))
    .unwrap();
    assert_eq!(config.check_workers, 1);
    assert_eq!(config.check_batch_size, 1);
    assert_eq!(config.check_timeout, Duration::from_secs(600));
}

#[test]
fn timeouts_over_a_day_are_errors() {
    for key in ["CHECK_TIMEOUT_SECONDS", "GROUPING_TIMEOUT_SECONDS"] {
        for value in ["86401", "18446744073709551615"] {
            let error = Config::from_vars(vars(&[(key, value)])).unwrap_err();
            assert_eq!(
                error,
                format!(
                    "{} must be at most 86400 seconds (a day), got {value:?}",
                    setting_name(key)
                )
            );
        }
        assert!(Config::from_vars(vars(&[(key, "86400")])).is_ok(), "{key}");
    }
}
