const FILE_START: &str = "diff --git ";
const HUNK_START: &str = "@@";
const TAB_SPACES: &str = "    ";

/// `line` with tabs shown as spaces, the way the diff panel draws it.
pub fn expand_tabs(line: &str) -> String {
    line.replace('\t', TAB_SPACES)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hunk {
    pub header: String,
    pub lines: Vec<String>,
}

impl Hunk {
    pub fn text(&self) -> String {
        format!("{}\n{}", self.header, self.lines.join("\n"))
    }

    /// Hunk text without the `-a,b +c,d` ranges, so a hunk that only moved
    /// compares equal to its old self.
    pub fn content_without_line_numbers(&self) -> String {
        let context = self
            .header
            .strip_prefix(HUNK_START)
            .and_then(|rest| rest.split_once(HUNK_START))
            .map_or("", |(_, context)| context.trim());
        format!("{context}\n{}", self.lines.join("\n"))
    }

    /// Old and new line number of `lines[index]`: a removed line only has an old one, an added
    /// line only a new one. Both are `None` when the header has no line ranges.
    pub fn line_number(&self, index: usize) -> (Option<usize>, Option<usize>) {
        let Some((mut old, mut new)) = self.first_line_numbers() else {
            return (None, None);
        };
        for line in self.lines.iter().take(index) {
            match line.chars().next() {
                Some('-') => old += 1,
                Some('+') => new += 1,
                Some('\\') => {}
                _ => {
                    old += 1;
                    new += 1;
                }
            }
        }
        match self.lines.get(index).and_then(|line| line.chars().next()) {
            Some('-') => (Some(old), None),
            Some('+') => (None, Some(new)),
            Some('\\') => (None, None),
            _ => (Some(old), Some(new)),
        }
    }

    /// The largest line number this hunk shows, to size the line number column.
    pub fn last_line_number(&self) -> usize {
        let Some((old, new)) = self.first_line_numbers() else {
            return 0;
        };
        let lines_without = |sign: char| {
            self.lines
                .iter()
                .filter(|line| !line.starts_with(sign) && !line.starts_with('\\'))
                .count()
        };
        (old + lines_without('+'))
            .max(new + lines_without('-'))
            .saturating_sub(1)
    }

    /// `a` and `c` from a `@@ -a,b +c,d @@` header.
    fn first_line_numbers(&self) -> Option<(usize, usize)> {
        let mut ranges = self.header.strip_prefix(HUNK_START)?.split_whitespace();
        let start = |range: Option<&str>, sign: char| -> Option<usize> {
            range?.strip_prefix(sign)?.split(',').next()?.parse().ok()
        };
        Some((start(ranges.next(), '-')?, start(ranges.next(), '+')?))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FileContent {
    Hunks(Vec<Hunk>),
    Binary,
    NoTextChanges,
    TooLarge,
    /// An untracked file left unread: over the limits on how much local mode reads, or unreadable.
    NotRead,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub content: FileContent,
    /// What identifies the new content of a binary or too large file: its new blob id, from git's
    /// `index` line, the files API `sha` or `git hash-object` for an untracked file, cut to
    /// `BLOB_ID_LENGTH`. Marks use it to notice that such a file changed.
    pub content_id: Option<String>,
}

/// Parses the output of `gh pr diff` or `git diff`.
pub fn parse_unified_diff(text: &str) -> Vec<FileDiff> {
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.starts_with(FILE_START) {
            blocks.push(Vec::new());
        }
        if let Some(block) = blocks.last_mut() {
            block.push(line);
        }
    }
    blocks.iter().map(|block| parse_file_block(block)).collect()
}

/// Parses a bare patch (hunks only), like the `patch` field of GitHub's files API.
pub fn parse_hunks(patch: &str) -> Vec<Hunk> {
    hunks_from_lines(patch.lines())
}

fn hunks_from_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in lines {
        if line.starts_with(HUNK_START) {
            hunks.push(Hunk {
                header: line.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.lines.push(line.to_string());
        }
    }
    hunks
}

fn parse_file_block(block: &[&str]) -> FileDiff {
    let body_start = block
        .iter()
        .position(|line| line.starts_with(HUNK_START))
        .unwrap_or(block.len());
    let (header, body) = block.split_at(body_start);
    let header_value = |prefix: &str| {
        header
            .iter()
            .find_map(|line| line.strip_prefix(prefix))
            .map(unquote)
    };

    let old_path = header_value("rename from ");

    let path = header_value("+++ ")
        .and_then(|p| p.strip_prefix("b/").map(str::to_string))
        .or_else(|| header_value("--- ").and_then(|p| p.strip_prefix("a/").map(str::to_string)))
        .or_else(|| header_value("rename to "))
        .unwrap_or_else(|| path_from_git_line(header[0]));

    let hunks = hunks_from_lines(body.iter().copied());
    let content = if !hunks.is_empty() {
        FileContent::Hunks(hunks)
    } else if header.iter().any(|line| line.starts_with("Binary files ")) {
        FileContent::Binary
    } else {
        FileContent::NoTextChanges
    };
    // Only a binary file is told apart by its blob id: a hunked file is told apart by its hunks
    // (blob ids change on every rebase), and a rename by its paths. A mode change has no id
    // either, so changing a file's mode again does not clear its mark.
    let content_id = match content {
        FileContent::Binary => header_value("index ").and_then(|index| new_blob_id(&index)),
        _ => None,
    };
    FileDiff {
        path,
        old_path,
        content,
        content_id,
    }
}

/// Characters of a git blob id kept to identify a file's content: `gh pr diff` shows ids
/// abbreviated to at least this many, the files API in full.
pub const BLOB_ID_LENGTH: usize = 7;

/// The new blob id of an `index <old>..<new> <mode>` value, cut to `BLOB_ID_LENGTH`.
fn new_blob_id(index: &str) -> Option<String> {
    let (_, new) = index.split_once("..")?;
    let new = new.split_whitespace().next()?;
    Some(new.chars().take(BLOB_ID_LENGTH).collect())
}

/// Takes the `b/` side of `diff --git a/<old> b/<new>`; git quotes a side whose path has
/// special characters, like `"b/caf\\303\\251.png"`.
fn path_from_git_line(line: &str) -> String {
    let paths = line.strip_prefix(FILE_START).unwrap_or(line);
    if let Some(quoted) = paths.strip_suffix('"')
        && let Some((_, new)) = quoted.rsplit_once(" \"b/")
    {
        return unescape(new);
    }
    paths
        .rsplit_once(" b/")
        .map_or(paths, |(_, new)| new)
        .to_string()
}

/// A path as git prints it: quoted paths have C-style escapes, like `"caf\\303\\251.txt"`.
fn unquote(value: &str) -> String {
    let value = value.trim_end_matches('\t');
    match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        Some(quoted) => unescape(quoted),
        None => value.to_string(),
    }
}

/// Decodes git's escapes: `\\n`, `\\t`, `\\"`, `\\\\` and octal bytes like `\\303`.
fn unescape(quoted: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = quoted.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        match chars.next() {
            Some('n') => bytes.push(b'\n'),
            Some('t') => bytes.push(b'\t'),
            Some(digit @ '0'..='7') => {
                let mut octal = digit.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    if let Some(next) = chars.peek().and_then(|c| c.to_digit(8)) {
                        octal = octal * 8 + next;
                        chars.next();
                    }
                }
                bytes.push(u8::try_from(octal).unwrap_or(u8::MAX));
            }
            Some(other) => {
                let mut buffer = [0; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buffer).as_bytes());
            }
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests;
