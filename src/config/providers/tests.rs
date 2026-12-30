use super::*;
use crate::config::Config;
use crate::config::limits::DEFAULT_TIMEOUT;
use crate::test_support::vars;

#[test]
fn grouping_uses_claude_with_the_grouping_timeout_by_default() {
    let claude = GroupingProvider::Claude {
        timeout: DEFAULT_TIMEOUT,
    };
    let config = Config::from_vars(|_| None).unwrap();
    assert_eq!(config.grouping, claude);
    let config = Config::from_vars(vars(&[("GROUPING_PROVIDER", "Claude")])).unwrap();
    assert_eq!(config.grouping, claude);
    let config = Config::from_vars(vars(&[("GROUPING_TIMEOUT_SECONDS", "30")])).unwrap();
    assert_eq!(
        config.grouping,
        GroupingProvider::Claude {
            timeout: Duration::from_secs(30)
        }
    );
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
        GroupingProvider::OpenAi(OpenAiConfig {
            url: "http://localhost:11434/v1".to_string(),
            api_key: String::new(),
            model: "llama3".to_string(),
            timeout: DEFAULT_TIMEOUT,
        })
    );
    let missing_url = vars(&[("GROUPING_PROVIDER", "openai"), ("GROUPING_MODEL", "m")]);
    assert_eq!(
        Config::from_vars(missing_url).unwrap_err(),
        "grouping.url (GROUPING_URL) is required when grouping.provider (GROUPING_PROVIDER) \
         is openai"
    );
    let missing_model = vars(&[
        ("GROUPING_PROVIDER", "openai"),
        ("GROUPING_URL", "http://x"),
    ]);
    assert_eq!(
        Config::from_vars(missing_model).unwrap_err(),
        "grouping.model (GROUPING_MODEL) is required when grouping.provider \
         (GROUPING_PROVIDER) is openai"
    );
}

#[test]
fn an_unknown_grouping_provider_is_an_error() {
    let error = Config::from_vars(vars(&[("GROUPING_PROVIDER", "gemini")])).unwrap_err();
    assert_eq!(
        error,
        "grouping.provider (GROUPING_PROVIDER) must be claude or openai, got \"gemini\""
    );
}

#[test]
fn checks_use_the_decision_model_by_default() {
    for pairs in [&[][..], &[("CHECK_PROVIDER", "Decision")]] {
        let config = Config::from_vars(vars(pairs)).unwrap();
        assert_eq!(config.check, CheckProvider::Decision, "{pairs:?}");
    }
}

#[test]
fn claude_checks_get_the_check_timeout() {
    let config = Config::from_vars(vars(&[
        ("CHECK_PROVIDER", "claude"),
        ("CHECK_TIMEOUT_SECONDS", "45"),
    ]))
    .unwrap();
    assert_eq!(
        config.check,
        CheckProvider::Claude {
            timeout: Duration::from_secs(45)
        }
    );
}

#[test]
fn an_openai_check_provider_needs_a_url_and_a_model() {
    let config = Config::from_vars(vars(&[
        ("CHECK_PROVIDER", "OpenAI"),
        ("CHECK_URL", "https://openrouter.ai/api/v1/"),
        ("CHECK_MODEL", "deepseek/deepseek-v4"),
        ("CHECK_API_KEY", "check-secret"),
        ("CHECK_TIMEOUT_SECONDS", "60"),
    ]))
    .unwrap();
    assert_eq!(
        config.check,
        CheckProvider::OpenAi(OpenAiConfig {
            url: "https://openrouter.ai/api/v1".to_string(),
            api_key: "check-secret".to_string(),
            model: "deepseek/deepseek-v4".to_string(),
            timeout: Duration::from_secs(60),
        })
    );
    assert!(!format!("{config:?}").contains("check-secret"));
    let missing_url = vars(&[("CHECK_PROVIDER", "openai"), ("CHECK_MODEL", "m")]);
    assert_eq!(
        Config::from_vars(missing_url).unwrap_err(),
        "check.url (CHECK_URL) is required when check.provider (CHECK_PROVIDER) is openai"
    );
    let missing_model = vars(&[("CHECK_PROVIDER", "openai"), ("CHECK_URL", "http://x")]);
    assert_eq!(
        Config::from_vars(missing_model).unwrap_err(),
        "check.model (CHECK_MODEL) is required when check.provider (CHECK_PROVIDER) is openai"
    );
}

#[test]
fn an_unknown_check_provider_is_an_error() {
    for value in ["clef", "ollama", "gemini"] {
        let error = Config::from_vars(vars(&[("CHECK_PROVIDER", value)])).unwrap_err();
        assert_eq!(
            error,
            format!(
                "check.provider (CHECK_PROVIDER) must be decision, openai or claude, got {value:?}"
            )
        );
    }
}

#[test]
fn check_and_grouping_providers_are_chosen_on_their_own() {
    let config = Config::from_vars(vars(&[
        ("CHECK_PROVIDER", "claude"),
        ("GROUPING_PROVIDER", "openai"),
        ("GROUPING_URL", "http://x"),
        ("GROUPING_MODEL", "m"),
    ]))
    .unwrap();
    assert!(matches!(config.check, CheckProvider::Claude { .. }));
    assert!(matches!(config.grouping, GroupingProvider::OpenAi(_)));
}

#[test]
fn the_openai_grouping_provider_gets_the_grouping_timeout() {
    let config = Config::from_vars(vars(&[
        ("GROUPING_PROVIDER", "openai"),
        ("GROUPING_URL", "http://x/v1"),
        ("GROUPING_MODEL", "m"),
        ("GROUPING_TIMEOUT_SECONDS", "30"),
    ]))
    .unwrap();
    let GroupingProvider::OpenAi(openai) = config.grouping else {
        panic!("not openai: {:?}", config.grouping);
    };
    assert_eq!(openai.timeout, Duration::from_secs(30));
}
