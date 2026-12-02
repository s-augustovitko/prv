use super::gh;
use super::source::PrRef;
use crate::runner::CommandRunner;

/// Whether gh runs: without it prv can only review local changes.
pub fn gh_installed(runner: &dyn CommandRunner) -> bool {
    gh(runner, &["--version"]).is_ok()
}

pub fn open_in_browser(runner: &dyn CommandRunner, pr: &PrRef) -> Result<(), String> {
    gh(runner, &["pr", "view", &pr.url(), "--web"]).map(|_| ())
}

pub fn approve(runner: &dyn CommandRunner, pr: &PrRef) -> Result<String, String> {
    gh(runner, &["pr", "review", &pr.url(), "--approve"])?;
    Ok(format!("Approved {} #{}", pr.repo, pr.number))
}

#[cfg(test)]
mod tests;
