//! The windows of Find in Files: the one where the user says what to find, and those with the results.

use std::rc::Rc;

use gpui::{App, AppContext as _, Entity};
use rustide_user_interface::{
    CommandHandler, DefaultPlace, DockingService, RegistrationError, StateRegistry, ToolWindowEntry, ToolWindowId, register_tool_window, show_tool_window,
    tool_window,
};

use crate::{
    FindInFiles,
    find_page::FindPage,
    find_window::FindWindow,
    results_windows::{register_results_windows, show_column_filter, show_results},
    window_commands::{ShowingHandlers, register_window_commands, show_command},
};

/// The tool window "Find and Replace" (FINDFILES-001).
pub const FIND_WINDOW: ToolWindowId = ToolWindowId::new("find-in-files");

/// The first tool window with results (FINDFILES-030). The others come with the searches that need them.
pub const FIND_RESULTS_WINDOW: ToolWindowId = ToolWindowId::new("find-results");

/// Where "Find and Replace" is at first: in a window of its own, with the size of the spec, and beside Solution Explorer once it is docked (FINDFILES-001).
const FIND_PLACE: DefaultPlace = DefaultPlace::Floating { width: 538, height: 569, dock_beside: ToolWindowId::new("solution-explorer") };

/// The state of the window "Find and Replace".
const WINDOW_STATE: &str = "find-in-files.window";

/// Adds the windows of `service` to `app`: the tool windows in `docking`, the states of what they show, the command
/// Edit > Find and Replace > Find in Files, and the commands of the results' toolbar that the search itself does not have.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_find_windows(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), RegistrationError> {
    let window = app.new(|context| FindWindow::new(service, docking, context));
    let showing = ShowingHandlers {
        show_replace: show_replace(service, docking, &window),
        modify_find: modify_find(service, docking, &window),
        show_results: show_results(service, docking),
        show_column_filter: show_column_filter(service, docking),
    };
    register_window_commands(app, service, showing)?;
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Find and Replace as the user sees it: the page that is chosen (find or replace), the text and what is selected in it, the new text on the page for replacing, where it looks, the file types, which list is open (text, textExpressions, newText, newTextExpressions, lookIn, fileTypes, appendWindow or null), the rows of an open list of expressions, each with its text and an explanation, or null, what is wrong with the texts or null, the id of the control that has the focus or null, and the controls from top to bottom, each with its kind, id, text and whether it is implemented and enabled; the title of the window that results are added to; and whether a line moves along its lower edge because a search, a replacement or a find step goes on. The id of a button is its command, and a check box says whether it is checked.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let (prepared, opened) = (service.clone(), window.clone());
    let registered = tool_window(ToolWindowEntry::new("Find and Replace", &window, app), FIND_PLACE).with_preparation(Rc::new(move |prepare_app| {
        prepared.update(prepare_app, |this, context| {
            this.show_page(FindPage::Find, context);
            this.begin_with_text_at_hand(context);
        });
        opened.update(prepare_app, |shown_window, context| shown_window.select_text(context));
    }));
    register_tool_window(app, docking, FIND_WINDOW, registered, show_command())?;
    register_results_windows(service, docking, app)
}

/// Returns what Replace in Files does: it shows the window on its second page (FINDFILES-001).
fn show_replace(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, window: &Entity<FindWindow>) -> CommandHandler {
    let (prepared, shown_in, opened) = (service.clone(), docking.clone(), window.clone());
    Rc::new(move |_, app| {
        prepared.update(app, |this, context| {
            this.show_page(FindPage::Replace, context);
            this.begin_with_text_at_hand(context);
        });
        opened.update(app, |shown_window, context| shown_window.select_text(context));
        show_tool_window(&shown_in, FIND_WINDOW, app)
    })
}

/// Returns what Modify Find does: it shows the window with the search or the replacement of the results (FINDFILES-038, FINDFILES-080).
fn modify_find(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, window: &Entity<FindWindow>) -> CommandHandler {
    let (modified, shown_in, opened) = (service.clone(), docking.clone(), window.clone());
    Rc::new(move |_, app| {
        modified.update(app, FindInFiles::begin_with_last_search)?;
        opened.update(app, |shown_window, context| shown_window.select_text(context));
        show_tool_window(&shown_in, FIND_WINDOW, app)
    })
}
