use crate::test_support::TempDir;

/// The path of `dir` as the repository root git would print.
pub(super) fn root_of(dir: &TempDir) -> String {
    dir.path().to_str().unwrap().to_string()
}
