#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Category {
    Changes,
    Unit,
    Functional,
    Blackbox,
}

const UNIT_FOLDERS: [&str; 4] = ["test", "tests", "__tests__", "spec"];

/// Endings of a file name without its extension, like `app.test` or `parser_test`.
const UNIT_STEM_SUFFIXES: [&str; 7] = [
    ".test", ".spec", "_test", "_tests", "_spec", "Test", "Tests",
];

pub fn categorize(path: &str) -> Category {
    let (folder_path, file_name) = path.rsplit_once('/').unwrap_or(("", path));
    let folders: Vec<&str> = folder_path
        .split('/')
        .filter(|folder| !folder.is_empty())
        .collect();
    if folders.contains(&"integration-test") {
        Category::Functional
    } else if folders.contains(&"blackbox_tests") || file_name.contains("blackbox") {
        Category::Blackbox
    } else if folders.first().is_some_and(|folder| has_test_word(folder)) {
        Category::Functional
    } else if folders.iter().any(|folder| UNIT_FOLDERS.contains(folder))
        || is_unit_test_file(file_name)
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

fn is_unit_test_file(file_name: &str) -> bool {
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    stem == "test"
        || stem == "tests"
        || stem.starts_with("test_")
        || UNIT_STEM_SUFFIXES
            .iter()
            .any(|suffix| stem.ends_with(suffix))
}

#[cfg(test)]
mod tests;
