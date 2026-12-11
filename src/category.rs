#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Category {
    Changes,
    Unit,
    Functional,
    Blackbox,
}

/// Which folders and file names hold each kind of test. Set from the `*_TEST_*` variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFolders {
    pub functional: Vec<String>,
    /// Whether a top-level folder named like `tests` or `e2e-tests` is functional too: the
    /// default, until `FUNCTIONAL_TEST_FOLDERS` lists the folders.
    pub functional_top_level_guess: bool,
    pub blackbox: Vec<String>,
    pub unit: Vec<String>,
    /// Endings of a file name without its extension, like `app.test` or `parser_test`.
    pub unit_suffixes: Vec<String>,
}

impl Default for TestFolders {
    fn default() -> TestFolders {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_string()).collect();
        TestFolders {
            functional: owned(&["integration-test"]),
            functional_top_level_guess: true,
            blackbox: owned(&["blackbox_tests"]),
            unit: owned(&["test", "tests", "__tests__", "spec"]),
            unit_suffixes: owned(&[
                ".test", ".spec", "_test", "_tests", "_spec", "Test", "Tests",
            ]),
        }
    }
}

pub fn categorize(path: &str, test_folders: &TestFolders) -> Category {
    let (folder_path, file_name) = path.rsplit_once('/').unwrap_or(("", path));
    let folders: Vec<&str> = folder_path
        .split('/')
        .filter(|folder| !folder.is_empty())
        .collect();
    let inside_any = |names: &[String]| {
        folders
            .iter()
            .any(|folder| names.iter().any(|name| name == folder))
    };
    if inside_any(&test_folders.functional) {
        Category::Functional
    } else if inside_any(&test_folders.blackbox) || file_name.contains("blackbox") {
        Category::Blackbox
    } else if test_folders.functional_top_level_guess
        && folders.first().is_some_and(|folder| has_test_word(folder))
    {
        Category::Functional
    } else if inside_any(&test_folders.unit)
        || is_unit_test_file(file_name, &test_folders.unit_suffixes)
    {
        Category::Unit
    } else {
        Category::Changes
    }
}

/// True for names like `tests`, `e2e-tests` or `integration_test`, but not `latest`.
fn has_test_word(folder: &str) -> bool {
    folder
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word == "test" || word == "tests")
}

fn is_unit_test_file(file_name: &str, suffixes: &[String]) -> bool {
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    stem == "test"
        || stem == "tests"
        || stem.starts_with("test_")
        || suffixes
            .iter()
            .any(|suffix| stem.ends_with(suffix.as_str()))
}

#[cfg(test)]
mod tests;
