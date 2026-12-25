//! The button beside the statement under the pointer, which runs the program to that statement (DEBUGRUN-122).

use std::rc::Rc;

use gpui::App;
use rustide_user_interface::{CommandDispatcher, DebugPhase, DebugService, RegistrationError, SettingsRegistry, StatementButton, register_statement_button};

use crate::{breakpoint_margin::arguments_for, breakpoint_settings::SHOW_RUN_TO_CLICK, run_to_place::RUN_TO_CURSOR};

/// Returns whether the button is to be there: while the program is paused, unless the user has switched it off (OPTDEBUG-030).
fn is_shown(app: &App) -> bool {
    DebugService::phase(app) == DebugPhase::Paused && SettingsRegistry::get(app, &SHOW_RUN_TO_CLICK)
}

/// Registers the button.
///
/// # Errors
///
/// Returns [`RegistrationError::StatementButtonTaken`] when another feature has a button there.
pub(crate) fn register_run_to_click(app: &mut App) -> Result<(), RegistrationError> {
    let button = StatementButton {
        icon: "run-to-click",
        tooltip: "Let the program run to this line",
        is_shown: Rc::new(is_shown),
        press: Rc::new(|path, line, press_app| {
            let outcome = CommandDispatcher::run(RUN_TO_CURSOR, &arguments_for(path, line), press_app);
            tracing::debug!(?outcome, "the button beside a statement was pressed");
        }),
    };
    register_statement_button(app, button)
}
