//! [`register_bookmarks`].

use std::rc::Rc;

use gpui::{App, AppContext as _, Entity};
use rustide_user_interface::{DockingService, DocumentWell, RegistrationError, RememberedWindow, SettingsRegistry, register_remembered_window};

use crate::{
    bookmark_column::COLUMNS_SETTING, bookmark_commands::register_bookmark_commands, bookmark_marks::register_bookmark_marks,
    bookmark_service::BookmarkService, bookmarks_state::register_bookmarks_state, bookmarks_view::BookmarksView, bookmarks_window::register_bookmarks_window,
    clearing::register_clearing, deleting::register_deleting, window_commands::register_window_commands,
};

/// Adds bookmarks to the editors of `documents`, which are kept with the open solution, and registers the setting, the commands, the states, the marks and the
/// Bookmarks window in `docking`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when some of it is registered already.
pub fn register_bookmarks(app: &mut App, documents: &Entity<DocumentWell>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let service = BookmarkService::register(app)?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let view = app.new(|context| BookmarksView::new(&service, context));
    register_bookmark_commands(app, &service, documents)?;
    register_clearing(app, &service, documents)?;
    register_bookmarks_state(app, &view)?;
    register_bookmark_marks(app, &service, documents);
    register_window_commands(app, &view, documents)?;
    register_deleting(app, &view)?;
    register_bookmarks_window(app, &view, docking)?;
    let (shown, returning) = (view.clone(), view.clone());
    let remembered = RememberedWindow {
        name: "bookmarks",
        setting: None,
        place: Rc::new(move |place_app| shown.read(place_app).closed_groups(place_app)),
        put_back: Rc::new(move |closed, return_app| returning.update(return_app, |this, context| this.put_back(closed, context))),
    };
    register_remembered_window(app, &view, remembered)
}
