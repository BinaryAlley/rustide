//! The commands of Quick Find and what they take (QUICKFIND-042, QUICKFIND-043).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome, CommandParameter, ParameterKind};
use rustide_editor::place_at_hand;
use rustide_text::ByteOffset;
use rustide_text_search::{MAXIMUM_TEXT_LENGTH, SearchOption, TextPattern, TextQuery};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, DocumentEntry, MaybeStartingCommandHandler, SettingsRegistry, SharedSearch, StartingCommandHandler,
};

use crate::{
    box_choice::BoxChoice,
    box_place::{BoxPlace, FIND_ALL_IN_FILES},
    document_search::DocumentSearch,
    quick_find::QuickFind,
    quick_find_settings::{FILL_FROM_EDITOR, keep_box_width},
    search_step::{StepDirection, StepGoal, StepStart},
};

/// Edit > Find and Replace > Quick Find: opens the box (QUICKFIND-001).
const QUICK_FIND: CommandId = CommandId::new("edit.quick-find");
/// Goes to the next match (QUICKFIND-011).
pub(crate) const FIND_NEXT: CommandId = CommandId::new("quick-find.find-next");
/// Goes to the previous match (QUICKFIND-011).
pub(crate) const FIND_PREVIOUS: CommandId = CommandId::new("quick-find.find-previous");
/// Goes to the next place with the selected text (QUICKFIND-012).
const FIND_NEXT_SELECTED: CommandId = CommandId::new("quick-find.find-next-selected");
/// Goes to the previous place with the selected text (QUICKFIND-012).
const FIND_PREVIOUS_SELECTED: CommandId = CommandId::new("quick-find.find-previous-selected");
/// Lists the matches of the document in the results of Find in Files (QUICKFIND-017).
pub(crate) const FIND_ALL: CommandId = CommandId::new("quick-find.find-all");
/// Closes the box (QUICKFIND-004).
pub(crate) const CLOSE: CommandId = CommandId::new("quick-find.close");
/// Changes something in the box.
pub(crate) const SET_CHOICE: CommandId = CommandId::new("quick-find.set-choice");
/// Opens Find in Files with the text of the box (QUICKFIND-055).
pub(crate) const FIND_IN_FILES: CommandId = CommandId::new("quick-find.find-in-files");

/// The command of Find in Files that shows its window.
const SHOW_FIND_IN_FILES: CommandId = CommandId::new("edit.find-in-files");
/// The command of Find in Files that changes what its window shows.
const SET_FIND_IN_FILES_CHOICE: CommandId = CommandId::new("find-in-files.set-choice");

/// Where Esc belongs to the box while the text has the focus: after the completion list, and before the carets and the selection (QUICKFIND-004).
const CLOSE_CONTEXT: &str = "Editor && QuickFindBox && !CompletionList";

/// Why no agent runs [`SET_CHOICE`].
const CHOICES_ARE_THE_USERS: &str = "It changes what the user has in the box of Quick Find. Find Next takes a text and options of its own.";

/// Why no agent runs [`FIND_IN_FILES`].
const SEARCH_IS_THE_USERS: &str = "It changes what the user has in the window Find and Replace. find-in-files.find-all takes a text and options of its own.";

