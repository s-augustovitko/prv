use crate::diff::{BLOB_ID_LENGTH, FileContent, FileDiff, parse_hunks, parse_unified_diff};
use crate::runner::CommandRunner;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct PrRef {
    pub repo: String,
    pub number: u64,
}

impl PrRef {
    pub fn key(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }

    pub fn url(&self) -> String {
        format!("https://github.com/{}/pull/{}", self.repo, self.number)
    }
}

/// What to review, from the command line or the PR list.
#[derive(Clone, Debug, PartialEq)]
pub enum PrArg {
    Url(PrRef),
    Number(u64),
    /// The uncommitted changes of the repository in the current directory (`prv .`).
    Local,
}

/// What a review shows: a GitHub PR, or the uncommitted changes of a local repository.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Pr(PrRef),
    /// The repository's top-level folder.
    Local(String),
}

impl Source {
    /// Identifies the review in saved marks and groups.
    pub fn key(&self) -> String {
        match self {
            Source::Pr(pr) => pr.key(),
            Source::Local(root) => format!("local:{root}"),
        }
    }

    /// How to load the review again.
    pub fn arg(&self) -> PrArg {
        match self {
            Source::Pr(pr) => PrArg::Url(pr.clone()),
            Source::Local(_) => PrArg::Local,
        }
    }

    /// Shown in the header, like "owner/repo #7".
    pub fn label(&self) -> String {
        match self {
            Source::Pr(pr) => format!("{} #{}", pr.repo, pr.number),
            Source::Local(root) => root.clone(),
        }
    }
}

const GITHUB_PREFIX: &str = "https://github.com/";
/// Most PRs one `gh search prs` returns.
pub const SEARCH_LIMIT: usize = 100;

pub fn parse_pr_arg(arg: &str) -> Result<PrArg, String> {
    let arg = arg.trim();
    if arg == "." {
        return Ok(PrArg::Local);
    }
    if arg.starts_with(GITHUB_PREFIX) {
        return parse_pr_url(arg).map(PrArg::Url);
    }
    match arg.parse::<u64>() {
        Ok(number) if number > 0 => Ok(PrArg::Number(number)),
        _ => Err(format!("`{arg}` is not a PR number or GitHub PR URL")),
    }
}

