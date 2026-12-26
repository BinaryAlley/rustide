//! Registering what gets projects into the open solution: [`register_new_project`].

use std::rc::Rc;

use gpui::{App, AppContext as _, Entity};
use rustide_commands::{AgentAccess, Command, CommandId, CommandParameter, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, FileAccess, GroupPlace, MenuGroup, OPEN_SOLUTIONS, QuestionService, RegistrationError, SolutionService, StateRegistry,
    register_menu_group,
};

use crate::{ProjectPicker, open_solution_work::SAVE_SOLUTION_FILE, project_additions::ProjectAdditions};

/// File > Add > New Project... It is not implemented until [`crate::register_project_creation`] has run.
pub(crate) const ADD_NEW_PROJECT: CommandId = CommandId::new("file.add-new-project");

/// File > Add > Existing Project... (NEWPROJ-050).
const ADD_EXISTING_PROJECT: CommandId = CommandId::new("file.add-existing-project");

/// Existing Web Site..., which the Solution Explorer lists as well.
const ADD_EXISTING_WEB_SITE: CommandId = CommandId::new("solution-explorer.add-existing-web-site");

/// The state with the last additions (NEWPROJ-068).
const ADDITIONS_STATE: &str = "new-project.additions";

/// The menu that the rows are in.
const ADD_MENU: &[&str] = &["File", "Add"];

/// What an agent needs: loading a project runs what is in its file (ADR 0006).
pub(crate) const AGENT_ACCESS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&OPEN_SOLUTIONS)]);

/// The input of [`ADD_EXISTING_PROJECT`].
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of the project file, which counts from the folder of the solution when it is not absolute. Without it the user chooses one in a dialog, which an agent cannot do.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "folder",
        description: "The solution folder that the project goes to, with the names of the folders from the top and / between them. Without it the project goes to the solution itself.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers the commands, the menu rows, the question and the state for adding projects to the open solution of `solution`. A person chooses the project with
/// `picker`: the application hands in the dialog of the operating system, and tests something that opens no window.
///
/// # Errors
///
/// Returns what is registered already.
pub fn register_new_project(app: &mut App, solution: &Entity<SolutionService>, picker: ProjectPicker) -> Result<(), RegistrationError> {
    let additions = app.new(|_| ProjectAdditions::new(solution, picker));
    QuestionService::register(app, SAVE_SOLUTION_FILE)?;
    CommandDispatcher::register_placeholder(app, Command::new(ADD_NEW_PROJECT, "New Project...").with_agent_access(AGENT_ACCESS))?;
    let command = Command::new(ADD_EXISTING_PROJECT, "Existing Project...")
        .with_long_label("Add Existing Project...")
        .with_parameters(PARAMETERS)
        .with_agent_access(AGENT_ACCESS)
        .with_result_note("The state new-project.additions says under the number of the operation whether the project was added.");
    let adding = additions.clone();
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |arguments, run_app| ProjectAdditions::run(&adding, arguments, run_app)))?;
    let (enabled, checked) = (additions.clone(), additions.clone());
    CommandDispatcher::set_enablement(app, ADD_EXISTING_PROJECT, Rc::new(move |enabled_app| enabled.read(enabled_app).check_can_add(enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, ADD_EXISTING_PROJECT, Rc::new(move |checked_app| checked.read(checked_app).check_can_add(checked_app)));
    let groups = [
        MenuGroup { id: "new-project.new", menu: ADD_MENU, place: GroupPlace::new(100), items: vec![MenuItem::Command(ADD_NEW_PROJECT)] },
        MenuGroup {
            id: "new-project.existing",
            menu: ADD_MENU,
            place: GroupPlace::new(200),
            items: vec![MenuItem::Command(ADD_EXISTING_PROJECT), MenuItem::Command(ADD_EXISTING_WEB_SITE)],
        },
    ];
    for group in groups {
        register_menu_group(app, group)?;
    }
    let description = "The last projects that were added to the solution, oldest first: each with its number, the project file, the result, which is running, succeeded, cancelled or failed, and what the status bar says about it. When the packages could not be restored after a project was added, restoreRefusal says why.";
    StateRegistry::register(app, ADDITIONS_STATE, description, Rc::new(move |reader_app| additions.read(reader_app).to_json_for(&FileAccess::now(reader_app))))
        .map_err(|id| RegistrationError::DuplicateState { id })
}
