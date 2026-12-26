//! The commands of Quick Find and what they take (QUICKFIND-042, QUICKFIND-043).

use std::{iter, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome, CommandParameter, Guarded, ParameterKind,
};
use rustide_editor::place_at_hand;
use rustide_text::ComparedSide;
use rustide_text_search::{MAXIMUM_TEXT_LENGTH, TextPattern, TextQuery};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, MaybeStartingCommandHandler, NewText, SharedSearch, StartingCommandHandler,
};

use crate::{
    box_choice::BoxChoice,
    box_place::FIND_ALL_IN_FILES,
    document_area::without_line_break,
    document_search::{CANNOT_BE_CHANGED, DocumentSearch},
    incremental_commands::register_incremental_commands,
    joined_layout::TextPlace,
    ongoing_work::BoxUsed,
    quick_find::QuickFind,
    quick_find_settings::{keep_box_width, limits_to_selection},
    search_step::{Replacement, ReplacementScope, StepDirection, StepGoal, StepStart},
    wider_search::{find_in_place, list_in_place, replace_all_in_place, replace_next_in_place, stop_outdated_steps},
};

/// Edit > Find and Replace > Quick Find: opens the box (QUICKFIND-001).
const QUICK_FIND: CommandId = CommandId::new("edit.quick-find");
/// Edit > Find and Replace > Quick Replace: opens the box with the row for the new text (QUICKFIND-001).
pub(crate) const QUICK_REPLACE: CommandId = CommandId::new("edit.quick-replace");
/// Replaces the selected match and goes to the next one (QUICKFIND-020).
pub(crate) const REPLACE_NEXT: CommandId = CommandId::new("quick-find.replace-next");
/// Replaces every match (QUICKFIND-021).
pub(crate) const REPLACE_ALL: CommandId = CommandId::new("quick-find.replace-all");
/// Opens Replace in Files with what is in the box (QUICKFIND-055).
pub(crate) const REPLACE_IN_FILES: CommandId = CommandId::new("quick-find.replace-in-files");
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
/// The command of Find in Files that shows its window with the page for replacing.
const SHOW_REPLACE_IN_FILES: CommandId = CommandId::new("edit.replace-in-files");
/// The command of Find in Files that changes what its window shows.
const SET_FIND_IN_FILES_CHOICE: CommandId = CommandId::new("find-in-files.set-choice");

/// Where Esc belongs to the box while the text that it lies over has the focus: after the completion list, and before the carets and the selection
/// (QUICKFIND-004).
const CLOSE_CONTEXT: &str = "QuickFindBox && !CompletionList";

/// Why an agent does nothing with the box while the user searches incrementally, which shows its small form (QUICKFIND-037).
const USER_IS_SEARCHING: &str = "The user is searching in this text just now.";

/// Why no agent runs [`SET_CHOICE`] or changes one of the texts of the box, which that command takes over.
pub(crate) const CHOICES_ARE_THE_USERS: &str =
    "It changes what the user has in the box of Quick Find. Find Next and Replace All take texts and options of their own.";

/// Why no agent runs [`FIND_IN_FILES`] and [`REPLACE_IN_FILES`].
const SEARCH_IS_THE_USERS: &str =
    "It changes what the user has in the window Find and Replace. find-in-files.find-all and find-in-files.replace-all take texts and options of their own.";

/// The input of [`SET_CHOICE`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "choice",
        description: "What to change: text, matchCase, matchWholeWord, useRegularExpressions, place, width, isReplaceShown, newText or preserveCase.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "value",
        description: "What it becomes: any text for text and newText, true or false for the options and for isReplaceShown, the name of a place for place, and a number of pixels for width.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of the commands that replace. The user's new text is that of the box, so only an agent has to give one.
const REPLACE_PARAMETERS: [CommandParameter; 6] = {
    let [text, match_case, match_whole_word, use_regular_expressions] = SharedSearch::PARAMETERS;
    let [new_text, preserve_case] = NewText::PARAMETERS;
    [text, CommandParameter { is_required: false, ..new_text }, match_case, match_whole_word, use_regular_expressions, preserve_case]
};