fn parse_pr_url(url: &str) -> Result<PrRef, String> {
    let url = url.split(['#', '?']).next().unwrap_or(url);
    let invalid = || format!("`{url}` is not a GitHub PR URL");
    let path = url.strip_prefix(GITHUB_PREFIX).ok_or_else(invalid)?;
    let mut parts = path.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(name), Some("pull"), Some(number))
            if !owner.is_empty() && !name.is_empty() =>
        {
            match number.parse::<u64>() {
                Ok(number) if number > 0 => Ok(PrRef {
                    repo: format!("{owner}/{name}"),
                    number,
                }),
                _ => Err(invalid()),
            }
        }
        _ => Err(invalid()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrSummary {
    pub pr: PrRef,
    pub title: String,
    pub author: String,
}

impl PrSummary {
    /// One line for the PR list, also the text its filter searches.
    pub fn label(&self) -> String {
        format!(
            "{} #{}  {}  ({})",
            self.pr.repo, self.pr.number, self.title, self.author
        )
    }
}

/// Your PRs, plus the error of a search that failed while the other one worked.
#[derive(Clone, Debug, PartialEq)]
pub struct PrListing {
    pub prs: Vec<PrSummary>,
    pub failed_search: Option<String>,
    /// A search returned `SEARCH_LIMIT` PRs, so there may be more.
    pub limit_reached: bool,
}

#[derive(Clone, Debug)]
pub struct PullRequest {
    pub source: Source,
    pub title: String,
    pub files: Vec<FileDiff>,
    /// Something to tell the reviewer when the review opens.
    pub notice: Option<String>,
}

#[derive(Deserialize)]
struct SearchItem {
    title: String,
    url: String,
    author: Author,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

#[derive(Deserialize)]
struct PrMetadata {
    title: String,
    url: String,
}

#[derive(Deserialize)]
struct ChangedFile {
    filename: String,
    previous_filename: Option<String>,
    patch: Option<String>,
    sha: Option<String>,
    /// Lines added plus removed.
    #[serde(default)]
    changes: u64,
    /// Like `added`, `modified` or `renamed`.
    #[serde(default)]
    status: String,
}

fn gh(runner: &dyn CommandRunner, args: &[&str]) -> Result<String, String> {
    runner.run("gh", args, None)
}

fn search_prs(runner: &dyn CommandRunner, filter: &str) -> Result<Vec<PrSummary>, String> {
    let output = gh(
        runner,
        &[
            "search",
            "prs",
            filter,
            "--state=open",
            "--json",
            "title,url,author",
            "--limit",
            &SEARCH_LIMIT.to_string(),
        ],
    )?;
    let items: Vec<SearchItem> = serde_json::from_str(&output)
        .map_err(|e| format!("unexpected `gh search prs` output: {e}"))?;
    items
        .into_iter()
        .map(|item| {
            Ok(PrSummary {
                pr: parse_pr_url(&item.url)?,
                title: item.title,
                author: item.author.login,
            })
        })
        .collect()
}

/// PRs that request your review, then the ones you authored. When only one search fails, the
/// other's PRs are still listed and the error is kept in `failed_search`.
pub fn list_my_prs(runner: &dyn CommandRunner) -> Result<PrListing, String> {
    let review_requested = search_prs(runner, "--review-requested=@me");
    let authored = search_prs(runner, "--author=@me");
    let limit_reached = [&review_requested, &authored]
        .iter()
        .any(|search| search.as_ref().is_ok_and(|prs| prs.len() >= SEARCH_LIMIT));
    let (found, failed_search) = match (review_requested, authored) {
        (Err(e), Err(_)) => return Err(e),
        (Ok(first), Ok(second)) => ([first, second].concat(), None),
        (Ok(prs), Err(e)) | (Err(e), Ok(prs)) => (prs, Some(e)),
    };
    let mut prs: Vec<PrSummary> = Vec::new();
    for summary in found {
        if !prs.iter().any(|s| s.pr == summary.pr) {
            prs.push(summary);
        }
    }
    Ok(PrListing {
        prs,
        failed_search,
        limit_reached,
    })
}

pub fn fetch_pull_request(runner: &dyn CommandRunner, arg: &PrArg) -> Result<PullRequest, String> {
    let target = match arg {
        PrArg::Url(pr) => pr.url(),
        PrArg::Number(number) => number.to_string(),
        PrArg::Local => return Err("`.` means local changes, not a GitHub PR".to_string()),
    };
    let output = gh(
        runner,
        &["pr", "view", &target, "--json", "number,title,url"],
    )?;
    let metadata: PrMetadata = serde_json::from_str(&output)
        .map_err(|e| format!("unexpected `gh pr view` output: {e}"))?;
    let pr = parse_pr_url(&metadata.url)?;
    let files = fetch_files(runner, &pr)?;
    Ok(PullRequest {
        source: Source::Pr(pr),
        title: metadata.title,
        files,
        notice: None,
    })
}

pub fn open_in_browser(runner: &dyn CommandRunner, pr: &PrRef) -> Result<(), String> {
    gh(runner, &["pr", "view", &pr.url(), "--web"]).map(|_| ())
}

fn fetch_files(runner: &dyn CommandRunner, pr: &PrRef) -> Result<Vec<FileDiff>, String> {
    match gh(runner, &["pr", "diff", &pr.url(), "--color", "never"]) {
        Ok(diff) => Ok(parse_unified_diff(&diff)),
        Err(diff_error) => fetch_files_from_api(runner, pr).map_err(|_| diff_error),
    }
}

fn fetch_files_from_api(runner: &dyn CommandRunner, pr: &PrRef) -> Result<Vec<FileDiff>, String> {
    let endpoint = format!("repos/{}/pulls/{}/files", pr.repo, pr.number);
    let output = gh(runner, &["api", "--paginate", "--slurp", &endpoint])?;
    let pages: Vec<Vec<ChangedFile>> =
        serde_json::from_str(&output).map_err(|e| format!("unexpected files API output: {e}"))?;
    Ok(pages
        .into_iter()
        .flatten()
        .map(|file| {
            // Without a patch, a renamed file with no changed lines is taken as a pure rename; any
            // other file is binary or too large to show (binary files also report no changed
            // lines). The API cannot tell more: a renamed binary whose content also changed shows
            // as a rename, and a mode change or empty file (no patch either) as binary or too large.
            let pure_rename = file.status == "renamed" && file.changes == 0;
            let content = match file.patch.map(|patch| parse_hunks(&patch)) {
                None if pure_rename => FileContent::NoTextChanges,
                None => FileContent::TooLarge,
                Some(hunks) if hunks.is_empty() => FileContent::NoTextChanges,
                Some(hunks) => FileContent::Hunks(hunks),
            };
            // Like `gh pr diff`: only a file without a text diff is told apart by its blob id.
            let content_id = file
                .sha
                .filter(|_| matches!(content, FileContent::TooLarge))
                .map(|sha| sha.chars().take(BLOB_ID_LENGTH).collect());
            FileDiff {
                path: file.filename,
                old_path: file.previous_filename,
                content,
                content_id,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests;
