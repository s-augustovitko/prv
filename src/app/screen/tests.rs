use super::*;

use crate::app::Loading;

#[test]
fn loading_screens_say_what_they_wait_for() {
    assert_eq!(Loading::PrList.message(), LOADING_PRS);
    assert_eq!(Loading::Pr.message(), FETCHING_PR);
}

#[test]
fn reading_local_changes_has_its_own_message() {
    assert_eq!(Loading::Local.message(), READING_LOCAL_CHANGES);
}