/// Registers the commands, which keep `quick_find` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_find_commands(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let forms =
        [(Command::new(QUICK_FIND, "Quick Find").with_shortcut("Ctrl+F"), false), (Command::new(QUICK_REPLACE, "Quick Replace").with_shortcut("Ctrl+H"), true)];
    for (command, shows_replace) in forms {
        let (id, opened) = (command.id, quick_find.clone());
        let open: CommandHandler = Rc::new(move |_, handler_app| open_box(&opened, shows_replace, handler_app));
        CommandDispatcher::register(app, command, Some(open))?;
        // Without a text they open the window of Find in Files for the user.
        let enabled: fn(&QuickFind, &App) -> bool = if shows_replace {
            |this, enabled_app| this.text_in_use(enabled_app).is_some() || (!is_for_an_agent(enabled_app) && has_replace_in_files(enabled_app))
        } else {
            |this, enabled_app| this.text_in_use(enabled_app).is_some() || (!is_for_an_agent(enabled_app) && has_find_in_files(enabled_app))
        };
        enable_while(app, id, quick_find, enabled);
    }
    let steps = [
        (Command::new(FIND_NEXT, "Find Next").with_shortcut("F3").with_icon("find-next"), StepDirection::Next),
        (Command::new(FIND_PREVIOUS, "Find Previous").with_shortcut("Shift+F3").with_icon("find-previous"), StepDirection::Previous),
    ];
    for (command, direction) in steps {
        let (id, stepped) = (command.id, quick_find.clone());
        let step: StartingCommandHandler = Rc::new(move |arguments, handler_app| find_match(&stepped, direction, arguments, handler_app));
        CommandDispatcher::register_starting(app, command.with_parameters(&SharedSearch::PARAMETERS), step)?;
        enable_with_a_text(app, id, quick_find);
    }
    let steps_of_selected = [
        (Command::new(FIND_NEXT_SELECTED, "Find Next Selected").with_shortcut("Ctrl+F3"), StepDirection::Next),
        (Command::new(FIND_PREVIOUS_SELECTED, "Find Previous Selected").with_shortcut("Ctrl+Shift+F3"), StepDirection::Previous),
    ];
    for (command, direction) in steps_of_selected {
        let (id, stepped) = (command.id, quick_find.clone());
        let step: StartingCommandHandler = Rc::new(move |_, handler_app| find_selected(&stepped, direction, handler_app));
        CommandDispatcher::register_starting(app, command, step)?;
        enable_with_a_text(app, id, quick_find);
    }
    register_replacements(app, quick_find)?;
    register_box_commands(app, quick_find)?;
    register_incremental_commands(app, quick_find)
}

/// Registers the commands that replace matches in the document.
fn register_replacements(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let replacements = [
        (Command::new(REPLACE_NEXT, "Replace Next").with_icon("replace-next"), ReplacementScope::Selected),
        (Command::new(REPLACE_ALL, "Replace All").with_icon("replace-all"), ReplacementScope::All),
    ];
    for (command, scope) in replacements {
        let (id, replaced) = (command.id, quick_find.clone());
        let replace: StartingCommandHandler = Rc::new(move |arguments, handler_app| replace_matches(&replaced, scope, arguments, handler_app));
        CommandDispatcher::register_starting(app, command.with_parameters(&REPLACE_PARAMETERS), replace)?;
        // A document without a text that can be changed has the buttons disabled (QUICKFIND-022).
        enable_while(app, id, quick_find, QuickFind::can_replace);
    }
    Ok(())
}

