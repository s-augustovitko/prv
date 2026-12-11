use crate::category::TestFolders;
use crate::diff::FileContent;
use crate::github::PullRequest;
use crate::review::ReviewState;
use crate::store::Marks;
use crate::test_support::{file, file_with_hunks, hunk, pull_request};
use crate::verdict::Verdict;

pub(super) const CODE: usize = 0;
pub(super) const UNIT: usize = 1;
pub(super) const FUNCTIONAL: usize = 2;
pub(super) const BLACKBOX: usize = 3;
pub(super) const BINARY: usize = 4;
pub(super) const FORMATTING: usize = 5;

/// One file per tab: `src/a.rs` has a real and a no-op hunk, `src/fmt.rs` only a no-op.
pub(super) fn state() -> ReviewState {
    state_with(|_| {})
}

/// The sample review, with `change` applied to its PR first.
pub(super) fn state_with(change: impl FnOnce(&mut PullRequest)) -> ReviewState {
    let mut pr = pull_request(vec![
        file_with_hunks(
            "src/a.rs",
            vec![
                hunk("@@ -1 +1 @@", &["-a", "+b"]),
                hunk("@@ -9 +9 @@", &["- x", "+x"]),
            ],
        ),
        file_with_hunks("src/a_test.go", vec![hunk("@@ -1 +1 @@", &["+t"])]),
        file_with_hunks("integration-test/x.go", vec![hunk("@@ -1 +1 @@", &["+f"])]),
        file_with_hunks("blackbox_tests/y.sh", vec![hunk("@@ -1 +1 @@", &["+y"])]),
        file("logo.png", FileContent::Binary),
        file_with_hunks("src/fmt.rs", vec![hunk("@@ -1 +1 @@", &["-a ", "+a"])]),
    ]);
    let verdicts = vec![
        vec![Verdict::Real, Verdict::NoOp],
        vec![Verdict::Real],
        vec![Verdict::Checking],
        vec![Verdict::Unchecked("x".to_string())],
        Vec::new(),
        vec![Verdict::NoOp],
    ];
    change(&mut pr);
    ReviewState::new(pr, verdicts, Marks::new(), &TestFolders::default())
}
