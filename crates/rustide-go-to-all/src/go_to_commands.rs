//! The commands of Go To All (GOTOALL-001, GOTOALL-019).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_text_search::SearchOption;
use rustide_user_interface::{CommandDispatcher, CommandHandler};

use crate::{GoToAll, search_filter::SearchFilter, search_scope::SearchScope};

/// Changes the text of the field.
pub(crate) const SET_TEXT: CommandId = CommandId::new("go-to-all.set-text");
/// Turns a filter on, or all off (GOTOALL-006).
pub(crate) const SET_FILTER: CommandId = CommandId::new("go-to-all.set-filter");
/// Chooses where to look (GOTOALL-007).
pub(crate) const SET_SCOPE: CommandId = CommandId::new("go-to-all.set-scope");
/// Turns an option for text on or off (GOTOALL-008).
pub(crate) const TOGGLE_OPTION: CommandId = CommandId::new("go-to-all.toggle-option");
/// Shows or hides the preview (GOTOALL-013).
pub(crate) const TOGGLE_PREVIEW: CommandId = CommandId::new("go-to-all.toggle-preview");
/// Selects a row (GOTOALL-015).
pub(crate) const SELECT_ROW: CommandId = CommandId::new("go-to-all.select-row");
/// Moves the selection down (GOTOALL-014).
pub(crate) const SELECT_NEXT: CommandId = CommandId::new("go-to-all.select-next");
/// Moves the selection up (GOTOALL-014).
pub(crate) const SELECT_PREVIOUS: CommandId = CommandId::new("go-to-all.select-previous");
/// Goes to the selected row (GOTOALL-016).
pub(crate) const GO: CommandId = CommandId::new("go-to-all.go");
/// Closes the box (GOTOALL-017).
pub(crate) const CLOSE: CommandId = CommandId::new("go-to-all.close");

/// What tells agents how a search and going to a row ended.
const RESULT_NOTE: &str = "Read the state go-to-all: isSearching says whether the search goes on, and message why it could not be done.";

/// The input of the commands that open the box.
const OPEN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "What to look for: a part of a name, the capitals of its words, several words, Container.Member, or a file and a line such as program:20. For a person it is the word at the caret when left out, and else what was searched last.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`SET_TEXT`].
const TEXT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "text",
        description: "The whole text of the field. It can begin with the prefix of a filter: f: for files, t: for types, m: for members, x: for lines of text, r: for the files that were open last, s: for types and members.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "isTyped",
        description: "Whether the text was typed into the field: true or false. It is false when left out, and the field then takes the text over.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`SET_FILTER`].
const FILTER_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "filter",
    description: "files, types, members, text, recent-files, symbols or none.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SET_SCOPE`].
const SCOPE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "scope",
    description: "entire-solution, current-project or current-document. It holds for the filter that is on.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`TOGGLE_OPTION`].
const OPTION_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "option",
    description: "matchCase, matchWholeWord or useRegularExpressions, as the state names them. The filter text has to be on.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SELECT_ROW`].
const ROW_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "row", description: "The number of the row, as the state go-to-all lists it.", kind: ParameterKind::Text, is_required: true }];

/// The input of the commands that move the selection.
const COUNT_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "count", description: "By how many rows; 1 when left out.", kind: ParameterKind::Text, is_required: false }];

/// Registers the commands.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_commands(app: &mut App, feature: &Entity<GoToAll>) -> Result<(), CommandError> {
    let openers = [
        (Command::new(CommandId::new("edit.go-to-all"), "Go To All...").with_shortcut("Ctrl+T").with_more_shortcuts(&["Ctrl+,"]), None),
        (Command::new(CommandId::new("edit.go-to-file"), "Go To File..."), Some(SearchFilter::Files)),
        (Command::new(CommandId::new("edit.go-to-type"), "Go To Type...").with_shortcut("Ctrl+1, Ctrl+T"), Some(SearchFilter::Types)),
        (Command::new(CommandId::new("edit.go-to-member"), "Go To Member...").with_shortcut("Alt+\\"), Some(SearchFilter::Members)),
        (Command::new(CommandId::new("edit.go-to-text"), "Go To Text...").with_shortcut("Shift+Alt+F"), Some(SearchFilter::Text)),
        (Command::new(CommandId::new("edit.go-to-recent-file"), "Go To Recent File...").with_shortcut("Ctrl+1, Ctrl+R"), Some(SearchFilter::RecentFiles)),
        (Command::new(CommandId::new("edit.go-to-symbol"), "Go To Symbol...").with_shortcut("Ctrl+1, Ctrl+S"), Some(SearchFilter::Symbols)),
    ];
    for (command, filter) in openers {
        let (opened, enabled) = (feature.clone(), feature.clone());
        let id = command.id;
        let open: CommandHandler = Rc::new(move |arguments, handler_app| GoToAll::open(&opened, filter, arguments.guarded("text"), handler_app));
        CommandDispatcher::register(app, command.with_parameters(OPEN_PARAMETERS).with_result_note(RESULT_NOTE), Some(open))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| enabled.read(enabled_app).has_solution(enabled_app)));
    }
    register_changes(app, feature)?;
    let close = Command::new(CLOSE, "Close Go To All");
    register_one(app, feature, close, |this, _, context| this.close(context))?;
    let go = Command::new(GO, "Go to Selected Result").with_result_note(RESULT_NOTE);
    register_one(app, feature, go, |this, _, context| this.go(context))
}

