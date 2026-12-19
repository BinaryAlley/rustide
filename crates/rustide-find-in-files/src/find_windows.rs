//! The windows of Find in Files: the one where the user says what to find, and the one with the results.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Entity};
use rustide_commands::CommandId;
use rustide_user_interface::{
    CommandHandler, DefaultPlace, DockingService, GroupPlace, RegistrationError, StateRegistry, ToolWindowEntry, ToolWindowId, add_tool_window,
    register_tool_window, show_tool_window, tool_window,
};

use crate::{
    FindInFiles,
    find_page::FindPage,
    find_window::FindWindow,
    results_toolbar::title,
    results_window::ResultsWindow,
    window_commands::{COPY, register_window_commands, show_command},
};

/// The tool window "Find and Replace" (FINDFILES-001).
pub const FIND_WINDOW: ToolWindowId = ToolWindowId::new("find-in-files");

/// The tool window with the results (FINDFILES-030).
pub const FIND_RESULTS_WINDOW: ToolWindowId = ToolWindowId::new("find-results");

/// Where "Find and Replace" is at first: in a window of its own, with the size of the spec, and beside Solution Explorer once it is docked (FINDFILES-001).
const FIND_PLACE: DefaultPlace = DefaultPlace::Floating { width: 538, height: 569, dock_beside: ToolWindowId::new("solution-explorer") };

/// Where the tab of the results stands below the documents: after those of the Error List and the Output window.
const RESULTS_PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(400));

/// The rows of the Edit menu that act on the results while their window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY)];

/// The state of the window "Find and Replace".
const WINDOW_STATE: &str = "find-in-files.window";

/// The state of the window with the results.
const RESULTS_WINDOW_STATE: &str = "find-in-files.results-window";

/// Adds the windows of `service` to `app`: both tool windows in `docking`, their states `find-in-files.window` and `find-in-files.results-window`, the command
/// Edit > Find and Replace > Find in Files, and the commands of the results' toolbar that the search itself does not have.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_find_windows(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), RegistrationError> {
    let window = app.new(|context| FindWindow::new(service, docking, context));
    let results_window = app.new(|context| ResultsWindow::new(service, docking, context));
    register_window_commands(app, service, (show_replace(service, docking, &window), modify_find(service, docking, &window)))?;
    let (shown, shown_results) = (window.clone(), results_window.clone());
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Find and Replace as the user sees it: the page that is chosen (find or replace), the text and what is selected in it, the new text on the page for replacing, where it looks, the file types, which list is open (text, newText, lookIn, fileTypes or null), what is wrong with the texts or null, the id of the control that has the focus or null, and the controls from top to bottom, each with its kind, id, text and whether it is implemented and enabled. The id of a button is its command, and a check box says whether it is checked.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    StateRegistry::register(
        app,
        RESULTS_WINDOW_STATE,
        "The window with the results of Find in Files as the user sees it: its toolbar, the line that repeats the search, the columns, the rows on the screen, the files that a replacement could not change, each with the reason, and the last line with the numbers. A row is a group, which is a folder or a file with its number of matching lines, or a result. The state find-in-files.results holds all results.",
        Rc::new(move |reader_app| shown_results.read(reader_app).state(reader_app)),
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
    let results_entry = ToolWindowEntry::new("Find Results", &results_window, app);
    let registered_results = tool_window(results_entry, RESULTS_PLACE)
        .with_navigation(ResultsWindow::navigation(&results_window))
        .with_edit_commands(EDIT_COMMANDS)
        .closed_at_first();
    add_tool_window(app, docking, FIND_RESULTS_WINDOW, registered_results);
    follow_searches(service, docking, app);
    Ok(())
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

/// Gives the window with the results the title of each search of `service` when it begins, and brings it forward (FINDFILES-030). The list gets the focus when
/// the user searches, but not when an agent does or when something is replaced (FINDFILES-077).
fn follow_searches(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, app: &mut App) {
    let shown_in = docking.clone();
    let last_operation = Cell::new(None);
    app.observe(service, move |observed, observer_app| {
        let search = observed.read(observer_app).search.as_ref();
        let operation = search.map(|shown| shown.operation);
        if last_operation.replace(operation) == operation {
            return;
        }
        let new_title = title(search);
        let takes_focus = search.is_some_and(|shown| shown.is_of_the_user && shown.new_text.is_none());
        let shown = shown_in.update(observer_app, |docking_service, context| {
            docking_service.set_title(FIND_RESULTS_WINDOW, new_title, context)?;
            if operation.is_some() && !takes_focus { docking_service.bring_forward(FIND_RESULTS_WINDOW, context) } else { Ok(()) }
        });
        let focused = if takes_focus { show_tool_window(&shown_in, FIND_RESULTS_WINDOW, observer_app) } else { Ok(()) };
        if let Err(error) = shown.map_err(|error| error.to_string()).and(focused) {
            tracing::warn!(%error, "the results of a search cannot be shown");
        }
    })
    .detach();
}
