use crate::config::Provider;
use crate::github::{PrArg, PrRef};
use crate::review::ReviewState;
use crate::worker::HunkJob;

use super::picker::PickerState;

const FETCHING_PR: &str = "Fetching PR…";
const LOADING_PRS: &str = "Loading your PRs…";
const READING_LOCAL_CHANGES: &str = "Reading local changes…";

/// What a loading screen waits for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Loading {
    PrList,
    Pr,
    Local,
}

impl Loading {
    pub fn message(self) -> &'static str {
        match self {
            Loading::PrList => LOADING_PRS,
            Loading::Pr => FETCHING_PR,
            Loading::Local => READING_LOCAL_CHANGES,
        }
    }
}

pub enum Screen {
    Loading(Loading),
    Picker(PickerState),
    Review(Box<ReviewState>),
    Failed(String),
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Quit,
    ListPrs,
    /// `request` comes back with the loaded PR, so replies to older requests can be dropped.
    OpenPr {
        arg: PrArg,
        request: u64,
    },
    OpenInBrowser(PrRef),
    CheckHunks {
        provider: Provider,
        jobs: Vec<HunkJob>,
    },
    Group {
        pr_key: String,
        content_hash: String,
        files: Vec<(String, String)>,
    },
}

#[cfg(test)]
mod tests;
