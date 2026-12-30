//! The commands of code coverage and their rows of the Test menu (COVERAGE-025, COVERAGE-026, COVERAGE-055, COVERAGE-121 to COVERAGE-123).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, DISCARD_UNSAVED_WORK, FileAccess, GroupPlace, MenuGroup, RegistrationError, SettingsRegistry, register_menu_group,
    register_menu_group_rows,
};

use crate::{coverage_service::CoverageService, coverage_settings::SHOW_IN_EDITOR};

/// Switches the marks of all documents on or off.
pub(crate) const TOGGLE_MARKS: CommandId = CommandId::new("code-coverage.toggle-marks");

/// Removes all results.
pub(crate) const CLEAR: CommandId = CommandId::new("code-coverage.clear");

/// Chooses the file of the state `code-coverage.file`.
const CHOOSE_FILE: CommandId = CommandId::new("code-coverage.choose-file");

/// The group of rows in the Test menu.
const MENU_GROUP: &str = "code-coverage.marks";

/// The argument with the path of a file.
const PATH: &str = "path";

/// The parameters of [`CHOOSE_FILE`].
const PATH_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: PATH,
    description: "The path of the source file whose lines the state code-coverage.file lists. Without it, the state goes by the active document.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// Registers the commands for `service` and their rows.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a command or the group of rows is registered already.
pub(crate) fn register_coverage_commands(app: &mut App, service: &Entity<CoverageService>) -> Result<(), RegistrationError> {
    let toggle = Command::new(TOGGLE_MARKS, "Toggle Coverage Marks").with_icon("coverage-marks");
    CommandDispatcher::register(
        app,
        toggle,
        Some(Rc::new(|_, run_app| {
            let is_on = SettingsRegistry::get(run_app, &SHOW_IN_EDITOR);
            SettingsRegistry::set(run_app, &SHOW_IN_EDITOR, !is_on);
            Ok(())
        })),
    )?;
    let clear = Command::new(CLEAR, "Clear Coverage Results")
        .with_icon("clear-coverage")
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]));
    let cleared = service.clone();
    CommandDispatcher::register(app, clear, Some(Rc::new(move |_, run_app| cleared.update(run_app, CoverageService::clear))))?;
    let asked = service.clone();
    CommandDispatcher::set_enablement(app, CLEAR, Rc::new(move |asked_app| asked.read(asked_app).coverage().is_some()));
    let chosen = service.clone();
    CommandDispatcher::register(
        app,
        Command::new(CHOOSE_FILE, "Choose the File Whose Coverage Is Listed").with_parameters(PATH_PARAMETERS),
        Some(Rc::new(move |arguments, run_app| {
            let path = match arguments.get(PATH) {
                Some(_) => FileAccess::now(run_app).path_argument(arguments, PATH)?,
                None => None,
            };
            chosen.update(run_app, |this, context| this.choose_file(path, context));
            Ok(())
        })),
    )?;
    let row = |is_checked| MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_MARKS).with_check_mark(is_checked));
    // Between the settings of runs and the window of the tests.
    let group = MenuGroup { id: MENU_GROUP, menu: &["Test"], place: GroupPlace::new(250), items: vec![row(true), MenuItem::Command(CLEAR)] };
    register_menu_group(app, group)?;
    let rows = move |asked_app: &App| vec![row(SettingsRegistry::get(asked_app, &SHOW_IN_EDITOR)), MenuItem::Command(CLEAR)];
    register_menu_group_rows(app, MENU_GROUP, Rc::new(rows))
}
