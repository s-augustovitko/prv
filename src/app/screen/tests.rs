use super::*;

use crate::app::screen::Loading;

#[test]
fn loading_screens_say_what_they_wait_for() {
    let cases = [
        (Loading::PrList, LOADING_PRS),
        (Loading::Pr, FETCHING_PR),
        (Loading::Local, READING_LOCAL_CHANGES),
    ];
    for (loading, want) in cases {
        assert_eq!(loading.message(), want, "{loading:?}");
    }
}
