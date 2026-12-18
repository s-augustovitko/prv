use super::*;
use crate::test_support::hunk;

fn only_file(text: &str) -> FileDiff {
    let mut files = parse_unified_diff(text);
    assert_eq!(files.len(), 1);
    files.remove(0)
}

#[test]
fn hunk_text_is_header_then_lines() {
    let hunk = hunk("@@ -1 +1 @@", &["-a", "+b"]);
    assert_eq!(hunk.text(), "@@ -1 +1 @@\n-a\n+b");
}

#[test]
fn content_without_line_numbers_keeps_context_and_lines() {
    let moved = hunk("@@ -10,2 +20,2 @@ fn main() {", &["-a", "+b"]);
    let original = hunk("@@ -1,2 +1,2 @@ fn main() {", &["-a", "+b"]);
    assert_eq!(moved.content_without_line_numbers(), "fn main() {\n-a\n+b");
    assert_eq!(
        moved.content_without_line_numbers(),
        original.content_without_line_numbers()
    );
}

#[test]
fn content_without_line_numbers_handles_missing_context_and_bad_headers() {
    assert_eq!(
        hunk("@@ -1 +1 @@", &["+x"]).content_without_line_numbers(),
        "\n+x"
    );
    assert_eq!(
        hunk("@@ broken", &["+x"]).content_without_line_numbers(),
        "\n+x"
    );
    assert_eq!(
        hunk("not a header", &[]).content_without_line_numbers(),
        "\n"
    );
}

#[test]
fn line_ranges_cover_the_old_and_new_lines_of_a_hunk() {
    let hunk = hunk("@@ -3,4 +5,2 @@ fn main() {", &[]);
    assert_eq!(hunk.line_ranges(), Some((3..7, 5..7)));
}

#[test]
fn a_range_without_a_count_is_one_line_and_an_empty_range_keeps_its_place() {
    assert_eq!(hunk("@@ -1 +1 @@", &[]).line_ranges(), Some((1..2, 1..2)));
    assert_eq!(
        hunk("@@ -5,0 +6,2 @@", &[]).line_ranges(),
        Some((5..6, 6..8))
    );
    assert_eq!(hunk("@@ -0,0 +1 @@", &[]).line_ranges(), Some((0..1, 1..2)));
}

#[test]
fn bad_headers_have_no_line_ranges() {
    for header in [
        "@@ broken",
        "not a header",
        "@@ -a +1 @@",
        "@@ -1 @@",
        "@@ -1,x +1 @@",
    ] {
        assert_eq!(hunk(header, &[]).line_ranges(), None, "{header}");
    }
}

#[test]
fn line_ranges_that_overflow_have_no_range() {
    let header = format!("@@ -{},2 +1 @@", usize::MAX);
    assert_eq!(hunk(&header, &[]).line_ranges(), None);
}

#[test]
fn empty_input_has_no_files() {
    assert_eq!(parse_unified_diff(""), Vec::new());
    assert_eq!(
        parse_unified_diff("some preamble\nwithout files"),
        Vec::new()
    );
}

#[test]
fn modified_file_has_its_hunks() {
    let file = only_file(
        "diff --git a/src/a.rs b/src/a.rs\n\
         index 1..2 100644\n\
         --- a/src/a.rs\n\
         +++ b/src/a.rs\n\
         @@ -1,2 +1,2 @@\n\
         -old\n\
         +new\n\
         @@ -10 +10 @@ fn x()\n same",
    );
    assert_eq!(file.path, "src/a.rs");
    assert_eq!(file.old_path, None);
    assert_eq!(
        file.content,
        FileContent::Hunks(vec![
            hunk("@@ -1,2 +1,2 @@", &["-old", "+new"]),
            hunk("@@ -10 +10 @@ fn x()", &[" same"]),
        ])
    );
}

#[test]
fn several_files_are_split_and_preamble_is_ignored() {
    let files = parse_unified_diff(
        "preamble\n\
         diff --git a/one b/one\n\
         --- a/one\n\
         +++ b/one\n\
         @@ -1 +1 @@\n\
         +1\n\
         diff --git a/two b/two\n\
         --- a/two\n\
         +++ b/two\n\
         @@ -1 +1 @@\n\
         +2",
    );
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["one", "two"]);
}

#[test]
fn deleted_file_takes_the_old_path() {
    let file = only_file(
        "diff --git a/gone.txt b/gone.txt\n\
         deleted file mode 100644\n\
         --- a/gone.txt\n\
         +++ /dev/null\n\
         @@ -1 +0,0 @@\n\
         -bye",
    );
    assert_eq!(file.path, "gone.txt");
}

#[test]
fn pure_rename_has_both_paths_and_no_text_changes() {
    let file = only_file(
        "diff --git a/old.rs b/new.rs\n\
         similarity index 100%\n\
         rename from old.rs\n\
         rename to new.rs",
    );
    assert_eq!(file.path, "new.rs");
    assert_eq!(file.old_path.as_deref(), Some("old.rs"));
    assert_eq!(file.content, FileContent::NoTextChanges);
}

#[test]
fn binary_file_is_binary() {
    let file = only_file(
        "diff --git a/logo.png b/logo.png\n\
         index 1..2 100644\n\
         Binary files a/logo.png and b/logo.png differ",
    );
    assert_eq!(file.path, "logo.png");
    assert_eq!(file.content, FileContent::Binary);
}

