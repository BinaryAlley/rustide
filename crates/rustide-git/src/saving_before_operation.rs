//! The questions whether documents with unsaved changes are saved before Git reads their files (GITBASE-050), and what they are about.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DocumentEntry, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{COMMIT, operation_command::OperationCommand};

/// The answer that saves the listed documents and goes on.
pub(crate) const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes on with what is on disk. It loses nothing, because the documents keep their changes.
const DO_NOT_SAVE: QuestionAnswer = QuestionAnswer { id: "dont-save", permissions: &[], is_default: false, is_way_out: false };

/// The answer that starts nothing.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether documents are saved before their files are staged.
const SAVE_BEFORE_STAGING: QuestionKind = QuestionKind {
    id: "git.save-before-staging",
    description: "Whether documents with unsaved changes are saved before their files are staged.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before a commit of all changes. What goes on from here commits, so for an agent that counts too (GITBASE-084).
const SAVE_BEFORE_COMMIT: QuestionKind = QuestionKind {
    id: "git.save-before-commit",
    description: "Whether documents with unsaved changes are saved before all changes are committed.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE }, CANCEL],
    user_only: None,
};

/// Whether documents are saved before changes are undone (GITBASE-051). Going on loses nothing, because the documents keep their edits and the question
/// before undoing asks about the permission for an agent (GITBASE-084).
const SAVE_BEFORE_UNDO: QuestionKind = QuestionKind {
    id: "git.save-before-undo",
    description: "Whether documents with unsaved changes are saved before changes are undone.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before `.gitignore` is changed (GITBASE-051). Editing an open file can be taken back with Undo, so answers need no permission.
const SAVE_BEFORE_IGNORE: QuestionKind = QuestionKind {
    id: "git.save-before-ignore",
    description: "Whether documents with unsaved changes are saved before .gitignore is changed.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// From how many documents on the question says their number (QUESTION-013).
const COUNTED_DOCUMENTS: usize = 10;

/// Something the user or an agent wants Git to do, as long as it has not started because there may be something to ask first.
#[derive(Debug, Clone)]
pub(crate) struct WantedOperation {
    /// The command.
    pub(crate) command: OperationCommand,
    /// What it was run with.
    pub(crate) arguments: CommandArguments,
    /// The folder of the solution that was open.
    pub(crate) folder: Option<PathBuf>,
    /// The top folder of the repository that was shown.
    pub(crate) top_folder: PathBuf,
    /// Who wants it, which a question that is asked again still says.
    pub(crate) origin: CommandOrigin,
    /// The message that a commit takes instead of the message box: the message that was attempted when Git refused the commit for want of an author
    /// (GITBASE-043).
    pub(crate) message: Option<String>,
}

impl WantedOperation {
    /// Returns whether it is still about what is shown: the solution in `folder` and the repository with the top folder `top_folder`.
    pub(crate) fn is_for(&self, folder: Option<&Path>, top_folder: &Path) -> bool {
        self.folder.as_deref() == folder && self.top_folder == top_folder
    }

    /// Returns the question whether `unsaved` are saved first.
    pub(crate) fn question(&self, unsaved: &[DocumentEntry], app: &App) -> Question {
        let files = match unsaved.len() {
            1 => "This file has unsaved changes.".to_owned(),
            count if count >= COUNTED_DOCUMENTS => format!("{count} files have unsaved changes."),
            _ => "These files have unsaved changes.".to_owned(),
        };
        let (kind, title, rest, save, do_not_save) = match self.command {
            OperationCommand::CommitAll | OperationCommand::CommitStaged => {
                (SAVE_BEFORE_COMMIT, "Commit All", "Without saving, they are not part of the commit.", "Save and Commit", "Commit Without Saving")
            }
            OperationCommand::UndoChanges => {
                (SAVE_BEFORE_UNDO, "Undo Changes", "Without saving, they stay in the documents as unsaved edits.", "Save and Undo", "Undo Without Saving")
            }
            OperationCommand::IgnoreAndUntrack | OperationCommand::IgnoreFile | OperationCommand::IgnoreExtension => {
                (SAVE_BEFORE_IGNORE, "Ignore", "Without saving, the editors keep the edits that are not on disk.", "Save and Ignore", "Ignore Without Saving")
            }
            OperationCommand::Stage
            | OperationCommand::StageAll
            | OperationCommand::Unstage
            | OperationCommand::UnstageAll
            | OperationCommand::SetIdentity
            | OperationCommand::DeleteChangedFile
            | OperationCommand::StageRename => (SAVE_BEFORE_STAGING, "Stage", "Without saving, they are not staged.", "Save and Stage", "Stage Without Saving"),
        };
        Question {
            kind: kind.id,
            origin: self.origin,
            title: title.into(),
            text: format!("{files} {rest}").into(),
            items: QuestionItem::for_documents(unsaved, app),
            note: None,
            labels: vec![(SAVE.id, save.into()), (DO_NOT_SAVE.id, do_not_save.into()), (CANCEL.id, "Cancel".into())],
        }
    }
}

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_saving_questions(app: &mut App) -> Result<(), CommandError> {
    [SAVE_BEFORE_STAGING, SAVE_BEFORE_COMMIT, SAVE_BEFORE_UNDO, SAVE_BEFORE_IGNORE]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Returns the paths of `entries`.
pub(crate) fn paths_of(entries: &[DocumentEntry]) -> BTreeSet<PathBuf> {
    entries.iter().map(|entry| entry.path().to_path_buf()).collect()
}
