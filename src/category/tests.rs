use super::*;

#[test]
fn plain_source_files_are_changes() {
    assert_eq!(categorize("src/main.go"), Category::Changes);
    assert_eq!(categorize("README.md"), Category::Changes);
    assert_eq!(categorize("Makefile"), Category::Changes);
    assert_eq!(categorize(""), Category::Changes);
}

#[test]
fn test_file_names_in_any_language_are_unit() {
    for path in [
        "pkg/parser_test.go",
        "web/app.spec.ts",
        "web/app.test.jsx",
        "web/app.test.mjs",
        "web/Button.spec.vue",
        "src/app/tests.rs",
        "src/app/test.rs",
        "src/lexer_test.rs",
        "src/lexer_tests.rs",
        "lib/test_parser.py",
        "lib/parser_test.py",
        "lib/user_spec.rb",
        "src/main/java/ParserTest.java",
        "src/Parser.Tests/ParserTests.cs",
    ] {
        assert_eq!(categorize(path), Category::Unit, "{path}");
    }
}

#[test]
fn rust_test_helpers_are_unit() {
    assert_eq!(categorize("src/test_support.rs"), Category::Unit);
    assert_eq!(categorize("src/app/test_helpers.rs"), Category::Unit);
}

#[test]
fn file_in_a_nested_test_folder_is_unit() {
    assert_eq!(categorize("src/tests/parser.rs"), Category::Unit);
    assert_eq!(categorize("web/src/__tests__/app.js"), Category::Unit);
    assert_eq!(categorize("lib/spec/helper.rb"), Category::Unit);
    assert_eq!(categorize("pkg/test/fixture.json"), Category::Unit);
}

#[test]
fn unit_name_is_matched_on_the_file_name_only() {
    assert_eq!(categorize("src/dir_test.go/main.go"), Category::Changes);
    assert_eq!(categorize("src/testing/main.go"), Category::Changes);
}

#[test]
fn unit_suffix_must_end_the_name_before_its_extension() {
    assert_eq!(categorize("app.test.ts.snap"), Category::Changes);
    assert_eq!(categorize("src/contest.rs"), Category::Changes);
    assert_eq!(categorize("src/latest.rs"), Category::Changes);
    assert_eq!(categorize("src/testing.rs"), Category::Changes);
    assert_eq!(categorize(".test"), Category::Changes);
}

#[test]
fn integration_test_directory_is_functional() {
    assert_eq!(
        categorize("integration-test/api_test.go"),
        Category::Functional
    );
    assert_eq!(
        categorize("a/integration-test/b/c.go"),
        Category::Functional
    );
}

#[test]
fn top_level_folder_named_with_test_is_functional() {
    for path in [
        "tests/cli.rs",
        "tests/common/mod.rs",
        "test/app.js",
        "e2e-tests/login.ts",
        "api_test/run.go",
        "my-integration-test/a.go",
        "Smoke.Tests/a.cs",
        "TESTS/a.py",
    ] {
        assert_eq!(categorize(path), Category::Functional, "{path}");
    }
}

#[test]
fn top_level_folder_must_contain_test_as_a_whole_word() {
    assert_eq!(categorize("latest/a.go"), Category::Changes);
    assert_eq!(categorize("attestation/a.go"), Category::Changes);
    assert_eq!(categorize("testdata/a.go"), Category::Changes);
}

#[test]
fn top_level_test_file_is_unit_not_functional() {
    assert_eq!(categorize("tests.rs"), Category::Unit);
    assert_eq!(categorize("main_test.go"), Category::Unit);
}

#[test]
fn blackbox_directory_must_match_exactly() {
    assert_eq!(categorize("a/blackbox_tests_old/b.go"), Category::Changes);
}

#[test]
fn blackbox_directory_or_file_name_is_blackbox() {
    assert_eq!(categorize("blackbox_tests/run.sh"), Category::Blackbox);
    assert_eq!(categorize("a/blackbox_tests/run.sh"), Category::Blackbox);
    assert_eq!(categorize("scripts/blackbox_runner.go"), Category::Blackbox);
}

#[test]
fn functional_wins_over_blackbox_and_unit() {
    assert_eq!(
        categorize("integration-test/blackbox_test.go"),
        Category::Functional
    );
}

#[test]
fn blackbox_wins_over_top_level_test_folder_and_unit() {
    assert_eq!(categorize("blackbox_tests/a_test.go"), Category::Blackbox);
    assert_eq!(categorize("tests/blackbox_login.rs"), Category::Blackbox);
}

#[test]
fn top_level_test_folder_wins_over_unit() {
    assert_eq!(categorize("tests/parser_test.rs"), Category::Functional);
}
