//! The commands of the dialog for new projects: [`register_dialog`] (NEWPROJ-102).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, FileAccess, RegistrationError, StateRegistry};

use crate::{
    dialog_form::DialogPage,
    dialog_state::dialog_state,
    kind_filters::KindFilter,
    kind_name::KindName,
    new_project_dialog::NewProjectDialog,
    place_page::{PlacePage, ProjectGoal},
    wanted_creation::is_true,
};

/// Looks for a text in the kinds (NEWPROJ-014).
pub(crate) const SEARCH: CommandId = CommandId::new("new-project.search");

/// Sets one of the filters (NEWPROJ-015).
pub(crate) const SET_FILTER: CommandId = CommandId::new("new-project.set-filter");

/// Empties the search and sets all filters back (NEWPROJ-015).
pub(crate) const CLEAR_FILTERS: CommandId = CommandId::new("new-project.clear-filters");

/// Selects a kind (NEWPROJ-017).
pub(crate) const SELECT_KIND: CommandId = CommandId::new("new-project.select-kind");

/// Selects one of the kinds used last (NEWPROJ-018).
pub(crate) const SELECT_USED_KIND: CommandId = CommandId::new("new-project.select-used-kind");

/// Goes on from the first page to the second one (NEWPROJ-020).
pub(crate) const NEXT: CommandId = CommandId::new("new-project.next");

/// Goes back to the page before (NEWPROJ-038).
pub(crate) const BACK: CommandId = CommandId::new("new-project.back");

/// Names the project (NEWPROJ-021).
pub(crate) const SET_PROJECT_NAME: CommandId = CommandId::new("new-project.set-project-name");

/// Sets the location.
pub(crate) const SET_LOCATION: CommandId = CommandId::new("new-project.set-location");

/// Asks for the location with the dialog of the system.
pub(crate) const CHOOSE_LOCATION: CommandId = CommandId::new("new-project.choose-location");

/// Lets the project go into a new solution or into the open one (NEWPROJ-024).
pub(crate) const SET_SOLUTION: CommandId = CommandId::new("new-project.set-solution");

/// Names the new solution (NEWPROJ-022).
pub(crate) const SET_SOLUTION_NAME: CommandId = CommandId::new("new-project.set-solution-name");

/// Lets the new solution and the project go into the same directory (NEWPROJ-026).
pub(crate) const SET_SAME_DIRECTORY: CommandId = CommandId::new("new-project.set-same-directory");

/// Goes on from the second page to the options of the kind (NEWPROJ-035).
pub(crate) const CHOOSE_OPTIONS: CommandId = CommandId::new("new-project.choose-options");

/// Chooses the framework (NEWPROJ-036).
pub(crate) const SET_FRAMEWORK: CommandId = CommandId::new("new-project.set-framework");

/// Chooses the value of another option (NEWPROJ-037).
pub(crate) const SET_OPTION: CommandId = CommandId::new("new-project.set-option");

/// Closes the message about a project that could not be created (NEWPROJ-111).
pub(crate) const CLOSE_MESSAGE: CommandId = CommandId::new("new-project.close-message");

/// Creates the project (NEWPROJ-040).
pub(crate) const CREATE: CommandId = CommandId::new("new-project.create");

/// Closes the dialog (NEWPROJ-003).
pub(crate) const CLOSE_DIALOG: CommandId = CommandId::new("new-project.close-dialog");

/// The state of the dialog.
const DIALOG_STATE: &str = "new-project.dialog";

/// Why no agent runs a command of the dialog.
const DIALOG_IS_THE_PERSONS: AgentAccess = AgentAccess::UserOnly {
    reason: "The dialog for new projects belongs to the person who opened it. An agent lists the kinds with new-project.list-kinds and creates a project with file.new-project or file.add-new-project.",
};

