use super::*;

#[test]
fn name_lists_are_trimmed_and_skip_empty_names() {
    assert_eq!(
        name_list("KEY", " e2e ,, integration-test,"),
        Ok(vec!["e2e".to_string(), "integration-test".to_string()])
    );
    assert_eq!(name_list("KEY", "tests"), Ok(vec!["tests".to_string()]));
}

#[test]
fn name_lists_keep_unicode_and_duplicate_names() {
    assert_eq!(
        name_list("KEY", "pruebas,pruebas,テスト"),
        Ok(vec![
            "pruebas".to_string(),
            "pruebas".to_string(),
            "テスト".to_string()
        ])
    );
}

#[test]
fn a_name_list_without_names_or_with_a_path_is_an_error() {
    for text in ["", ",", "a/b", "e2e, src/tests"] {
        assert_eq!(
            name_list("KEY", text),
            Err(format!(
                "KEY must be a comma-separated list of names without /, got {text:?}"
            ))
        );
    }
}
