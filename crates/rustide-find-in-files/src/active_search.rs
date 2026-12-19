//! The [`ActiveSearch`] type.

use std::sync::Arc;

use gpui::Task;
use serde_json::{Value, json};

use crate::{search_access::SearchAccess, search_choices::SearchChoices, search_place::SearchPlace, search_run::SearchRun};

/// The search that the results belong to, running or ended.
#[derive(Debug)]
pub(crate) struct ActiveSearch {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// How far it is.
    pub(crate) status: SearchStatus,
    /// What it looks for.
    pub(crate) choices: SearchChoices,
    /// Where it looks.
    pub(crate) place: SearchPlace,
    /// Which files it may read.
    pub(crate) access: Arc<SearchAccess>,
}

/// How far a search is.
#[derive(Debug)]
pub(crate) enum SearchStatus {
    /// It runs.
    Running {
        /// The search itself.
        run: SearchRun,
        /// Takes over what it finds.
        following: Task<()>,
    },
    /// It has gone through all files.
    Finished,
    /// It was ended before that (FINDFILES-021).
    Stopped,
}

impl ActiveSearch {
    /// Returns whether the search runs.
    pub(crate) const fn is_running(&self) -> bool {
        self.run().is_some()
    }

    /// Returns the search itself while it runs.
    pub(crate) const fn run(&self) -> Option<&SearchRun> {
        match &self.status {
            SearchStatus::Running { run, .. } => Some(run),
            SearchStatus::Finished | SearchStatus::Stopped => None,
        }
    }

    /// Returns the search as automation shows it (FINDFILES-062).
    pub(crate) fn to_json(&self) -> Value {
        let status = match self.status {
            SearchStatus::Running { .. } => "running",
            SearchStatus::Finished => "finished",
            SearchStatus::Stopped => "stopped",
        };
        let query = &self.choices.query;
        json!({
            "operation": self.operation,
            "status": status,
            "text": query.text,
            "matchCase": query.should_match_case,
            "matchWholeWord": query.should_match_whole_word,
            "useRegularExpressions": query.should_use_expressions,
            "lookIn": self.choices.look_in.name(),
        })
    }
}
