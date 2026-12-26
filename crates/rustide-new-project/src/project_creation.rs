//! Registering what creates projects: [`register_project_creation`].

use std::rc::Rc;

use gpui::{App, AppContext as _, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, FileAccess, NEW_PROJECT, RegistrationError, SolutionService, StateRegistry};

use crate::{
    ProjectCreationOptions,
    dialog_commands::register_dialog,
    dialog_form::DialogPurpose,
    kind_listings::KindListings,
    new_project::{ADD_NEW_PROJECT, AGENT_ACCESS},
    new_project_dialog::NewProjectDialog,
    project_creations::ProjectCreations,
    remembered_choices::register_remembered_choices,
    wanted_creation::is_true,
};

/// Cancels the creation that goes on, or a listing (NEWPROJ-096).
const CANCEL: CommandId = CommandId::new("new-project.cancel");

/// Lists the kinds of projects (NEWPROJ-091).
const LIST_KINDS: CommandId = CommandId::new("new-project.list-kinds");

/// The state with the last listing (NEWPROJ-092).
const KINDS_STATE: &str = "new-project.kinds";

/// The state with the last creations (NEWPROJ-093).
const CREATIONS_STATE: &str = "new-project.creations";

/// The short name of the kind.
const KIND: CommandParameter =
    text("kind", "A short name of the kind of project, such as console. The state new-project.kinds has them after new-project.list-kinds. It is needed.");

/// The language of the kind.
const LANGUAGE: CommandParameter =
    text("language", "The language, such as C#. Without it the project is written in C# when the kind has it, and else in the first language of the kind.");

/// The framework of the project.
const FRAMEWORK: CommandParameter = text("framework", "The framework, such as net11.0. Without it the kind chooses.");

/// The name of the project.
const NAME: CommandParameter = text("name", "The name of the project. It is needed.");

/// The options of the kind.
const OPTIONS: CommandParameter =
    text("options", "The options of the kind, one name=value in each line. A listing of new-project.list-kinds for one kind tells which there are.");

/// The input of `file.new-project`.
const NEW_PARAMETERS: &[CommandParameter] = &[
    KIND,
    LANGUAGE,
    FRAMEWORK,
    NAME,
    text("location", "The folder in which the folder of the solution is made, as a full path. It is needed."),
    OPTIONS,
    text("solutionName", "The name of the solution. Without it, or with sameDirectory, the solution has the name of the project."),
    text("sameDirectory", "true when the solution file and the project are to be in the same folder, and else false."),
];

/// The input of `file.add-new-project`.
const ADD_PARAMETERS: &[CommandParameter] = &[
    KIND,
    LANGUAGE,
    FRAMEWORK,
    NAME,
    text(
        "location",
        "The folder in which the folder of the project is made, which counts from the folder of the solution when it is no full path. Without it, that is the folder.",
    ),
    OPTIONS,
    text(
        "folder",
        "The solution folder that the project goes to, with the names of the folders from the top and / between them. Without it the project goes to the solution itself.",
    ),
];

/// The input of [`LIST_KINDS`].
const LIST_PARAMETERS: &[CommandParameter] = &[
    text(
        "folder",
        "The folder that chooses the .NET SDK, which counts from the folder of the solution when it is no full path. Without it, that is the folder.",
    ),
    text("kind", "A short name of the only kind that is listed, with its options."),
    text("language", "The only language that is listed."),
];

/// The input of [`CANCEL`].
const CANCEL_PARAMETERS: &[CommandParameter] = &[text("listing", "true to cancel the listing of kinds, and else false for the creation of a project.")];

