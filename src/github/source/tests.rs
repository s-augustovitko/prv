use super::*;
use crate::test_support::pr_ref;

#[test]
fn pr_ref_has_a_key_and_url() {
    assert_eq!(pr_ref().key(), "owner/repo#7");
    assert_eq!(pr_ref().url(), "https://github.com/owner/repo/pull/7");
}

#[test]
fn sources_have_a_key_a_label_and_a_way_back() {
    let pr = Source::Pr(pr_ref());
    assert_eq!(pr.key(), "owner/repo#7");
    assert_eq!(pr.label(), "owner/repo #7");
    assert_eq!(pr.arg(), PrArg::Url(pr_ref()));
    let local = Source::Local("/home/me/prv".to_string());
    assert_eq!(local.key(), "local:/home/me/prv");
    assert_eq!(local.label(), "/home/me/prv");
    assert_eq!(local.arg(), PrArg::Local);
}

#[test]
fn only_local_changes_are_local() {
    assert!(Source::Local("/repo".to_string()).is_local());
    assert!(!Source::Pr(pr_ref()).is_local());
}
