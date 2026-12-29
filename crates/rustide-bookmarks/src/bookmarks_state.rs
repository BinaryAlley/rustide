//! The state `editor.bookmarks` (BOOKMARK-060, BOOKMARK-061).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_user_interface::{RegistrationError, StateRegistry};
use serde_json::{Value, json};

use crate::{bookmark::Bookmark, bookmarks_view::BookmarksView};

/// Returns the state for whoever reads it now.
fn state_of(view: &Entity<BookmarksView>, app: &App) -> Value {
    let shown = view.read(app);
    let list = shown.service().read(app).list();
    let entry = |bookmark: &Bookmark| {
        json!({
            "name": &*bookmark.name,
            "file": bookmark.path.to_string_lossy(),
            "line": bookmark.place.line,
            "isEnabled": bookmark.is_enabled,
            "folder": bookmark.folder.and_then(|id| list.folder(id)).map(|folder| &*folder.name),
        })
    };
    json!({
        "bookmarks": shown.given(app).into_iter().map(|(_, bookmark)| entry(bookmark)).collect::<Vec<Value>>(),
        "folders": shown.folders(app).into_iter().map(|folder| &*folder.name).collect::<Vec<&str>>(),
    })
}

/// Registers the state of the bookmarks that `view` knows.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
pub(crate) fn register_bookmarks_state(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), RegistrationError> {
    let read = view.clone();
    StateRegistry::register(
        app,
        "editor.bookmarks",
        "The bookmarks in the order in which the commands go through them, each with its name, its file, its line counted from one, whether it is enabled, and the folder that it is in, or null; and the names of all folders. An agent reads only the bookmarks in files that it may use, and only the folders that hold such a one or none.",
        Rc::new(move |reader_app| state_of(&read, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
