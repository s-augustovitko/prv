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

    pub fn is_local(&self) -> bool {
        matches!(self, Source::Local(_))
    }
}

#[cfg(test)]
mod tests;