/// Registers the commands that the box has besides.
fn register_box_commands(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let listed = quick_find.clone();
    let find_all: MaybeStartingCommandHandler = Rc::new(move |_, handler_app| find_all_matches(&listed, handler_app));
    CommandDispatcher::register_maybe_starting(app, Command::new(FIND_ALL, "Find All").with_icon("search"), find_all)?;
    enable_while(app, FIND_ALL, quick_find, |this, enabled_app| {
        this.text_in_use(enabled_app).is_some() && CommandDispatcher::is_implemented(enabled_app, FIND_ALL_IN_FILES)
    });
    let closed = quick_find.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| close_box(&closed, handler_app));
    let close_command = Command::new(CLOSE, "Close Quick Find").with_shortcut("Esc").with_shortcut_context(CLOSE_CONTEXT).with_icon("close");
    CommandDispatcher::register(app, close_command, Some(close))?;
    enable_while(app, CLOSE, quick_find, |this, enabled_app| this.search_in_use(enabled_app).is_some_and(|search| search.box_query().is_some()));
    let changed = quick_find.clone();
    let set_choice: CommandHandler = Rc::new(move |arguments, handler_app| {
        let (name, value) = (arguments.get("choice").unwrap_or_default(), arguments.get("value").unwrap_or_default());
        change_choice(&changed, BoxChoice::from_arguments(name, value)?, handler_app)
    });
    let set_command = Command::new(SET_CHOICE, "Set Quick Find Choice")
        .with_parameters(CHOICE_PARAMETERS)
        .with_agent_access(AgentAccess::UserOnly { reason: CHOICES_ARE_THE_USERS });
    CommandDispatcher::register(app, set_command, Some(set_choice))?;
    let (searched, replaced) = (quick_find.clone(), quick_find.clone());
    let find_in_files: CommandHandler = Rc::new(move |_, handler_app| open_find_in_files(&searched, handler_app));
    let replace_in_files: CommandHandler = Rc::new(move |_, handler_app| open_replace_in_files(&replaced, handler_app));
    for (id, label, handler) in [(FIND_IN_FILES, "Find In Files...", find_in_files), (REPLACE_IN_FILES, "Replace In Files...", replace_in_files)] {
        let command = Command::new(id, label).with_agent_access(AgentAccess::UserOnly { reason: SEARCH_IS_THE_USERS });
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    enable_while(app, FIND_IN_FILES, quick_find, |_, enabled_app| has_find_in_files(enabled_app));
    enable_while(app, REPLACE_IN_FILES, quick_find, |_, enabled_app| has_replace_in_files(enabled_app));
    Ok(())
}

/// Returns whether Find in Files is there, with a window that can be opened.
pub(crate) fn has_find_in_files(app: &App) -> bool {
    CommandDispatcher::is_implemented(app, SHOW_FIND_IN_FILES)
}

/// Returns whether Find in Files is there, with a page for replacing that can be opened.
pub(crate) fn has_replace_in_files(app: &App) -> bool {
    CommandDispatcher::is_implemented(app, SHOW_REPLACE_IN_FILES)
}

/// Enables the command `id` while there is a text to search.
pub(crate) fn enable_with_a_text(app: &mut App, id: CommandId, quick_find: &Entity<QuickFind>) {
    enable_while(app, id, quick_find, |this, enabled_app| this.text_in_use(enabled_app).is_some());
}

/// Enables the command `id` while `condition` holds for `quick_find`.
fn enable_while(app: &mut App, id: CommandId, quick_find: &Entity<QuickFind>, condition: fn(&QuickFind, &App) -> bool) {
    let asked = quick_find.clone();
    let enablement: CommandEnablement = Rc::new(move |enabled_app| condition(asked.read(enabled_app), enabled_app));
    CommandDispatcher::set_enablement(app, id, enablement);
}

/// Returns whether an agent is behind what happens now.
pub(crate) fn is_for_an_agent(app: &App) -> bool {
    matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_))
}

