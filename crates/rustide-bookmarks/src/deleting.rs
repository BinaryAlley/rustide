//! Deleting the selected rows of the Bookmarks window (BOOKMARK-043, BOOKMARK-044, BOOKMARK-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::CommandId;
use rustide_user_interface::{CommandDispatcher, Question, QuestionKind, QuestionService, RegistrationError};

use crate::{
    bookmark_rows::BookmarkRow,
    bookmarks_view::{BookmarksView, NOTHING_SELECTED},
    clearing::{NO, YES},
    window_commands::{enable_when_selected, in_window},
};

/// Toolbar and menu of a row: Delete.
pub(crate) const DELETE: CommandId = CommandId::new("bookmarks.delete");

/// Whether folders are deleted with the bookmarks in them.
const DELETE_QUESTION: QuestionKind = QuestionKind {
    id: "bookmarks.delete-folders",
    description: "Whether the selected folders of the Bookmarks window are deleted with the bookmarks in them.",
    answers: &[YES, NO],
    user_only: None,
};

/// Deletes the selected rows of `view`, after a question when a folder is among them.
///
/// # Errors
///
/// Returns that nothing is selected or can be deleted, or why nobody can be asked now.
fn delete_selected(view: &Entity<BookmarksView>, app: &mut App) -> Result<(), String> {
    let this = view.read(app);
    let selected = this.selected(app);
    if selected.is_empty() {
        return Err(NOTHING_SELECTED.to_owned());
    }
    let rows = this.deletable(selected, app);
    if rows.is_empty() {
        return Err("Nothing that is selected in the Bookmarks window can be deleted.".to_owned());
    }
    if !rows.iter().any(|row| matches!(row, BookmarkRow::Folder { .. })) {
        view.update(app, |deleting, context| deleting.delete(rows, context));
        return Ok(());
    }
    let question = Question {
        kind: DELETE_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Delete Bookmarks".into(),
        text: "The selected rows will be deleted, and every bookmark in a selected folder with it. This cannot be undone. Do you want that?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![(YES.id, "Yes".into()), (NO.id, "No".into())],
    };
    let asked = view.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == YES.id {
            asked.update(answer_app, |deleting, context| deleting.delete(rows, context));
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}

/// Registers the command that deletes the selected rows of `view`, which is disabled while none is selected, and its question.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_deleting(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), RegistrationError> {
    QuestionService::register(app, DELETE_QUESTION)?;
    let deleted = view.clone();
    let command = in_window(DELETE, "Delete", "Del").with_icon("remove");
    CommandDispatcher::register(app, command, Some(Rc::new(move |_, run_app| delete_selected(&deleted, run_app))))?;
    enable_when_selected(app, view, &[DELETE]);
    Ok(())
}