/// The input of the commands that go from match to match.
const SEARCH_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "text",
        description: "The text to search for; when left out, that of the open box, or the one that was searched for last.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "matchCase",
        description: "Whether capitals and small letters differ: true or false; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "matchWholeWord",
        description: "Whether only whole words match: true or false; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "useRegularExpressions",
        description: "Whether the text is a regular expression: true or false; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`SET_CHOICE`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "choice",
        description: "What to change: text, matchCase, matchWholeWord, useRegularExpressions, place or width.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "What it becomes: any text for text, true or false for the three options, the name of a place for place, and a number of pixels for width.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Registers the commands, which keep `quick_find` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_find_commands(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let has_document = |this: &QuickFind, enabled_app: &App| this.active_document(enabled_app).is_some();
    let opened = quick_find.clone();
    let open: CommandHandler = Rc::new(move |_, handler_app| open_box(&opened, handler_app));
    CommandDispatcher::register(app, Command::new(QUICK_FIND, "Quick Find").with_shortcut("Ctrl+F"), Some(open))?;
    enable_while(app, QUICK_FIND, quick_find, has_document);
    let steps = [
        (Command::new(FIND_NEXT, "Find Next").with_shortcut("F3").with_icon("find-next"), StepDirection::Next),
        (Command::new(FIND_PREVIOUS, "Find Previous").with_shortcut("Shift+F3").with_icon("find-previous"), StepDirection::Previous),
    ];
    for (command, direction) in steps {
        let (id, stepped) = (command.id, quick_find.clone());
        let step: StartingCommandHandler = Rc::new(move |arguments, handler_app| find_match(&stepped, direction, arguments, handler_app));
        CommandDispatcher::register_starting(app, command.with_parameters(SEARCH_PARAMETERS), step)?;
        enable_while(app, id, quick_find, has_document);
    }
    let steps_of_selected = [
        (Command::new(FIND_NEXT_SELECTED, "Find Next Selected").with_shortcut("Ctrl+F3"), StepDirection::Next),
        (Command::new(FIND_PREVIOUS_SELECTED, "Find Previous Selected").with_shortcut("Ctrl+Shift+F3"), StepDirection::Previous),
    ];
    for (command, direction) in steps_of_selected {
        let (id, stepped) = (command.id, quick_find.clone());
        let step: StartingCommandHandler = Rc::new(move |_, handler_app| find_selected(&stepped, direction, handler_app));
        CommandDispatcher::register_starting(app, command, step)?;
        enable_while(app, id, quick_find, has_document);
    }
    register_box_commands(app, quick_find)
}

/// Registers the commands that the box has besides.
fn register_box_commands(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let listed = quick_find.clone();
    let find_all: MaybeStartingCommandHandler = Rc::new(move |_, handler_app| find_all_in_document(&listed, handler_app));
    CommandDispatcher::register_maybe_starting(app, Command::new(FIND_ALL, "Find All").with_icon("search"), find_all)?;
    enable_while(app, FIND_ALL, quick_find, |this, enabled_app| {
        this.active_document(enabled_app).is_some() && CommandDispatcher::is_implemented(enabled_app, FIND_ALL_IN_FILES)
    });
    let closed = quick_find.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| close_box(&closed, handler_app));
    let close_command = Command::new(CLOSE, "Close Quick Find").with_shortcut("Esc").with_shortcut_context(CLOSE_CONTEXT).with_icon("close");
    CommandDispatcher::register(app, close_command, Some(close))?;
    enable_while(app, CLOSE, quick_find, |this, enabled_app| this.active_search(enabled_app).is_some_and(|search| search.box_query().is_some()));
    let changed = quick_find.clone();
    let set_choice: CommandHandler = Rc::new(move |arguments, handler_app| {
        let (name, value) = (arguments.get("choice").unwrap_or_default(), arguments.get("value").unwrap_or_default());
        change_choice(&changed, BoxChoice::from_arguments(name, value)?, handler_app)
    });
    let set_command = Command::new(SET_CHOICE, "Set Quick Find Choice")
        .with_parameters(CHOICE_PARAMETERS)
        .with_agent_access(AgentAccess::UserOnly { reason: CHOICES_ARE_THE_USERS });
    CommandDispatcher::register(app, set_command, Some(set_choice))?;
    let searched = quick_find.clone();
    let find_in_files: CommandHandler = Rc::new(move |_, handler_app| open_find_in_files(&searched, handler_app));
    let files_command = Command::new(FIND_IN_FILES, "Find In Files...").with_agent_access(AgentAccess::UserOnly { reason: SEARCH_IS_THE_USERS });
    CommandDispatcher::register(app, files_command, Some(find_in_files))?;
    enable_while(app, FIND_IN_FILES, quick_find, |_, enabled_app| has_find_in_files(enabled_app));
    Ok(())
}

/// Returns whether Find in Files is there, with a window that can be opened.
pub(crate) fn has_find_in_files(app: &App) -> bool {
    CommandDispatcher::is_implemented(app, SHOW_FIND_IN_FILES)
}