/// What a command does with the dialog.
type DialogAction = fn(&mut NewProjectDialog, &CommandArguments, &mut Context<'_, NewProjectDialog>) -> Result<(), String>;

/// Whether a command can run now.
type DialogCheck = fn(&NewProjectDialog) -> bool;

/// The commands of the first page with what they do.
const KIND_COMMANDS: &[(Command, DialogAction)] = &[
    (
        command(SEARCH, "Search Kinds of Projects", &[parameter("text", "What is looked for: each word has to be somewhere in the kind.")]),
        |dialog, arguments, context| dialog.search(arguments.get("text").unwrap_or_default(), context),
    ),
    (
        command(
            SET_FILTER,
            "Filter Kinds of Projects",
            &[
                parameter("filter", "The filter: language, platform or projectType."),
                optional("value", "One of the values that the state new-project.dialog has for the filter. Without it the filter leaves out nothing."),
            ],
        ),
        set_filter,
    ),
    (command(CLEAR_FILTERS, "Clear All", &[]), |dialog, _, context| dialog.clear_filters(context)),
    (command(SELECT_KIND, "Select Kind of Project", KIND_PARAMETERS), |dialog, arguments, context| dialog.select_kind(&kind_named(arguments), context)),
    (command(SELECT_USED_KIND, "Select Kind of Project Used Last", KIND_PARAMETERS), |dialog, arguments, context| {
        dialog.select_used_kind(&kind_named(arguments), context)
    }),
];

/// What names a kind (NEWPROJ-117).
const KIND_PARAMETERS: &[CommandParameter] = &[
    parameter("kind", "A short name of the kind."),
    optional("language", "The language of the kind, unless it is for none."),
    optional("group", "The group that the state new-project.dialog has for a kind that shares its short name and its language with another one."),
];

/// The commands of the second page with what they do.
const PLACE_COMMANDS: &[(Command, DialogAction)] = &[
    (command(SET_PROJECT_NAME, "Set Project Name", &[parameter("text", "The name of the project.")]), |dialog, arguments, context| {
        let set = |place: &mut PlacePage| {
            place.set_name(text_of(arguments));
            Ok(())
        };
        dialog.change_place(set, context)
    }),
    (
        command(SET_LOCATION, "Set Location", &[parameter("text", "The folder in which the project or its new solution gets a folder, as a full path.")]),
        |dialog, arguments, context| dialog.set_location(text_of(arguments), context),
    ),
    (command(CHOOSE_LOCATION, "Choose Location...", &[]), |dialog, _, context| dialog.choose_location(context)),
    (
        command(SET_SOLUTION, "Choose Solution", &[parameter("solution", "new for a new solution, or open for the one that is open.")]),
        |dialog, arguments, context| dialog.change_place(|place| set_goal(place, arguments), context),
    ),
    (command(SET_SOLUTION_NAME, "Set Solution Name", &[parameter("text", "The name of the new solution.")]), |dialog, arguments, context| {
        dialog.change_place(|place| place.set_solution_name(text_of(arguments)), context)
    }),
    (command(SET_SAME_DIRECTORY, "Place Solution and Project in the Same Directory", &[parameter("value", "true or false.")]), |dialog, arguments, context| {
        dialog.change_place(|place| place.set_same_directory(is_true(arguments, "value")?), context)
    }),
];

/// The commands of the third page with what they do.
const OPTION_COMMANDS: &[(Command, DialogAction)] = &[
    (
        command(SET_FRAMEWORK, "Choose Framework", &[parameter("framework", "The value of one of the frameworks that the state new-project.dialog has.")]),
        |dialog, arguments, context| dialog.change_options(|page| page.set_framework(arguments.get("framework").unwrap_or_default()), context),
    ),
    (
        command(
            SET_OPTION,
            "Set Option",
            &[
                parameter("name", "The name of one of the options that the state new-project.dialog has."),
                parameter("value", "Its value: true or false, the value of one of its choices, or a text."),
            ],
        ),
        |dialog, arguments, context| {
            let [name, value] = ["name", "value"].map(|name| arguments.get(name).unwrap_or_default());
            dialog.change_options(|page| page.set_option(name, value), context)
        },
    ),
];

/// The commands that belong to several pages or to none, with what they do and when they can run.
const OTHER_COMMANDS: &[(Command, DialogAction, DialogCheck)] = &[
    (command(NEXT, "Next", &[]), |dialog, _, context| dialog.go_to_place(context), |dialog| dialog.is_on(DialogPage::Kind) && dialog.can_go_on()),
    (
        command(BACK, "Back", &[]),
        |dialog, _, context| dialog.go_back(context),
        |dialog| !dialog.is_creating() && (dialog.is_on(DialogPage::Place) || dialog.is_on(DialogPage::Options)),
    ),
    (
        command(CHOOSE_OPTIONS, "Next", &[]),
        |dialog, _, context| dialog.go_to_options(context),
        |dialog| dialog.is_on(DialogPage::Place) && !dialog.is_on_last_page() && dialog.can_go_on(),
    ),
    (command(CREATE, "Create", &[]), |dialog, _, context| dialog.create(context), |dialog| dialog.is_on_last_page() && dialog.can_go_on()),
    (
        command(CLOSE_MESSAGE, "Close Message About New Project", &[]),
        |dialog, _, context| dialog.close_message(context),
        |dialog| dialog.form().is_some_and(|form| form.failure.is_some()),
    ),
    (
        command(CLOSE_DIALOG, "Close New Project Dialog", &[]),
        |dialog, _, context| {
            dialog.close(context);
            Ok(())
        },
        |dialog| dialog.form().is_some(),
    ),
];

/// Registers the commands and the state of `dialog`. The commands are for people only (NEWPROJ-102).
///
/// # Errors
///
/// Returns what is registered already.
pub(crate) fn register_dialog(app: &mut App, dialog: &Entity<NewProjectDialog>) -> Result<(), RegistrationError> {
    for (commands, page) in [(KIND_COMMANDS, DialogPage::Kind), (PLACE_COMMANDS, DialogPage::Place), (OPTION_COMMANDS, DialogPage::Options)] {
        for (command, action) in commands {
            register_action(app, dialog, (command, *action), move |shown| shown.is_on(page) && !shown.is_creating())?;
        }
    }
    for (command, action, check) in OTHER_COMMANDS {
        register_action(app, dialog, (command, *action), *check)?;
    }
    let description = "The dialog for new projects, or null while it is closed: its page and heading, what is typed and chosen in it, the kinds in its list with their number in kindCount, on the second page the name and the place of the project with what is wrong with them, on the third page the framework and the options of the kind, whether it can go on, whether the project is being created, and why that failed. Agents read only that it is open, on which page, and whether a project is being created.";
    let read = dialog.clone();
    StateRegistry::register_long(
        app,
        DIALOG_STATE,
        description,
        Rc::new(move |read_app, part| {
            let shown = read.read(read_app);
            dialog_state(shown, &shown.used_kinds(read_app), &FileAccess::now(read_app), part)
        }),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers `command` of `dialog`, which does `action` and can run while `is_enabled` says so.
///
/// # Errors
///
/// Returns that the command is registered already.
fn register_action(
    app: &mut App,
    dialog: &Entity<NewProjectDialog>,
    (command, action): (&Command, DialogAction),
    is_enabled: impl Fn(&NewProjectDialog) -> bool + 'static,
) -> Result<(), RegistrationError> {
    let (id, acting, asked) = (command.id, dialog.clone(), dialog.clone());
    let handler = Rc::new(move |arguments: &_, run_app: &mut App| acting.update(run_app, |this, context| action(this, arguments, context)));
    CommandDispatcher::register(app, command.clone(), Some(handler))?;
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(asked.read(enabled_app))));
    Ok(())
}

/// Runs `command` with `arguments` after the current update, for the window, which may be handling a key or a click.
pub(crate) fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |later_app| {
        let outcome = CommandDispatcher::run(command, &arguments, later_app);
        tracing::debug!(%command, ?outcome, "the dialog for new projects");
    });
}