/// Registers the commands and states that list the kinds of projects and create a project, in a new solution or in the open one of `solution`
/// (NEWPROJ-089 to NEWPROJ-100). It comes after [`crate::register_new_project`].
///
/// # Errors
///
/// Returns what is registered already.
pub fn register_project_creation(app: &mut App, solution: &Entity<SolutionService>, options: &ProjectCreationOptions) -> Result<(), RegistrationError> {
    let creations = app.new(|_| ProjectCreations::new(solution, options.clone()));
    let listings = app.new(|_| KindListings::new(solution, options.clone()));
    let dialog = app.new(|context| NewProjectDialog::new(solution, (&creations, &listings), options.clone(), context));
    ProjectCreations::finish_on_exit(&creations, app)?;
    register_remembered_choices(app)?;
    if let Some(folder) = options.choices_folder.clone() {
        ProjectCreations::keep_choices(&creations, folder, app)?;
    }
    register_dialog(app, &dialog)?;
    let note = "The state new-project.creations says under the number of the operation whether the project was created.";
    let new = Command::new(NEW_PROJECT, "New Project...").with_shortcut("Ctrl+Shift+N").with_icon("new-project").with_parameters(NEW_PARAMETERS);
    let add = Command::new(ADD_NEW_PROJECT, "New Project...").with_long_label("Add New Project...").with_parameters(ADD_PARAMETERS);
    for (command, is_for_open_solution) in [(new, false), (add, true)] {
        let (id, creating, opened) = (command.id, creations.clone(), dialog.clone());
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
            match dialog_purpose(is_for_open_solution, arguments, CommandDispatcher::origin(run_app)) {
                Some(purpose) => NewProjectDialog::open(&opened, purpose, run_app).map(|()| None),
                None => ProjectCreations::run(&creating, is_for_open_solution, arguments, run_app).map(Some),
            }
        });
        CommandDispatcher::register_maybe_starting(app, command.with_agent_access(AGENT_ACCESS).with_result_note(note), handler)?;
        let (enabled, checked) = (creations.clone(), creations.clone());
        let is_enabled = move |enabled_app: &App| enabled.read(enabled_app).check_can_create(is_for_open_solution, enabled_app).is_ok();
        CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
        CommandDispatcher::set_run_check(app, id, Rc::new(move |run_app| checked.read(run_app).check_can_create(is_for_open_solution, run_app)));
    }
    let list = Command::new(LIST_KINDS, "List Kinds of Projects")
        .with_parameters(LIST_PARAMETERS)
        .with_agent_access(AgentAccess::Harmless)
        .with_result_note("The state new-project.kinds has the kinds once the operation with this number has ended.");
    let listing = listings.clone();
    CommandDispatcher::register_starting(app, list, Rc::new(move |arguments, run_app| KindListings::list(&listing, arguments, run_app)))?;
    register_cancel(app, &creations, &listings)?;
    register_states(app, creations, listings).map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers the command that cancels what goes on in `creations` or `listings`.
///
/// # Errors
///
/// Returns that it is registered already.
fn register_cancel(app: &mut App, creations: &Entity<ProjectCreations>, listings: &Entity<KindListings>) -> Result<(), RegistrationError> {
    let command = Command::new(CANCEL, "Cancel Creating Project").with_parameters(CANCEL_PARAMETERS).with_agent_access(AgentAccess::Harmless);
    let (creating, listing) = (creations.clone(), listings.clone());
    let handler = Rc::new(move |arguments: &_, run_app: &mut App| {
        if is_true(arguments, "listing")? { listing.read(run_app).cancel(CommandDispatcher::origin(run_app)) } else { creating.read(run_app).cancel() }
    });
    CommandDispatcher::register(app, command, Some(handler))?;
    Ok(())
}

/// Registers the states of `creations` and of `listings`.
///
/// # Errors
///
/// Returns the identifier of the one that is registered already.
fn register_states(app: &mut App, creations: Entity<ProjectCreations>, listings: Entity<KindListings>) -> Result<(), &'static str> {
    let kinds = "The last listing of the kinds of projects that can be created: its number, the folder that chose the .NET SDK, the result, which is none, running, succeeded, cancelled or failed, a message, the version of the SDK, and the kinds with their names, languages and frameworks. The options of a kind are there when it was asked for by name. Agents have a listing of their own.";
    let read_kinds = move |read_app: &App, part| listings.read(read_app).state_for(CommandDispatcher::origin(read_app), &FileAccess::now(read_app), part);
    StateRegistry::register_long(app, KINDS_STATE, kinds, Rc::new(read_kinds))?;
    let last = "The last projects that were created, oldest first: each with its number, its kind, language and name, its folder and its solution file, the result, which is running, succeeded, cancelled or failed, what the status bar says about it, the steps of the kind that were not done, and the files that could not be taken away after a failure.";
    StateRegistry::register_long(
        app,
        CREATIONS_STATE,
        last,
        Rc::new(move |read_app, part| creations.read(read_app).log().state_for(&FileAccess::now(read_app), part)),
    )
}

/// Returns what the dialog opens for when somebody runs one of the two commands with `arguments`, or `None` when the command creates the project by itself.
/// Only a person gets the dialog, and only when nothing is given but the place in the solution (NEWPROJ-002, NEWPROJ-089).
fn dialog_purpose(is_for_open_solution: bool, arguments: &CommandArguments, origin: CommandOrigin) -> Option<DialogPurpose> {
    if matches!(origin, CommandOrigin::Agent(_)) || arguments.names().any(|name| name != "folder") {
        return None;
    }
    let solution_folder = arguments.get("folder").filter(|folder| !folder.is_empty()).map(str::to_owned);
    Some(if is_for_open_solution { DialogPurpose::OpenSolution { solution_folder } } else { DialogPurpose::NewSolution })
}

/// Returns the parameter `name`, which is text and can be left out as far as the registry goes: without any parameter the command opens the dialog.
const fn text(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}
