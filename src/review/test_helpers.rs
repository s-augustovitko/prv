use std::collections::{HashMap, HashSet};

use crate::category::TestFolders;
use crate::diff::{FileContent, StagedSplit};
use crate::github::PullRequest;
use crate::review::ReviewState;
use crate::review::diff_layout::Stage;
use crate::store::Marks;
use crate::test_support::{file, file_with_hunks, hunk, pull_request, string_set};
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

/// The sample review as local changes with nothing staged, with `change` applied to its PR first.
pub(super) fn local_state_with(change: impl FnOnce(&mut PullRequest)) -> ReviewState {
    state_with(|pr| {
        pr.staged = Some(HashSet::new());
        change(pr);
    })
}

/// The sample local changes with `src/a.rs` partly staged as `split`, and selected.
pub(super) fn split_state(split: StagedSplit) -> ReviewState {
    let mut state = local_state_with(|pr| {
        pr.partly_staged = string_set(&["src/a.rs"]);
        pr.split_hunks = HashMap::from([("src/a.rs".to_string(), split)]);
    });
    state.selected = 2;
    state
}

/// The sample local changes with `src/a.rs` partly staged: one hunk staged, two unstaged.
pub(super) fn partly_staged_state() -> ReviewState {
    split_state(StagedSplit {
        staged: vec![hunk("@@ -1 +1 @@", &["-a", "+b"])],
        unstaged: vec![
            hunk("@@ -9 +9 @@", &["- x", "+x"]),
            hunk("@@ -20 +20 @@", &["+found"]),
        ],
    })
}

/// The stage and the files of every box of the diff.
pub(super) fn boxes(state: &ReviewState) -> Vec<(Option<Stage>, Vec<usize>)> {
    state
        .diff_panes()
        .into_iter()
        .map(|pane| (pane.stage, pane.files))
        .collect()
}
