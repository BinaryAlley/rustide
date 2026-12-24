//! The [`ActiveSearch`] type.

use gpui::Task;
use rustide_user_interface::NewText;
use serde_json::{Value, json};

use crate::{chosen_part::ChosenPart, search_choices::SearchChoices, search_place::SearchPlace, search_run::SearchRun};

/// The search that the results belong to, running or ended.
#[derive(Debug)]
pub(crate) struct ActiveSearch {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// How far it is.
    pub(crate) status: SearchStatus,
    /// What it looks for.
    pub(crate) choices: SearchChoices,
    /// What takes the place of the matches, when it replaces them (FINDFILES-051).
    pub(crate) new_text: Option<NewText>,
    /// Where it looks.
    pub(crate) place: SearchPlace,
    /// The last line as it was before, while the results of the search join earlier ones. It stays until the search ends (FINDFILES-031).
    pub(crate) summary_before: Option<String>,
    /// Whether another search went before it as part of the same operation, which Refresh does (FINDFILES-073).
    pub(crate) is_continued: bool,
    /// Whether the user started it, and no agent.
    pub(crate) is_of_the_user: bool,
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
    /// It was refused before it began, for example because a folder is missing (FINDFILES-083).
    Refused,
}

impl ActiveSearch {
    /// Returns whether the search runs.
    pub(crate) const fn is_running(&self) -> bool {
        self.run().is_some()
    }

    /// Returns whether it is a replacement that runs.
    pub(crate) const fn is_replacing(&self) -> bool {
        self.is_running() && self.new_text.is_some()
    }

    /// Returns the search itself while it runs.
    pub(crate) const fn run(&self) -> Option<&SearchRun> {
        match &self.status {
            SearchStatus::Running { run, .. } => Some(run),
            SearchStatus::Finished | SearchStatus::Stopped | SearchStatus::Refused => None,
        }
    }

    /// Returns what states call the part of the document that it looks in, or `None` for a part that somebody chose elsewhere, such as in the box of Quick
    /// Find.
    fn part_name(&self) -> Option<&'static str> {
        let part = self.choices.document_part;
        let is_chosen_elsewhere = part == ChosenPart::EntireDocument && matches!(self.place, SearchPlace::Part(_));
        (!is_chosen_elsewhere).then(|| part.name())
    }

    /// Returns the search as automation shows it (FINDFILES-062), to whoever may read all that it looked for and what it looked through.
    pub(crate) fn to_json(&self) -> Value {
        let status = match self.status {
            SearchStatus::Running { .. } => "running",
            SearchStatus::Finished => "finished",
            SearchStatus::Stopped | SearchStatus::Refused => "stopped",
        };
        let query = self.choices.query.unguarded();
        let mut state = json!({
            "operation": self.operation,
            "status": status,
            "text": query.text,
            "matchCase": query.should_match_case,
            "matchWholeWord": query.should_match_whole_word,
            "useRegularExpressions": query.should_use_expressions,
            "lookIn": self.choices.look_in.name(),
            "documentPart": self.part_name(),
            "fileTypes": self.choices.file_types.text(),
            "includeMiscellaneousFiles": self.choices.should_include_miscellaneous_files,
            "includeSubfolders": self.choices.should_include_subfolders,
        });
        if let (Some(fields), Some(new_text)) = (state.as_object_mut(), &self.new_text) {
            fields.insert("newText".to_owned(), json!(new_text.text));
            fields.insert("preserveCase".to_owned(), json!(new_text.should_preserve_case));
        }
        state
    }
}