/// Returns the text that is selected where `search` looks or the word at the caret there, and where that begins and ends. Of one whole line it is that without
/// the line break (QUICKFIND-034). It can be in a removed line (COMPARE-053). Out of a sensitive output or a closed file it comes with what an agent needs to
/// read that (DEBUGRUN-082, MCPOPTIONS-054).
fn text_at_caret(search: &DocumentSearch, app: &App) -> Option<(Guarded<String>, [TextPlace; 2])> {
    let (surface, selected) = search.selected_text(app)?;
    let text = surface.text_snapshot(app)?;
    let side = if surface.id() == search.surface.id() { ComparedSide::Right } else { ComparedSide::Left };
    let in_line = without_line_break(&text, &selected);
    let place = place_at_hand(&text, (text.position_of(in_line.start), text.position_of(in_line.end)), MAXIMUM_TEXT_LENGTH)?;
    let ends = [place.start, place.end].map(|offset| TextPlace { side, offset });
    Some((Guarded::new(text.text_in(place).ok()?.into_owned(), search.text.needs(app)), ends))
}

/// Returns whether the caret is at the end of the text of a tool window, with nothing selected. An output that follows its end has it there without anybody
/// having put it at the last word, so the search begins behind that word and not at it (QUICKFIND-036).
fn is_at_end_of_tool_window(search: &DocumentSearch, app: &App) -> bool {
    let end = search.surface.text_snapshot(app).map(|text| text.length());
    search.text.tool_window().is_some() && end.is_some() && search.surface.selected_range(app).map(|selected| selected.start) == end
}

/// Opens the box of the text in use (QUICKFIND-003, QUICKFIND-036), in the form that `shows_replace` says (QUICKFIND-023). For an agent it is not filled from
/// the editor and does not get the focus, and one that is open stays as it is (QUICKFIND-044). Without a text the user gets the window of Find in Files, on the
/// page that fits (QUICKFIND-001).
fn open_box(quick_find: &Entity<QuickFind>, shows_replace: bool, app: &mut App) -> Result<(), String> {
    let is_user = !is_for_an_agent(app);
    if is_user && quick_find.read(app).text_in_use(app).is_none() {
        return show_in_find_in_files(if shows_replace { SHOW_REPLACE_IN_FILES } else { SHOW_FIND_IN_FILES }, [], app);
    }
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    // A command of the user has ended that search.
    if search.read(app).incremental.is_some() {
        return Err(USER_IS_SEARCHING.to_owned());
    }
    if !is_user && search.read(app).box_query().is_some() {
        return Ok(());
    }
    let begins_with_selection = is_user && limits_to_selection(app) && search.read(app).has_selected_lines(app);
    let fills = is_user && !begins_with_selection && SharedSearch::fills_from_editor(app);
    let at_caret = if fills { text_at_caret(search.read(app), app) } else { None };
    let at_caret = at_caret.map(|(text, ends)| (SharedSearch::note_withheld(app, &text), ends));
    // An open box keeps its own text where the editor has none for it (QUICKFIND-006).
    let last = search.read(app).box_query().cloned().unwrap_or_else(|| SharedSearch::last_query(app));
    let (query, start) = match at_caret {
        Some((text, [start, _])) => (with_text(&last, text), (!is_at_end_of_tool_window(search.read(app), app)).then_some(start)),
        None => (last, None),
    };
    let place = search.read(app).place_to_open(begins_with_selection, quick_find.read(app).last_place(), app);
    if begins_with_selection && search.read(app).text.path().is_some() {
        quick_find.update(app, |this, _| this.keep_place(place));
    }
    search.update(app, |this, context| {
        this.open_in(place, (query, start), is_user, context);
        this.show_replace(shows_replace, context);
    });
    stop_outdated_steps(quick_find, app);
    Ok(())
}

/// Closes the box of the text in use. Its text becomes the one that was searched for last (QUICKFIND-005), unless it is an agent that closes it.
fn close_box(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    if search.read(app).incremental.is_some() {
        return Err(USER_IS_SEARCHING.to_owned());
    }
    let query = search.read(app).box_query().cloned().ok_or("The box of Quick Find is not open.")?;
    let is_user = !is_for_an_agent(app);
    if is_user {
        SharedSearch::keep_text(app, query.map(|closed| closed.text));
    }
    search.update(app, |this, context| this.close(is_user, context));
    stop_outdated_steps(quick_find, app);
    Ok(())
}