/// Sets the filter that `arguments` name.
///
/// # Errors
///
/// Returns that there is no such filter, or why it cannot have the value.
fn set_filter(dialog: &mut NewProjectDialog, arguments: &CommandArguments, context: &mut Context<'_, NewProjectDialog>) -> Result<(), String> {
    let word = arguments.get("filter").unwrap_or_default();
    let filter = KindFilter::of_word(word).ok_or_else(|| format!("There is no filter called {word}."))?;
    dialog.set_filter(filter, arguments.get("value").filter(|value| !value.is_empty()), context)
}

/// Lets the project go where `arguments` say.
///
/// # Errors
///
/// Returns that there is no such choice.
fn set_goal(place: &mut PlacePage, arguments: &CommandArguments) -> Result<(), String> {
    let word = arguments.get("solution").unwrap_or_default();
    let goal = ProjectGoal::ALL.into_iter().find(|goal| goal.word() == word).ok_or_else(|| format!("The solution has to be new or open, and not {word}."))?;
    place.set_goal(goal)
}

/// Returns the text in `arguments`.
fn text_of(arguments: &CommandArguments) -> &str {
    arguments.get("text").unwrap_or_default()
}

/// Returns the kind that `arguments` name.
fn kind_named(arguments: &CommandArguments) -> KindName {
    let given = |name: &str| arguments.get(name).filter(|text| !text.is_empty()).map(str::to_owned);
    KindName { kind: given("kind").unwrap_or_default(), language: given("language"), group: given("group") }
}

/// Returns the command `id` of the dialog, called `label`, with `parameters`.
const fn command(id: CommandId, label: &'static str, parameters: &'static [CommandParameter]) -> Command {
    Command::new(id, label).with_parameters(parameters).with_agent_access(DIALOG_IS_THE_PERSONS)
}

/// Returns a parameter that must be there.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: true }
}

/// Returns a parameter that can be left out.
const fn optional(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}
