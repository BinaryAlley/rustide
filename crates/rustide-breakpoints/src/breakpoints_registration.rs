//! [`register_breakpoints`].

use std::{path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, Entity};
use rustide_user_interface::{
    BreakpointService, DockingService, DocumentWell, RegistrationError, RememberedWindow, SettingsRegistry, SolutionService, register_remembered_window,
};

use crate::{
    breakpoint_column::COLUMNS_SETTING,
    breakpoint_commands::register_breakpoint_commands,
    breakpoint_exchange::register_breakpoint_exchange,
    breakpoint_margin::{register_breakpoint_margin, register_editor_rows},
    breakpoint_marks::register_breakpoint_marks,
    breakpoint_settings::register_breakpoint_settings,
    breakpoints_state::register_breakpoints_state,
    breakpoints_view::BreakpointsView,
    breakpoints_window::register_breakpoints_window,
    changing_all::register_changing_all,
    changing_shown::register_changing_shown,
    condition_commands::register_condition_commands,
    inserting_breakpoints::register_inserting,
    labels_and_groups::register_labels_and_groups,
    run_to_click::register_run_to_click,
    run_to_place::register_run_to_place,
    settings_box_commands::{SettingsBoxes, register_settings_box_commands},
    settings_box_state::register_settings_box_state,
    window_commands::register_window_commands,
};

/// Adds breakpoints to the editors of `documents`: starts the [`BreakpointService`] for `solution`, which keeps them in `folder` or, without one, only in
/// memory, and registers the settings, the commands, the states, the marks, the margin and the Breakpoints window in `docking`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when some of it is registered already.
pub fn register_breakpoints(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    docking: &Entity<DockingService>,
    folder: Option<PathBuf>,
) -> Result<(), RegistrationError> {
    let service = BreakpointService::register(app, solution, folder)?;
    register_breakpoint_settings(app)?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let view = app.new(|context| BreakpointsView::new(&service, context));
    register_breakpoint_commands(app, &service, documents)?;
    register_condition_commands(app, &service, documents)?;
    register_changing_all(app, &service)?;
    register_run_to_place(app, documents)?;
    register_run_to_click(app)?;
    register_breakpoints_state(app, &service)?;
    register_breakpoint_marks(app, &service, documents);
    register_window_commands(app, &view, documents)?;
    let boxes = SettingsBoxes::new(&view, documents, app);
    register_settings_box_commands(app, &boxes)?;
    register_settings_box_state(app, documents)?;
    register_inserting(app, &boxes)?;
    register_changing_shown(app, &view)?;
    register_labels_and_groups(app, &view, documents)?;
    register_breakpoint_exchange(app, &view, solution, documents)?;
    register_breakpoints_window(app, &view, docking)?;
    register_breakpoint_margin(app, &view, documents)?;
    register_editor_rows(app, &view)?;
    let (shown, returning) = (view.clone(), view.clone());
    let remembered = RememberedWindow {
        name: "breakpoints",
        setting: None,
        place: Rc::new(move |place_app| shown.read(place_app).closed_groups()),
        put_back: Rc::new(move |closed, return_app| returning.update(return_app, |this, context| this.put_back(&closed, context))),
    };
    register_remembered_window(app, &view, remembered)
}