/// Goes to a match of what `arguments` say, and for the rest of what is in the box or was searched for last. It returns the number of the operation. What an
/// agent looks for changes nothing that the user has, and stays in the document whatever place the box has (QUICKFIND-035).
fn find_match(quick_find: &Entity<QuickFind>, direction: StepDirection, arguments: &CommandArguments, app: &mut App) -> Result<u64, String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    let in_box = search.read(app).box_query().cloned();
    let query = SharedSearch::query_with(app, in_box.unwrap_or_else(|| SharedSearch::last_query(app)), arguments)?;
    let pattern = SharedSearch::pattern_of(app, &query)?;
    if is_for_an_agent(app) {
        return Ok(start_step(quick_find, &search, select(direction), (query, pattern, StepStart::Caret), app));
    }
    SharedSearch::keep_text(app, query.clone().map(|wanted| wanted.text));
    SharedSearch::keep_options(app, query.unguarded());
    direction.keep(app);
    search.update(app, |this, context| {
        this.renew_lost_block(context);
        this.look_for(query.clone(), false, context);
    });
    if let Some(place) = search.read(app).place().filter(|place| place.is_wider()) {
        return find_in_place(quick_find, &search, direction, (query, place), app);
    }
    let start = if search.read(app).box_query().is_some() { StepStart::Box } else { StepStart::Caret };
    Ok(start_step(quick_find, &search, select(direction), (query, pattern, start), app))
}

/// Replaces the matches that `scope` says of what `arguments` say, and for the rest of what is in the box, and returns the number of the operation. The user
/// can only replace with a new text that is on the screen (QUICKFIND-023). An agent has to give one, needs no box, and changes nothing that the user has in it.
fn replace_matches(quick_find: &Entity<QuickFind>, scope: ReplacementScope, arguments: &CommandArguments, app: &mut App) -> Result<u64, String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    let in_box = search.read(app).box_query().cloned();
    let query = SharedSearch::query_with(app, in_box.unwrap_or_else(|| SharedSearch::last_query(app)), arguments)?;
    if search.read(app).text.path().is_none() {
        return Err(CANNOT_BE_CHANGED.to_owned());
    }
    let is_agent = is_for_an_agent(app);
    let new_text = if is_agent {
        NewText::from_arguments(arguments, app)?
    } else {
        let shown = search.read(app).replace_look(app).filter(|look| look.is_shown);
        shown.ok_or("The box of Quick Find does not show a new text. Open it with Quick Replace.")?.new_text.with(arguments)?
    };
    let pattern = SharedSearch::pattern_of(app, &query)?;
    new_text.check()?;
    if !is_agent {
        SharedSearch::keep_text(app, query.clone().map(|wanted| wanted.text));
        SharedSearch::keep_options(app, query.unguarded());
        NewText::keep_preserve_case(app, new_text.should_preserve_case);
        search.update(app, |this, context| {
            this.renew_lost_block(context);
            this.look_for(query.clone(), false, context);
            this.set_new_text(new_text.text.clone(), context);
        });
        if let Some(place) = search.read(app).place().filter(|place| place.is_wider()) {
            NewText::keep_text(app, &new_text.text);
            return match scope {
                ReplacementScope::Selected => replace_next_in_place(quick_find, &search, &new_text, (query, place), app),
                ReplacementScope::All => replace_all_in_place(quick_find, &search, &new_text, (query, place), app),
            };
        }
    }
    let goal = |operation, origin| StepGoal::Replace(Box::new(Replacement { operation, origin, new_text: new_text.for_query(query.unguarded()), scope }));
    let start = if is_agent { StepStart::Caret } else { StepStart::Box };
    Ok(start_step(quick_find, &search, goal, (query.clone(), pattern, start), app))
}