/// Enables the command `id` while `condition` holds for `quick_find`.
fn enable_while(app: &mut App, id: CommandId, quick_find: &Entity<QuickFind>, condition: fn(&QuickFind, &App) -> bool) {
    let asked = quick_find.clone();
    let enablement: CommandEnablement = Rc::new(move |enabled_app| condition(asked.read(enabled_app), enabled_app));
    CommandDispatcher::set_enablement(app, id, enablement);
}

/// Returns whether an agent is behind what happens now.
fn is_for_an_agent(app: &App) -> bool {
    matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_))
}

/// Returns the text that is selected in the document of `entry` or the word at its caret, and where that begins and ends.
fn text_at_caret(entry: &DocumentEntry, app: &App) -> Option<(String, (ByteOffset, ByteOffset))> {
    let (text, selected) = (entry.text_snapshot(app)?, entry.selected_range(app)?);
    let place = place_at_hand(&text, (selected.start, selected.end), MAXIMUM_TEXT_LENGTH)?;
    let ends = (place.start, place.end);
    Some((text.text_in(place).ok()?.into_owned(), ends))
}

/// Opens the box of the active document (QUICKFIND-003). For an agent it is not filled from the editor and does not get the focus, and one that is open stays
/// as it is (QUICKFIND-044).
fn open_box(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let (entry, search) = QuickFind::search_active_document(quick_find, app)?;
    let is_user = !is_for_an_agent(app);
    if !is_user && search.read(app).box_query().is_some() {
        return Ok(());
    }
    let at_caret = if is_user && SettingsRegistry::get(app, &FILL_FROM_EDITOR) { text_at_caret(&entry, app) } else { None };
    let last = SharedSearch::last_query(app);
    let (query, start) = match at_caret {
        Some((text, (start, _))) => (TextQuery { text, ..last }, Some(start)),
        None => (last, None),
    };
    search.update(app, |this, context| this.open(query, start, is_user, context));
    Ok(())
}

/// Closes the box of the active document. Its text becomes the one that was searched for last (QUICKFIND-005), unless it is an agent that closes it.
fn close_box(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let (_, search) = QuickFind::search_active_document(quick_find, app)?;
    let text = search.read(app).box_query().map(|query| query.text.clone()).ok_or("The box of Quick Find is not open.")?;
    let is_user = !is_for_an_agent(app);
    if is_user {
        SharedSearch::keep_text(app, &text);
    }
    search.update(app, |this, context| this.close(is_user, context));
    Ok(())
}

/// Goes to a match of what `arguments` say, and for the rest of what is in the box or was searched for last. It returns the number of the operation. What an
/// agent looks for changes nothing that the user has.
fn find_match(quick_find: &Entity<QuickFind>, direction: StepDirection, arguments: &CommandArguments, app: &mut App) -> Result<u64, String> {
    let (_, search) = QuickFind::search_active_document(quick_find, app)?;
    let in_box = search.read(app).box_query().cloned();
    let query = SharedSearch::query_with(in_box.unwrap_or_else(|| SharedSearch::last_query(app)), arguments)?;
    let pattern = TextPattern::new(&query)?;
    if is_for_an_agent(app) {
        return Ok(start_step(quick_find, &search, (direction, StepStart::Caret), (query, pattern), app));
    }
    SharedSearch::keep_text(app, &query.text);
    SharedSearch::keep_options(app, &query);
    search.update(app, |this, context| this.look_for(query.clone(), false, context));
    let start = if search.read(app).box_query().is_some() { StepStart::Box } else { StepStart::Caret };
    Ok(start_step(quick_find, &search, (direction, start), (query, pattern), app))
}

