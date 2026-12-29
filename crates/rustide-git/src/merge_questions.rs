//! The questions before a merge with open conflicts is accepted (MERGEEDITOR-061) and before a merge editor closes (MERGEEDITOR-064).

use std::path::PathBuf;

use gpui::App;
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{AcceptedMerge, RepositoryPath, changes_questions::absolute_path};

/// The identifier of the question before a merge with open conflicts is accepted.
pub(crate) const ACCEPT_MERGE_KIND: &str = "git.accept-merge-with-conflicts";

/// The identifier of the question before a merge editor closes.
pub(crate) const CLOSE_MERGE_KIND: &str = "git.close-merge-editor";

/// The answer that accepts the merge.
pub(crate) const ACCEPT_ANSWER: &str = "accept";

/// The answer that closes the merge editor and leaves the file in conflict.
pub(crate) const DISCARD_ANSWER: &str = "discard";

/// The answer that does nothing.
const CANCEL_ANSWER: &str = "cancel";

/// Accepts the merge. It needs what staging needs, which is no permission (MERGEEDITOR-082).
const ACCEPT: QuestionAnswer = QuestionAnswer { id: ACCEPT_ANSWER, permissions: &[], is_default: false, is_way_out: false };

/// Closes the merge editor without accepting.
const DISCARD: QuestionAnswer = QuestionAnswer { id: DISCARD_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The default answer and way out of both questions.
const CANCEL: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: true, is_way_out: true };

/// The question before a merge with open conflicts is accepted.
const ACCEPT_MERGE: QuestionKind = QuestionKind {
    id: ACCEPT_MERGE_KIND,
    description: "Whether a merge is accepted although conflicts are open, which uses the common text there.",
    answers: &[ACCEPT, CANCEL],
    user_only: None,
};

/// The question before a merge editor closes.
const CLOSE_MERGE: QuestionKind = QuestionKind {
    id: CLOSE_MERGE_KIND,
    description: "Whether the merge of a file is accepted or discarded before its merge editor closes. Discarding leaves the file in conflict as it was.",
    answers: &[ACCEPT, DISCARD, CANCEL],
    user_only: None,
};

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_merge_questions(app: &mut App) -> Result<(), CommandError> {
    [ACCEPT_MERGE, CLOSE_MERGE]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// What both questions say, and what an answered one must still find (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AcceptMergeFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The file.
    pub(crate) path: RepositoryPath,
    /// How many conflicts are open.
    pub(crate) open_conflicts: usize,
}

impl AcceptMergeFacts {
    /// Returns the facts of accepting `merge`.
    pub(crate) fn of(merge: &AcceptedMerge) -> Self {
        Self { top_folder: merge.top_folder.clone(), path: merge.path.clone(), open_conflicts: merge.open_conflicts }
    }

    /// Returns how many conflicts are open, in a sentence.
    fn open_sentence(&self) -> String {
        match self.open_conflicts {
            0 => format!("All conflicts in {} are decided.", self.path.to_shown_text()),
            1 => format!("One conflict in {} is still open.", self.path.to_shown_text()),
            count => format!("{count} conflicts in {} are still open.", self.path.to_shown_text()),
        }
    }

    /// Returns the file as an item of a question.
    fn items(&self) -> Vec<QuestionItem> {
        let shown = self.path.to_shown_text();
        let name = shown.rsplit('/').next().unwrap_or(&shown).to_owned();
        vec![QuestionItem::new(name).with_path(absolute_path(&self.top_folder, &self.path))]
    }
}

/// Returns the question before the merge of `facts` is accepted with open conflicts (MERGEEDITOR-061).
pub(crate) fn accept_merge_question(facts: &AcceptMergeFacts, origin: CommandOrigin) -> Question {
    Question {
        kind: ACCEPT_MERGE_KIND,
        origin,
        title: "Accept Merge".into(),
        text: format!("{} The text that both sides started from is used there, without conflict markers.", facts.open_sentence()).into(),
        items: facts.items(),
        note: None,
        labels: vec![(ACCEPT_ANSWER, "Accept".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the question before the merge editor of `facts` closes (MERGEEDITOR-064).
pub(crate) fn close_merge_question(facts: &AcceptMergeFacts, origin: CommandOrigin) -> Question {
    let rest = if facts.open_conflicts == 0 { "" } else { " Accepting uses the text that both sides started from there, without conflict markers." };
    Question {
        kind: CLOSE_MERGE_KIND,
        origin,
        title: "Close Merge Editor".into(),
        text: format!("The merge is not accepted yet. {}{rest}", facts.open_sentence()).into(),
        items: facts.items(),
        note: Some("Discarding leaves the file in conflict as it was. What was decided here is not kept.".into()),
        labels: vec![(ACCEPT_ANSWER, "Accept Merge".into()), (DISCARD_ANSWER, "Discard".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}