/// Goes to the next or previous place with the text that is selected, or the word at the caret, as the options say, but never as an expression (QUICKFIND-012).
/// It returns the number of the operation.
fn find_selected(quick_find: &Entity<QuickFind>, direction: StepDirection, app: &mut App) -> Result<u64, String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    let Some((text, [start, end])) = text_at_caret(search.read(app), app) else {
        // That there is nothing tells something of a sensitive output.
        let reason = "Nothing in a single line is selected, and there is no word at the caret.".to_owned();
        let guarded = Guarded::new(reason, search.read(app).text.needs(app));
        return Err(CommandDispatcher::reason_for(app, guarded));
    };
    let searched_text = search.read(app).surface_of(start.side).and_then(|surface| surface.text_snapshot(app));
    let version = searched_text.map_or_default(|snapshot| snapshot.version());
    let known = if is_for_an_agent(app) { text } else { SharedSearch::note_withheld(app, &text) };
    let chosen = with_text(&SharedSearch::last_query(app), known);
    let query = chosen.clone().map(|wanted| TextQuery { should_use_expressions: false, ..wanted });
    let pattern = SharedSearch::pattern_of(app, &query)?;
    if !is_for_an_agent(app) {
        SharedSearch::keep_text(app, chosen.clone().map(|wanted| wanted.text));
        search.update(app, |this, context| this.look_for(chosen, false, context));
    }
    Ok(start_step(quick_find, &search, select(direction), (query, pattern, StepStart::Beside(start.side, start.offset..end.offset, version)), app))
}

/// Returns what makes the goal of a step that selects the match in `direction`, of the number of its operation and whoever asks for it.
fn select(direction: StepDirection) -> impl FnOnce(u64, CommandOrigin) -> StepGoal {
    move |operation, origin| StepGoal::Select { operation, direction, origin, replacement_count: None }
}

/// Starts the step with `goal`, which gets the number of its operation and who asks for it, in `search`, for a query with its pattern and where it begins. It
/// returns the number of the operation.
fn start_step(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    goal: impl FnOnce(u64, CommandOrigin) -> StepGoal,
    (query, pattern, start): (Guarded<TextQuery>, TextPattern, StepStart),
    app: &mut App,
) -> u64 {
    let operation = quick_find.update(app, |this, _| this.next_operation());
    let made = goal(operation, CommandDispatcher::origin(app));
    search.update(app, |this, context| this.add_step(made, (query, pattern), start, context));
    operation
}

/// Lists the matches in the place of the box in the results of Find in Files (QUICKFIND-017), and returns the number of that operation if there is one. For an
/// agent it is always the document.
fn find_all_matches(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<Option<u64>, String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    let in_box = search.read(app).box_query().cloned();
    let query = SharedSearch::query_with(app, in_box.unwrap_or_else(|| SharedSearch::last_query(app)), &CommandArguments::default())?;
    SharedSearch::pattern_of(app, &query)?;
    if !is_for_an_agent(app) {
        search.update(app, DocumentSearch::renew_lost_block);
    }
    let of_box = if is_for_an_agent(app) { None } else { search.read(app).place() };
    let operation = list_in_place(quick_find, &search, (query.clone(), of_box.unwrap_or_else(|| search.read(app).text.whole())), app)?;
    if !is_for_an_agent(app) {
        SharedSearch::keep_text(app, query.map(|wanted| wanted.text));
    }
    Ok(operation)
}

/// Opens Find in Files with the text of the box, whatever the caret is at. The options are the same in both (QUICKFIND-055).
fn open_find_in_files(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let in_box = quick_find.read(app).search_in_use(app).and_then(DocumentSearch::box_query).cloned();
    let query = in_box.unwrap_or_else(|| SharedSearch::last_query(app));
    show_in_find_in_files(SHOW_FIND_IN_FILES, [(BoxChoice::TEXT, query.map(|wanted| wanted.text))], app)
}

/// Opens the page for replacing of Find in Files with both texts of the box (QUICKFIND-055).
fn open_replace_in_files(quick_find: &Entity<QuickFind>, app: &mut App) -> Result<(), String> {
    let search = quick_find.read(app).search_in_use(app);
    let in_box = search.and_then(|open_search| Some((open_search.box_query()?.clone(), open_search.replace_look(app)?.new_text.text)));
    let (query, new_text) = in_box.unwrap_or_else(|| (SharedSearch::last_query(app), NewText::chosen_last(app).text));
    let texts = [(BoxChoice::TEXT, query.map(|wanted| wanted.text)), (BoxChoice::NEW_TEXT, Guarded::open(new_text))];
    show_in_find_in_files(SHOW_REPLACE_IN_FILES, texts, app)
}

