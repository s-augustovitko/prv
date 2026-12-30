use crate::github::source::{PrArg, PrRef};
use crate::local::actions::GitAction;
use crate::review::{ReviewState, Tab};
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
        jobs: Vec<HunkJob>,
    },
    Group {
        request: u64,
        pr_key: String,
        tab: Tab,
        files: Vec<(String, String)>,
    },
    Git {
        root: String,
        action: GitAction,
    },
    Approve(PrRef),
    /// Watches the local changes at `root`, to refresh them when their files change.
    WatchFiles {
        root: String,
    },
}

#[cfg(test)]
mod tests;