/// Registers the commands that change what is looked for and what is selected.
fn register_changes(app: &mut App, feature: &Entity<GoToAll>) -> Result<(), CommandError> {
    let set_text = Command::new(SET_TEXT, "Set Text of Go To All").with_parameters(TEXT_PARAMETERS).with_result_note(RESULT_NOTE);
    register_one(app, feature, set_text, |this, arguments, context| {
        let text = arguments.guarded("text").ok_or_else(|| missing("text"))?.clone();
        this.set_text(text, arguments.get("isTyped") != Some("true"), context)
    })?;
    let set_filter = Command::new(SET_FILTER, "Set Filter of Go To All").with_parameters(FILTER_PARAMETERS);
    register_one(app, feature, set_filter, |this, arguments, context| {
        let name = arguments.get("filter").ok_or_else(|| missing("filter"))?;
        let filter = if name == "none" { None } else { Some(SearchFilter::from_name(name)?) };
        this.set_filter(filter, context)
    })?;
    let set_scope = Command::new(SET_SCOPE, "Set Scope of Go To All").with_parameters(SCOPE_PARAMETERS);
    register_one(app, feature, set_scope, |this, arguments, context| {
        this.set_scope(SearchScope::from_name(arguments.get("scope").ok_or_else(|| missing("scope"))?)?, context)
    })?;
    let toggle_option = Command::new(TOGGLE_OPTION, "Toggle Option of Go To All").with_parameters(OPTION_PARAMETERS);
    register_one(app, feature, toggle_option, |this, arguments, context| {
        let name = arguments.get("option").ok_or_else(|| missing("option"))?;
        let option = SearchOption::ALL.into_iter().find(|option| option.name() == name).ok_or_else(|| format!("There is no option called \"{name}\"."))?;
        this.toggle_option(option, context)
    })?;
    let toggle_preview = Command::new(TOGGLE_PREVIEW, "Toggle Preview of Go To All");
    register_one(app, feature, toggle_preview, |this, _, context| this.toggle_preview(context))?;
    let select_row = Command::new(SELECT_ROW, "Select Result of Go To All").with_parameters(ROW_PARAMETERS);
    register_one(app, feature, select_row, |this, arguments, context| {
        let row = arguments.get("row").ok_or_else(|| missing("row"))?;
        this.select_row(row.parse().map_err(|_| format!("row must be a whole number, not \"{row}\"."))?, context)
    })?;
    let select_next = Command::new(SELECT_NEXT, "Next Result of Go To All").with_parameters(COUNT_PARAMETERS);
    register_one(app, feature, select_next, |this, arguments, context| this.move_selection(count_of(arguments)?, context))?;
    let select_previous = Command::new(SELECT_PREVIOUS, "Previous Result of Go To All").with_parameters(COUNT_PARAMETERS);
    register_one(app, feature, select_previous, |this, arguments, context| this.move_selection(count_of(arguments)?.saturating_neg(), context))
}

/// Registers `command`, which does what `run` says and can run while the box is open.
fn register_one(
    app: &mut App,
    feature: &Entity<GoToAll>,
    command: Command,
    run: fn(&mut GoToAll, &CommandArguments, &mut Context<'_, GoToAll>) -> Result<(), String>,
) -> Result<(), CommandError> {
    let (changed, enabled) = (feature.clone(), feature.clone());
    let id = command.id;
    let handler: CommandHandler = Rc::new(move |arguments, handler_app| changed.update(handler_app, |this, context| run(this, arguments, context)));
    CommandDispatcher::register(app, command, Some(handler))?;
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| enabled.read(enabled_app).session.is_some()));
    Ok(())
}

/// Returns by how many rows to move.
fn count_of(arguments: &CommandArguments) -> Result<isize, String> {
    let Some(text) = arguments.get("count") else { return Ok(1) };
    let count = text.parse::<isize>().ok().filter(|count| *count >= 0);
    count.ok_or_else(|| format!("count must be a whole number that is not negative, not \"{text}\"."))
}

/// Returns what is said when the argument `name` is missing.
fn missing(name: &str) -> String {
    format!("The argument {name} is missing.")
}
