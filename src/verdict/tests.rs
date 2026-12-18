use super::*;

fn verdict(p: f64) -> Verdict {
    verdict_from_probability(p, Thresholds::default())
}

#[test]
fn default_thresholds_are_95_and_90_percent() {
    let thresholds = Thresholds::default();
    assert_eq!((thresholds.noop, thresholds.warning), (0.95, 0.90));
}

#[test]
fn probability_at_or_above_noop_threshold_is_noop() {
    for probability in [0.95, 1.0] {
        assert_eq!(verdict(probability), Verdict::NoOp, "{probability}");
    }
}

#[test]
fn probability_between_thresholds_is_noop_with_warning() {
    for probability in [0.90, 0.949] {
        assert_eq!(
            verdict(probability),
            Verdict::NoOpWithWarning,
            "{probability}"
        );
    }
}

#[test]
fn probability_below_warning_threshold_is_real() {
    for probability in [0.899, 0.0] {
        assert_eq!(verdict(probability), Verdict::Real, "{probability}");
    }
}

#[test]
fn custom_thresholds_move_the_bands() {
    let thresholds = Thresholds {
        noop: 0.90,
        warning: 0.80,
    };
    assert_eq!(verdict_from_probability(0.91, thresholds), Verdict::NoOp);
    assert_eq!(
        verdict_from_probability(0.85, thresholds),
        Verdict::NoOpWithWarning
    );
    assert_eq!(verdict_from_probability(0.79, thresholds), Verdict::Real);
    let no_warning_band = Thresholds {
        noop: 0.90,
        warning: 0.90,
    };
    assert_eq!(
        verdict_from_probability(0.89, no_warning_band),
        Verdict::Real
    );
}

#[test]
fn probability_outside_zero_to_one_is_unchecked() {
    for p in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
        assert!(matches!(verdict(p), Verdict::Unchecked(_)), "{p}");
    }
    assert_eq!(
        verdict(2.0),
        Verdict::Unchecked("invalid no-op probability: 2".to_string())
    );
}

#[test]
fn only_sure_noops_go_to_the_noops_tab() {
    for (verdict, want) in [
        (Verdict::NoOp, true),
        (Verdict::NoOpWithWarning, false),
        (Verdict::Real, false),
        (Verdict::Checking, false),
        (Verdict::Unchecked(String::new()), false),
    ] {
        assert_eq!(verdict.is_noop(), want, "{verdict:?}");
    }
}

#[test]
fn warned_unchecked_and_checking_verdicts_have_a_marker() {
    for (verdict, want) in [
        (Verdict::NoOpWithWarning, true),
        (Verdict::Unchecked(String::new()), true),
        (Verdict::Checking, true),
        (Verdict::NoOp, false),
        (Verdict::Real, false),
    ] {
        assert_eq!(verdict.has_marker(), want, "{verdict:?}");
    }
}
