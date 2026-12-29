//! Removing all bookmarks, or those of the active document (BOOKMARK-030, BOOKMARK-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandId, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, DISCARD_UNSAVED_WORK, DocumentWell, FileAccess, Question, QuestionAnswer, QuestionKind, QuestionService, RegistrationError,
};

use crate::{bookmark::BookmarkId, bookmark_service::BookmarkService, bookmark_target::BookmarkTarget};

/// Removes all bookmarks, after a question.
const CLEAR: CommandId = CommandId::new("edit.clear-bookmarks");
/// Removes the bookmarks of the active document.
const CLEAR_IN_DOCUMENT: CommandId = CommandId::new("edit.clear-all-bookmarks-in-document");

/// What an agent needs, since nothing brings the bookmarks back.
const CANNOT_BE_UNDONE: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]);

/// The answer that removes bookmarks. It loses something, so it is not the default (QUESTION-020).
pub(crate) const YES: QuestionAnswer = QuestionAnswer { id: "yes", permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that leaves them.
pub(crate) const NO: QuestionAnswer = QuestionAnswer { id: "no", permissions: &[], is_default: true, is_way_out: true };

/// Whether all bookmarks are removed.
const CLEAR_QUESTION: QuestionKind = QuestionKind {
    id: "edit.clear-bookmarks",
    description: "Whether all bookmarks are removed, in every file.",
    answers: &[YES, NO],
    user_only: Some("Only the user can decide that all bookmarks are removed, because that cannot be undone."),
};

/// Returns whether there is a bookmark in `service` that whoever is behind this now may use. An agent learns nothing of the others.
fn has_any(service: &Entity<BookmarkService>, app: &App) -> bool {
    let access = FileAccess::now(app);
    let bookmarks = service.read(app);
    bookmarks.list().all().any(|(_, bookmark)| bookmarks.may_use(bookmark, &access))
}

/// Returns the bookmarks of `service` in the active one of `documents`, as far as whoever is behind this may use them.
fn in_document(service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>, app: &App) -> Vec<BookmarkId> {
    let Ok(Some(caret)) = BookmarkTarget::at_caret(documents, app) else { return Vec::new() };
    let bookmarks = service.read(app);
    bookmarks.list().in_file(&caret.path).filter(|(_, bookmark)| bookmarks.may_use(bookmark, &caret.access)).map(|(id, _)| id).collect()
}

/// Asks whether all bookmarks of `service` are to be removed, and does it on a yes.
///
/// # Errors
///
/// Returns that there is none, or why nobody can be asked now.
fn ask_and_clear(service: &Entity<BookmarkService>, app: &mut App) -> Result<(), String> {
    if !has_any(service, app) {
        return Err("There are no bookmarks.".to_owned());
    }
    let question = Question {
        kind: CLEAR_QUESTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Clear Bookmarks".into(),
        text: "All bookmarks of the solution will be removed, also those in files that are not open. This cannot be undone. Do you want that?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![(YES.id, "Yes".into()), (NO.id, "No".into())],
    };
    let asked = service.clone();
    let asking = QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == YES.id {
            asked.update(answer_app, |this, context| {
                let ids: Vec<BookmarkId> = this.list().all().map(|(id, _)| id).collect();
                this.remove(&ids, context);
            });
        }
    });
    asking.map(drop).map_err(|error| error.to_string())
}

/// Registers the two commands for the bookmarks of `service`, and the question of the first.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_clearing(app: &mut App, service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    QuestionService::register(app, CLEAR_QUESTION)?;
    let cleared = service.clone();
    let clear = Command::new(CLEAR, "Clear Bookmarks").with_shortcut("Ctrl+B, C").with_agent_access(CANNOT_BE_UNDONE);
    CommandDispatcher::register(app, clear, Some(Rc::new(move |_, run_app| ask_and_clear(&cleared, run_app))))?;
    let counted = service.clone();
    CommandDispatcher::set_enablement(app, CLEAR, Rc::new(move |asked_app| has_any(&counted, asked_app)));
    let (removed, shown) = (service.clone(), documents.clone());
    let remove = move |run_app: &mut App| {
        let ids = in_document(&removed, &shown, run_app);
        if ids.is_empty() {
            return Err("The active document has no bookmarks.".to_owned());
        }
        removed.update(run_app, |this, context| this.remove(&ids, context));
        Ok(())
    };
    let command = Command::new(CLEAR_IN_DOCUMENT, "Clear All Bookmarks In Document").with_agent_access(CANNOT_BE_UNDONE);
    CommandDispatcher::register(app, command, Some(Rc::new(move |_, run_app| remove(run_app))))?;
    let (looked_at, asked) = (service.clone(), documents.clone());
    CommandDispatcher::set_enablement(app, CLEAR_IN_DOCUMENT, Rc::new(move |asked_app| !in_document(&looked_at, &asked, asked_app).is_empty()));
    Ok(())
}
