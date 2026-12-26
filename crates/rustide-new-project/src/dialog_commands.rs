//! The commands of the dialog for new projects: [`register_dialog`] (NEWPROJ-102).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, FileAccess, RegistrationError, StateRegistry};

use crate::{dialog_state::dialog_state, kind_filters::KindFilter, kind_name::KindName, new_project_dialog::NewProjectDialog};

/// Looks for a text in the kinds (NEWPROJ-014).
pub(crate) const SEARCH: CommandId = CommandId::new("new-project.search");

/// Sets one of the filters (NEWPROJ-015).
pub(crate) const SET_FILTER: CommandId = CommandId::new("new-project.set-filter");

/// Empties the search and sets all filters back (NEWPROJ-015).
pub(crate) const CLEAR_FILTERS: CommandId = CommandId::new("new-project.clear-filters");

/// Selects a kind (NEWPROJ-017).
pub(crate) const SELECT_KIND: CommandId = CommandId::new("new-project.select-kind");

/// Goes on to the next page.
pub(crate) const NEXT: CommandId = CommandId::new("new-project.next");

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

/// Every command of the dialog with what it does.
const COMMANDS: &[(Command, DialogAction)] = &[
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
    (
        command(
            SELECT_KIND,
            "Select Kind of Project",
            &[parameter("kind", "A short name of the kind."), optional("language", "The language of the kind, unless it is for none.")],
        ),
        |dialog, arguments, context| dialog.select_kind(&kind_named(arguments), context),
    ),
    (command(CLOSE_DIALOG, "Close New Project Dialog", &[]), |dialog, _, context| {
        dialog.close(context);
        Ok(())
    }),
];

/// Registers the commands and the state of `dialog`. The commands are for people only (NEWPROJ-102).
///
/// # Errors
///
/// Returns what is registered already.
pub(crate) fn register_dialog(app: &mut App, dialog: &Entity<NewProjectDialog>) -> Result<(), RegistrationError> {
    for (command, action) in COMMANDS {
        let (id, acting, asked) = (command.id, dialog.clone(), dialog.clone());
        let handler = Rc::new(move |arguments: &_, run_app: &mut App| acting.update(run_app, |this, context| action(this, arguments, context)));
        CommandDispatcher::register(app, command.clone(), Some(handler))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| asked.read(enabled_app).form().is_some()));
    }
    CommandDispatcher::register_placeholder(app, command(NEXT, "Next", &[]))?;
    let description = "The dialog for new projects, or null while it is closed: its page and heading, what is typed and chosen in it, the kinds in its list with their number in kindCount, and whether it can go on. Agents read only that it is open and on which page.";
    let read = dialog.clone();
    StateRegistry::register_long(
        app,
        DIALOG_STATE,
        description,
        Rc::new(move |read_app, part| dialog_state(read.read(read_app), &FileAccess::now(read_app), part)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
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

/// Returns the kind that `arguments` name.
fn kind_named(arguments: &CommandArguments) -> KindName {
    let language = arguments.get("language").filter(|language| !language.is_empty());
    KindName { kind: arguments.get("kind").unwrap_or_default().to_owned(), language: language.map(str::to_owned) }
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