/// Goes to the next or previous place with the text that is selected, or the word at the caret, as the options say, but never as an expression (QUICKFIND-012).
/// It returns the number of the operation.
fn find_selected(quick_find: &Entity<QuickFind>, direction: StepDirection, app: &mut App) -> Result<u64, String> {
    let (entry, search) = QuickFind::search_active_document(quick_find, app)?;
    let version = entry.text_snapshot(app).map_or_default(|text| text.version());
    let (text, (start, end)) = text_at_caret(&entry, app).ok_or("Nothing in a single line is selected, and there is no word at the caret.")?;
    let chosen = TextQuery { text, ..SharedSearch::last_query(app) };
    let query = TextQuery { should_use_expressions: false, ..chosen.clone() };
    let pattern = TextPattern::new(&query)?;
    if !is_for_an_agent(app) {
        SharedSearch::keep_text(app, &chosen.text);
        search.update(app, |this, context| this.look_for(chosen, false, context));
    }
    Ok(start_step(quick_find, &search, (direction, StepStart::Beside(start..end, version)), (query, pattern), app))
}

/// Starts the step in a direction from its start in `search`, to a match of a query and its pattern, and returns the number of the operation.
fn start_step(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    (direction, start): (StepDirection, StepStart),
    looked_for: (TextQuery, TextPattern),
    app: &mut App,
) -> u64 {
    let operation = quick_find.update(app, |this, _| this.next_operation());
    let goal = StepGoal::Select { operation, direction, origin: CommandDispatcher::origin(app) };
    search.update(app, |this, context| this.add_step(goal, looked_for, start, context));
    operation
}

/// Lists the matches of the active document in the results of Find in Files (QUICKFIND-017), and returns the number of that operation if there is one.
fn find_all_in_document(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<Option<u64>, String> {
    let (_, search) = QuickFind::search_active_document(quick_find, app)?;
    let query = search.read(app).box_query().cloned().unwrap_or_else(|| SharedSearch::last_query(app));
    TextPattern::new(&query)?;
    let named = CommandArguments::default().with("text", query.text.clone()).with("lookIn", BoxPlace::CurrentDocument.name());
    let arguments = SearchOption::ALL.into_iter().fold(named, |given, option| given.with(option.name(), query.is_on(option).to_string()));
    let outcome = CommandDispatcher::run(FIND_ALL_IN_FILES, &arguments, app);
    let operation = match outcome {
        CommandOutcome::Started { operation } => Some(operation),
        CommandOutcome::Completed | CommandOutcome::Asked { .. } => None,
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => return Err(message),
        CommandOutcome::Unknown => return Err("Find in Files is not there.".to_owned()),
    };
    if !is_for_an_agent(app) {
        SharedSearch::keep_text(app, &query.text);
    }
    Ok(operation)
}

/// Opens Find in Files with the text of the box, whatever the caret is at. The options are the same in both (QUICKFIND-055).
fn open_find_in_files(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let in_box = quick_find.read(app).active_search(app).and_then(DocumentSearch::box_query).map(|query| query.text.clone());
    let text = in_box.unwrap_or_else(|| SharedSearch::last_query(app).text);
    let arguments = CommandArguments::default().with("choice", BoxChoice::TEXT).with("value", text);
    for (command, given) in [(SHOW_FIND_IN_FILES, CommandArguments::default()), (SET_FIND_IN_FILES_CHOICE, arguments)] {
        match CommandDispatcher::run(command, &given, app) {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => {}
            CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => return Err(message),
            CommandOutcome::Unknown => return Err("Find in Files is not there.".to_owned()),
        }
    }
    Ok(())
}

/// Changes `choice` in the open box of the active document.
///
/// # Errors
///
/// Returns that there is no such box.
fn change_choice(quick_find: &Entity<QuickFind>, choice: BoxChoice, app: &mut App) -> Result<(), String> {
    let (_, search) = QuickFind::search_active_document(quick_find, app)?;
    let query = search.read(app).box_query().cloned().ok_or("The box of Quick Find is not open.")?;
    match choice {
        BoxChoice::Text(text) => search.update(app, |this, context| this.look_for(TextQuery { text, ..query }, true, context)),
        // Every open box follows the settings that keep the options.
        BoxChoice::Option(option, is_on) => SharedSearch::keep_option(app, option, is_on),
        BoxChoice::Place(place) => tracing::debug!(place = place.name(), "Quick Find searches there already"),
        BoxChoice::Width(width) => keep_box_width(app, width),
    }
    Ok(())
}