#[test]
fn mode_change_takes_the_path_from_the_git_line() {
    let file = only_file(
        "diff --git a/run.sh b/run.sh\n\
         old mode 100644\n\
         new mode 100755",
    );
    assert_eq!(file.path, "run.sh");
    assert_eq!(file.content, FileContent::NoTextChanges);
}

#[test]
fn quoted_paths_are_unquoted() {
    let file = only_file(
        "diff --git \"a/my file\" \"b/my file\"\n\
         --- \"a/my file\"\t\n\
         +++ \"b/my file\"\t\n\
         @@ -1 +1 @@\n\
         +x",
    );
    assert_eq!(file.path, "my file");
}

#[test]
fn git_line_without_b_side_is_used_whole() {
    assert_eq!(path_from_git_line("diff --git weird"), "weird");
    assert_eq!(path_from_git_line("no prefix b/x"), "x");
}

#[test]
fn parse_hunks_ignores_lines_before_the_first_hunk() {
    let hunks = parse_hunks("junk\n@@ -1 +1 @@\n-a\n+b\n@@ -5 +5 @@\n c");
    assert_eq!(
        hunks,
        vec![
            hunk("@@ -1 +1 @@", &["-a", "+b"]),
            hunk("@@ -5 +5 @@", &[" c"])
        ]
    );
    assert_eq!(parse_hunks(""), Vec::new());
    assert_eq!(parse_hunks("no hunks here"), Vec::new());
}

#[test]
fn line_numbers_follow_removed_added_and_context_lines() {
    let hunk = hunk(
        "@@ -10,3 +20,3 @@ fn x()",
        &[" a", "-b", "+c", "\\ No newline at end of file", " d"],
    );
    let numbers: Vec<_> = (0..5).map(|index| hunk.line_number(index)).collect();
    assert_eq!(
        numbers,
        [
            (Some(10), Some(20)),
            (Some(11), None),
            (None, Some(21)),
            (None, None),
            (Some(12), Some(22)),
        ]
    );
    assert_eq!(hunk.last_line_number(), 22);
}

#[test]
fn line_numbers_work_without_counts_and_for_new_files() {
    assert_eq!(hunk("@@ -5 +7 @@", &["+x"]).line_number(0), (None, Some(7)));
    let new_file = hunk("@@ -0,0 +1,2 @@", &["+a", "+b"]);
    assert_eq!(new_file.line_number(1), (None, Some(2)));
    assert_eq!(new_file.last_line_number(), 2);
}

#[test]
fn malformed_headers_have_no_line_numbers() {
    for header in ["@@ broken", "@@ -x +1 @@", "@@ -1 @@", "not a header"] {
        let hunk = hunk(header, &["+a"]);
        assert_eq!(hunk.line_number(0), (None, None), "{header}");
        assert_eq!(hunk.last_line_number(), 0, "{header}");
    }
}

#[test]
fn line_number_past_the_end_counts_every_line() {
    let hunk = hunk("@@ -1 +1 @@", &[" a"]);
    assert_eq!(hunk.line_number(5), (Some(2), Some(2)));
}

#[test]
fn quoted_paths_have_their_escapes_decoded() {
    let file = only_file(
        "diff --git \"a/caf\\303\\251.txt\" \"b/caf\\303\\251.txt\"\n\
         --- \"a/caf\\303\\251.txt\"\n\
         +++ \"b/caf\\303\\251.txt\"\n\
         @@ -1 +1 @@\n\
         +x",
    );
    assert_eq!(file.path, "café.txt");
}

#[test]
fn unescape_handles_every_escape() {
    assert_eq!(unescape(r#"a\"b\\c\td\ne"#), "a\"b\\c\td\ne");
    assert_eq!(unescape(r"\303\251"), "é");
    assert_eq!(unescape(r"\7x"), "\u{7}x", "short octal");
    assert_eq!(unescape("end\\"), "end\\", "trailing backslash");
    assert_eq!(unescape("plain é"), "plain é");
    assert_eq!(unescape(r"\777"), "\u{FFFD}", "too large for a byte");
}

#[test]
fn expand_tabs_uses_four_spaces() {
    assert_eq!(expand_tabs("a\tb"), "a    b");
}

#[test]
fn files_without_hunks_keep_what_identifies_their_content() {
    let binary = only_file(
        "diff --git a/logo.png b/logo.png\n\
         index 1111111..2222222 100644\n\
         Binary files a/logo.png and b/logo.png differ",
    );
    assert_eq!(
        binary.content_id.as_deref(),
        Some("2222222"),
        "the new blob"
    );
    let mode = only_file("diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755");
    assert_eq!(
        mode.content_id, None,
        "only binary files get an id from `gh pr diff`"
    );
}

#[test]
fn binary_files_with_quoted_names_get_their_real_path() {
    let file = only_file(
        "diff --git \"a/caf\\303\\251.png\" \"b/caf\\303\\251.png\"\n\
         index 1..2 100644\n\
         Binary files \"a/caf\\303\\251.png\" and \"b/caf\\303\\251.png\" differ",
    );
    assert_eq!(file.path, "café.png");
    assert_eq!(
        path_from_git_line("diff --git a/x \"b/caf\\303\\251\""),
        "café"
    );
}

#[test]
fn hunked_files_have_no_content_id() {
    let file = only_file(
        "diff --git a/a.rs b/a.rs\n\
         index 1111111..2222222 100644\n\
         --- a/a.rs\n\
         +++ b/a.rs\n\
         @@ -1 +1 @@\n\
         +x",
    );
    assert_eq!(file.content_id, None, "a rebase would change the blob ids");
}
