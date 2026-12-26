//! The [`ActiveRestore`] and [`RestoreCause`] types.

use std::sync::Arc;

use gpui::Task;

use crate::{build_record::BuildRecord, build_run::EndOnDrop, restored_packages::RestoredPackages};

/// What started a restore (RESTORE-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestoreCause {
    /// Rustide did by itself, because packages were missing after the solution was opened.
    Opening,
    /// Somebody asked for it.
    Command,
}

impl RestoreCause {
    /// Returns what automation calls the cause.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::Command => "command",
        }
    }
}

/// The running or last restore and what runs for it.
#[derive(Debug)]
pub(crate) struct ActiveRestore {
    /// What is known of it.
    pub(crate) record: Arc<BuildRecord>,
    /// What started it.
    pub(crate) cause: RestoreCause,
    /// What there was before it, once that was looked at and until it has ended.
    pub(crate) before: Option<RestoredPackages>,
    /// What [`SolutionService::package_change_count`](rustide_user_interface::SolutionService::package_change_count) was when its process began, so that
    /// it knows no later change.
    pub(crate) known_change_count: Option<u64>,
    /// Its process, from the moment when `before` is known until it has ended.
    pub(crate) run: Option<EndOnDrop>,
    /// Ends it by force when it was cancelled and has not ended in time.
    pub(crate) limit: Option<Task<()>>,
    /// Whether the status bar was told how it ended. Until then it counts as running, so that everybody sees both at the same moment.
    pub(crate) is_over: bool,
}

impl ActiveRestore {
    /// Creates the restore of `record`, which `cause` started and which has no process yet.
    pub(crate) const fn new(record: Arc<BuildRecord>, cause: RestoreCause) -> Self {
        Self { record, cause, before: None, known_change_count: None, run: None, limit: None, is_over: false }
    }
}
