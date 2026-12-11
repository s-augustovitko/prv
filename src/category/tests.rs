use super::*;
use crate::test_support::strings;

fn category_of(path: &str) -> Category {
    categorize(path, &TestFolders::default())
}

#[test]
fn plain_source_files_are_changes() {
    assert_eq!(category_of("src/main.go"), Category::Changes);
    assert_eq!(category_of("README.md"), Category::Changes);
    assert_eq!(category_of("Makefile"), Category::Changes);
    assert_eq!(category_of(""), Category::Changes);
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
        assert_eq!(category_of(path), Category::Unit, "{path}");
    }
}

#[test]
fn rust_test_helpers_are_unit() {
    assert_eq!(category_of("src/test_support.rs"), Category::Unit);
    assert_eq!(category_of("src/app/test_helpers.rs"), Category::Unit);
}

#[test]
fn file_in_a_nested_test_folder_is_unit() {
    assert_eq!(category_of("src/tests/parser.rs"), Category::Unit);
    assert_eq!(category_of("web/src/__tests__/app.js"), Category::Unit);
    assert_eq!(category_of("lib/spec/helper.rb"), Category::Unit);
    assert_eq!(category_of("pkg/test/fixture.json"), Category::Unit);
}

#[test]
fn unit_name_is_matched_on_the_file_name_only() {
    assert_eq!(category_of("src/dir_test.go/main.go"), Category::Changes);
    assert_eq!(category_of("src/testing/main.go"), Category::Changes);
}

#[test]
fn unit_suffix_must_end_the_name_before_its_extension() {
    assert_eq!(category_of("app.test.ts.snap"), Category::Changes);
    assert_eq!(category_of("src/contest.rs"), Category::Changes);
    assert_eq!(category_of("src/latest.rs"), Category::Changes);
    assert_eq!(category_of("src/testing.rs"), Category::Changes);
    assert_eq!(category_of(".test"), Category::Changes);
}

#[test]
fn integration_test_directory_is_functional() {
    assert_eq!(
        category_of("integration-test/api_test.go"),
        Category::Functional
    );
    assert_eq!(
        category_of("a/integration-test/b/c.go"),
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
        assert_eq!(category_of(path), Category::Functional, "{path}");
    }
}

#[test]
fn top_level_folder_must_contain_test_as_a_whole_word() {
    assert_eq!(category_of("latest/a.go"), Category::Changes);
    assert_eq!(category_of("attestation/a.go"), Category::Changes);
    assert_eq!(category_of("testdata/a.go"), Category::Changes);
}

#[test]
fn top_level_test_file_is_unit_not_functional() {
    assert_eq!(category_of("tests.rs"), Category::Unit);
    assert_eq!(category_of("main_test.go"), Category::Unit);
}

#[test]
fn blackbox_directory_must_match_exactly() {
    assert_eq!(category_of("a/blackbox_tests_old/b.go"), Category::Changes);
}

#[test]
fn blackbox_directory_or_file_name_is_blackbox() {
    assert_eq!(category_of("blackbox_tests/run.sh"), Category::Blackbox);
    assert_eq!(category_of("a/blackbox_tests/run.sh"), Category::Blackbox);
    assert_eq!(
        category_of("scripts/blackbox_runner.go"),
        Category::Blackbox
    );
}

#[test]
fn functional_wins_over_blackbox_and_unit() {
    assert_eq!(
        category_of("integration-test/blackbox_test.go"),
        Category::Functional
    );
}

#[test]
fn blackbox_wins_over_top_level_test_folder_and_unit() {
    assert_eq!(category_of("blackbox_tests/a_test.go"), Category::Blackbox);
    assert_eq!(category_of("tests/blackbox_login.rs"), Category::Blackbox);
}

#[test]
fn top_level_test_folder_wins_over_unit() {
    assert_eq!(category_of("tests/parser_test.rs"), Category::Functional);
}

#[test]
fn listed_functional_folders_replace_the_default_rules() {
    let test_folders = TestFolders {
        functional: strings(&["e2e"]),
        functional_top_level_guess: false,
        ..TestFolders::default()
    };
    assert_eq!(
        categorize("web/e2e/login.ts", &test_folders),
        Category::Functional
    );
    assert_eq!(
        categorize("integration-test/x.go", &test_folders),
        Category::Changes,
        "integration-test is no longer listed"
    );
    assert_eq!(
        categorize("tests/parser.py", &test_folders),
        Category::Unit,
        "a top-level tests folder is unit without the guess"
    );
    assert_eq!(categorize("e2e.rs", &test_folders), Category::Changes);
}

#[test]
fn listed_blackbox_and_unit_folders_and_suffixes_are_used() {
    let test_folders = TestFolders {
        blackbox: strings(&["black"]),
        unit: strings(&["unit"]),
        unit_suffixes: strings(&["_check"]),
        ..TestFolders::default()
    };
    assert_eq!(
        categorize("src/black/run.sh", &test_folders),
        Category::Blackbox
    );
    assert_eq!(
        categorize("src/blackbox_tests/y.sh", &test_folders),
        Category::Changes,
        "blackbox_tests is no longer listed"
    );
    assert_eq!(
        categorize("src/run_blackbox.sh", &test_folders),
        Category::Blackbox
    );
    assert_eq!(categorize("src/unit/a.rs", &test_folders), Category::Unit);
    assert_eq!(
        categorize("src/spec/a.rb", &test_folders),
        Category::Changes
    );
    assert_eq!(
        categorize("src/parser_check.go", &test_folders),
        Category::Unit
    );
    assert_eq!(
        categorize("src/parser_test.go", &test_folders),
        Category::Changes
    );
}

#[test]
fn folder_names_match_whole_folders_only() {
    let test_folders = TestFolders {
        functional: strings(&["e2e"]),
        functional_top_level_guess: false,
        ..TestFolders::default()
    };
    assert_eq!(
        categorize("web/e2e-old/a.ts", &test_folders),
        Category::Changes
    );
    assert_eq!(categorize("web/E2E/a.ts", &test_folders), Category::Changes);
}
