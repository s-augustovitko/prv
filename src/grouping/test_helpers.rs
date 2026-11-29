/// `(path, text)` pairs, the way the grouping functions take files.
pub(super) fn files(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
        .collect()
}