/// Opens the window of Find in Files with its command `show`, and puts `texts` into it, each with the name of its choice. An open text is no change of the one
/// that the window shows, so that one is emptied first, and nothing is compared with it (DEBUGRUN-082).
///
/// # Errors
///
/// Returns why that did not work.
fn show_in_find_in_files(show: CommandId, texts: impl IntoIterator<Item = (&'static str, Guarded<String>)>, app: &mut App) -> Result<(), String> {
    let choice_of = |choice, text| (SET_FIND_IN_FILES_CHOICE, CommandArguments::default().with("choice", choice).with_guarded("value", text));
    let choices = texts.into_iter().flat_map(|(choice, text)| {
        let emptied = (choice == BoxChoice::TEXT && text.needs().is_empty()).then(|| choice_of(choice, Guarded::default()));
        emptied.into_iter().chain(iter::once(choice_of(choice, text)))
    });
    for (command, given) in iter::once((show, CommandArguments::default())).chain(choices) {
        match CommandDispatcher::run(command, &given, app) {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => {}
            CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => return Err(message),
            CommandOutcome::Unknown => return Err("Find in Files is not there.".to_owned()),
        }
    }
    Ok(())
}

/// Returns `query` with `text` in place of its own, and what an agent needs to read that.
fn with_text(query: &Guarded<TextQuery>, text: Guarded<String>) -> Guarded<TextQuery> {
    text.map(|wanted| TextQuery { text: wanted, ..query.unguarded().clone() })
}

/// Changes `choice` in the open box of the text in use.
///
/// # Errors
///
/// Returns that there is no such box, that the place is not offered, or that nothing can be replaced there.
fn change_choice(quick_find: &Entity<QuickFind>, choice: BoxChoice, app: &mut App) -> Result<(), String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    if search.read(app).incremental.is_some() {
        let BoxChoice::Text(text) = choice else { return Err("The small form of the box has only a text.".to_owned()) };
        search.update(app, |this, context| this.search_incrementally(text, context));
        return Ok(());
    }
    let query = search.read(app).box_query().cloned().ok_or("The box of Quick Find is not open.")?;
    if search.read(app).text.path().is_none() && matches!(choice, BoxChoice::NewText(_) | BoxChoice::PreserveCase(_)) {
        return Err(CANNOT_BE_CHANGED.to_owned());
    }
    if matches!(choice, BoxChoice::Text(_) | BoxChoice::Option(..) | BoxChoice::Place(_)) {
        SharedSearch::take_message_back(app);
    }
    search.update(app, |_, context| context.emit(BoxUsed));
    match choice {
        BoxChoice::Text(text) => {
            let typed = SharedSearch::take_typed_text(app, &query.with_value(query.unguarded().text.clone()), text);
            search.update(app, |this, context| this.look_for(with_text(&query, typed), true, context));
        }
        // Every open box follows the settings that keep the options.
        BoxChoice::Option(option, is_on) => SharedSearch::keep_option(app, option, is_on),
        BoxChoice::NewText(text) => search.update(app, |this, context| this.set_new_text(text, context)),
        BoxChoice::PreserveCase(is_on) => NewText::keep_preserve_case(app, is_on),
        BoxChoice::ReplaceShown(is_shown) => search.update(app, |this, context| this.show_replace(is_shown, context)),
        BoxChoice::Place(place) => {
            if !search.read(app).offered_places(app).contains(&place) {
                return Err(format!("\"{}\" is not there to search in.", place.label()));
            }
            if search.read(app).text.path().is_some() {
                quick_find.update(app, |this, _| this.keep_place(place));
            }
            search.update(app, |this, context| this.set_place(place, context));
        }
        BoxChoice::Width(width) => keep_box_width(app, width),
    }
    stop_outdated_steps(quick_find, app);
    Ok(())
}
