//! The commands of Find in Files and what they take.

use std::{rc::Rc, str::FromStr};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{
    CHANGE_CLOSED_FILES, CommandAgentNeeds, CommandDispatcher, CommandHandler, DocumentFocus, ListUsedLast, NewText, SelectionChange, SharedSearch,
    StartingCommandHandler, ToolWindowCommandEnablement,
};

use crate::{
    FindInFiles, chosen_part::ChosenPart, file_types::FileTypes, find_in_files::RESULTS_LIST, find_step::StepDirection, look_in::LookIn, refusal::Refusal,
    result_set::ResultSet, results_windows::results_in, search_choices::SearchChoices, search_request::SearchRequest,
};

/// Lists every match (FINDFILES-020).
pub(crate) const FIND_ALL: CommandId = CommandId::new("find-in-files.find-all");
/// Goes to the next match (FINDFILES-023).
pub(crate) const FIND_NEXT: CommandId = CommandId::new("find-in-files.find-next");
/// Goes to the previous match (FINDFILES-023).
pub(crate) const FIND_PREVIOUS: CommandId = CommandId::new("find-in-files.find-previous");
/// Goes to the first match in the next file (FINDFILES-023).
pub(crate) const SKIP_FILE: CommandId = CommandId::new("find-in-files.skip-file");
/// Replaces every match (FINDFILES-051).
pub(crate) const REPLACE_ALL: CommandId = CommandId::new("find-in-files.replace-all");
/// Replaces the selected match and goes to the next one (FINDFILES-050).
pub(crate) const REPLACE_NEXT: CommandId = CommandId::new("find-in-files.replace-next");
/// Runs the search of the results again (FINDFILES-038).
pub(crate) const REFRESH: CommandId = CommandId::new("find-in-files.refresh");
/// Ends what runs (FINDFILES-021).
pub(crate) const STOP: CommandId = CommandId::new("find-in-files.stop");
/// Goes to a result (FINDFILES-034).
pub(crate) const GO_TO_RESULT: CommandId = CommandId::new("find-in-files.go-to-result");
/// Goes to the next result (FINDFILES-035).
pub(crate) const NEXT_RESULT: CommandId = CommandId::new("find-in-files.next-result");
/// Goes to the previous result (FINDFILES-035).
pub(crate) const PREVIOUS_RESULT: CommandId = CommandId::new("find-in-files.previous-result");

/// The key context of both windows of Find in Files, where Stop has the first right to its shortcuts (FINDFILES-021).
pub(crate) const FIND_KEY_CONTEXT: &str = "FindInFiles";

/// When an agent needs a permission for [`REPLACE_ALL`] (FINDFILES-059).
const REPLACE_ACCESS: AgentAccess = AgentAccess::DependsOnState {
    explanation: "It needs the permission Change Closed Files unless it looks in the open documents or in the current one only.",
};

/// The input of the commands that search.
const SEARCH_PARAMETERS: [CommandParameter; 9] = {
    let [text, match_case, match_whole_word, use_regular_expressions] = SharedSearch::PARAMETERS;
    let look_in = CommandParameter {
        name: "lookIn",
        description: "Where to search: entire-solution, current-project, current-directory, all-open-documents or current-document, or the whole paths of one or more folders, separated by ;, where a path with a ; in it stands in double quotes; as the user chose last when left out. The state find-in-files.search says which of the places there are.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let file_types = CommandParameter {
        name: "fileTypes",
        description: "Which files to search: patterns separated by ;, of at most 10000 characters in all. * is any number of characters, also across folders, and ? is one. A pattern with ! before it leaves files out, and one with a folder in it is compared with the path from the searched folder on, such as *.cs;!*\\obj\\*. An empty text means all files; as the user chose last when left out. The current document is searched whatever they are.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let include_miscellaneous_files = CommandParameter {
        name: "includeMiscellaneousFiles",
        description: "Whether open documents that belong to no project are searched with entire-solution: true or false; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let document_part = CommandParameter {
        name: "documentPart",
        description: "What is searched of the active document with current-document: entire-document, current-selection or current-block, which is the declaration or the paragraph around the caret; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let include_subfolders = CommandParameter {
        name: "includeSubfolders",
        description: "Whether the folders below are searched with current-directory or with folders: true or false; as the user chose last when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    [text, match_case, match_whole_word, use_regular_expressions, look_in, file_types, include_miscellaneous_files, include_subfolders, document_part]
};

/// What other features say when they search for themselves, as Quick Find does (QUICKFIND-035).
const FEATURE_PARAMETERS: [CommandParameter; 1] = [CommandParameter {
    name: "isApart",
    description: "Whether the search has nothing to do with the choices in the window Find and Replace: true or false; false when left out. With true, the file types and the open documents of no project that are left out are as Rustide begins with, the results are never added to others unless that is said, and nothing is kept for the next search there.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// What they say besides to go from match to match.
const FEATURE_STEP_PARAMETERS: [CommandParameter; 4] = {
    let [is_apart] = FEATURE_PARAMETERS;
    let start_at = CommandParameter {
        name: "startAt",
        description: "Where in the active document the search begins, as a number of bytes from its start; at the selection when left out, and also when a match is selected.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let move_focus = CommandParameter {
        name: "moveFocus",
        description: "Whether the keyboard focus moves into the document of the match: true or false. It is true when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let goes_in_rounds = CommandParameter {
        name: "goesInRounds",
        description: "Whether the search visits each match once: true or false; false when left out. With true, it goes through an open document from its caret round to its caret, and then through the next one. After the last match the operation ends without one, and the next search begins a new round at the caret of the active document.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    [is_apart, start_at, move_focus, goes_in_rounds]
};

/// What they say besides to list the matches in only a part of the active document (QUICKFIND-017), or in a tool window (QUICKFIND-036).
const FEATURE_LIST_PARAMETERS: [CommandParameter; 4] = {
    let [is_apart] = FEATURE_PARAMETERS;
    let searched_parts = CommandParameter {
        name: "searchedParts",
        description: "The only parts of the active document that are searched, with current-document: the start and the end of each in bytes, such as 7-27,30-35; all of it when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let part_label = CommandParameter { name: "partLabel", description: "What the results call these parts.", kind: ParameterKind::Text, is_required: false };
    let tool_window = CommandParameter {
        name: "toolWindow",
        description: "The identifier of the tool window whose text is searched as the current document, such as output.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    [is_apart, searched_parts, part_label, tool_window]
};

/// What other features say to [`STOP`].
const STOP_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "operation",
    description: "The number of the operation to end, whichever window it is in; what runs in the window that was used last, and the last step, when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`FIND_ALL`].
const FIND_ALL_PARAMETERS: [CommandParameter; 11] = {
    let [text, match_case, match_whole_word, use_regular_expressions, look_in, file_types, include_miscellaneous_files, include_subfolders, document_part] =
        SEARCH_PARAMETERS;
    let append_results = CommandParameter {
        name: "appendResults",
        description: "Whether the results are added to those of a window that is there, behind them and without the lines that it has already: true or false; as the user chose last when left out. While no window is there it does nothing.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    let append_window = CommandParameter {
        name: "appendWindow",
        description: "The number of that window, as the state find-in-files.results-windows lists it; the one that the user chose, or else the one that was used last, when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    };
    [
        text,
        match_case,
        match_whole_word,
        use_regular_expressions,
        look_in,
        file_types,
        include_miscellaneous_files,
        include_subfolders,
        document_part,
        append_results,
        append_window,
    ]
};

/// The input of the commands that replace.
const REPLACE_PARAMETERS: [CommandParameter; 11] = {
    let [text, match_case, match_whole_word, use_regular_expressions, look_in, file_types, include_miscellaneous_files, include_subfolders, document_part] =
        SEARCH_PARAMETERS;
    let [new_text, preserve_case] = NewText::PARAMETERS;
    [
        text,
        new_text,
        match_case,
        match_whole_word,
        use_regular_expressions,
        preserve_case,
        look_in,
        file_types,
        include_miscellaneous_files,
        include_subfolders,
        document_part,
    ]
};

/// The input of [`GO_TO_RESULT`].
const RESULT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "result",
        description: "The id of a result, as the state find-in-files.results lists it, or of a group, as the state find-in-files.results-window does.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "selection",
        description: "What becomes of the other rows: only unselects them, toggle keeps them and turns the row itself around, range selects from the row selected last in another way up to this one and nothing else. It is only when left out. With the other two, and for a group, the row is selected and nothing is opened.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "moveFocus",
        description: "Whether the keyboard focus moves into the document: true or false. It is true when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "onlySelect",
        description: "Whether the row is only selected and nothing is opened, as a right click does: true or false. It is false when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers the commands, which keep `service` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_find_commands(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    register_searches(app, service)?;
    register_replacements(app, service)?;
    let stopped = service.clone();
    let stop: CommandHandler = Rc::new(move |arguments, handler_app| match number_of::<u64>(arguments, "operation")? {
        Some(operation) => stopped.update(handler_app, |find, context| find.stop_operation(operation, context)),
        None => stopped.update(handler_app, FindInFiles::stop),
    });
    let stop_command = Command::new(STOP, "Stop Find")
        .with_feature_parameters(STOP_PARAMETERS)
        .with_shortcut("Alt+F3, S")
        .with_more_shortcuts(&["Ctrl+Break"])
        .with_preferred_context(FIND_KEY_CONTEXT);
    CommandDispatcher::register(app, stop_command, Some(stop))?;
    enable_while(app, STOP, service, |find, set, _| find.can_stop(set));
    let chosen = service.clone();
    let go_to_result: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = arguments.get("result").unwrap_or_default();
        let results = chosen.read(handler_app).used_last().clone();
        let change = selection_change(arguments)?;
        if flag_of(arguments, "onlySelect")? == Some(true) {
            return ResultSet::select_result(&results, id, change, handler_app);
        }
        ResultSet::go_to_result(&results, id, (change, document_focus(arguments)?), handler_app)
    });
    CommandDispatcher::register(app, Command::new(GO_TO_RESULT, "Go to Find Result").with_parameters(RESULT_PARAMETERS), Some(go_to_result))?;
    let neighbors = [(NEXT_RESULT, "Next Find Result", "F8", true), (PREVIOUS_RESULT, "Previous Find Result", "Shift+F8", false)];
    for (id, label, shortcut, is_forward) in neighbors {
        let listed = service.clone();
        let go_to_neighbor: CommandHandler = Rc::new(move |_, handler_app| {
            let results = listed.read(handler_app).used_last().clone();
            ResultSet::go_to_neighbor(&results, is_forward, handler_app)
        });
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut), Some(go_to_neighbor))?;
        enable_while_told(app, id, service, ResultSet::has_results);
        ListUsedLast::share_keys(app, RESULTS_LIST, [id]);
    }
    Ok(())
}

/// Registers `command`, which begins a search, a step or a replacement as `begin` does. When it begins, the reason why an earlier one was refused goes from the
/// status bar, and when it is refused itself, its own reason stands there in place of that (FINDFILES-083).
fn register_beginning(app: &mut App, command: Command, begin: StartingCommandHandler) -> Result<(), CommandError> {
    let begins: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let outcome = begin(arguments, handler_app);
        match &outcome {
            Ok(_) => Refusal::take_back(handler_app),
            Err(reason) => Refusal::note(handler_app, reason.clone()),
        }
        outcome
    });
    CommandDispatcher::register_starting(app, command, begins)
}

/// Registers the commands that start a search.
fn register_searches(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    let steps = [
        (FIND_NEXT, "Find Next in Files", StepDirection::Next),
        (FIND_PREVIOUS, "Find Previous in Files", StepDirection::Previous),
        (SKIP_FILE, "Skip File", StepDirection::SkipFile),
    ];
    let searched = service.clone();
    let find_all: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let request = request_of(&searched, arguments, handler_app)?;
        let append_to = window_to_append_to(&searched, (arguments, request.is_apart), handler_app)?;
        searched.update(handler_app, |find, context| find.find_all(&request, append_to.as_ref(), context))
    });
    register_beginning(
        app,
        Command::new(FIND_ALL, "Find All in Files").with_parameters(&FIND_ALL_PARAMETERS).with_feature_parameters(&FEATURE_LIST_PARAMETERS),
        find_all,
    )?;
    for (id, label, direction) in steps {
        let stepping = service.clone();
        let step: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
            let request = request_of(&stepping, arguments, handler_app)?;
            stepping.update(handler_app, |find, context| find.find_match(&request, direction, context))
        });
        register_beginning(app, Command::new(id, label).with_parameters(&SEARCH_PARAMETERS).with_feature_parameters(&FEATURE_STEP_PARAMETERS), step)?;
    }
    let refreshed = service.clone();
    let refresh: StartingCommandHandler = Rc::new(move |_, handler_app| refreshed.update(handler_app, FindInFiles::refresh));
    register_beginning(app, Command::new(REFRESH, "Refresh Find Results"), refresh)?;
    enable_while(app, REFRESH, service, |_, set, _| set.has_searched());
    Ok(())
}

/// Registers the commands that replace.
fn register_replacements(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    let needs: CommandAgentNeeds = Rc::new(|arguments, needs_app| {
        let look_in = arguments.get("lookIn").map_or_else(|| Ok(SearchChoices::chosen_last(needs_app).look_in), LookIn::from_argument);
        // A place that does not exist is refused by the command itself.
        Ok(if look_in.is_ok_and(|place| place.has_closed_files()) { vec![&CHANGE_CLOSED_FILES] } else { Vec::new() })
    });
    CommandDispatcher::set_agent_needs(app, REPLACE_ALL, needs);
    let replaced = service.clone();
    let replace_all: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let (request, new_text) = (request_of(&replaced, arguments, handler_app)?, NewText::from_arguments(arguments, handler_app)?);
        replaced.update(handler_app, |find, context| find.replace_all(&request, new_text, context))
    });
    let all_command = Command::new(REPLACE_ALL, "Replace All in Files")
        .with_parameters(&REPLACE_PARAMETERS)
        .with_feature_parameters(&FEATURE_PARAMETERS)
        .with_agent_access(REPLACE_ACCESS);
    register_beginning(app, all_command, replace_all)?;
    let stepping = service.clone();
    let replace_next: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let (request, new_text) = (request_of(&stepping, arguments, handler_app)?, NewText::from_arguments(arguments, handler_app)?);
        stepping.update(handler_app, |find, context| find.replace_next(&request, &new_text, context))
    });
    register_beginning(
        app,
        Command::new(REPLACE_NEXT, "Replace Next in Files").with_parameters(&REPLACE_PARAMETERS).with_feature_parameters(&FEATURE_STEP_PARAMETERS),
        replace_next,
    )
}

/// Enables the command `id`, which acts on a window with results, while `condition` holds for `service` and the results there (FINDFILES-073).
pub(crate) fn enable_while(app: &mut App, id: CommandId, service: &Entity<FindInFiles>, condition: fn(&FindInFiles, &ResultSet, &App) -> bool) {
    let asked = service.clone();
    let enablement: ToolWindowCommandEnablement = Rc::new(move |tool_window, enabled_app| {
        let find = asked.read(enabled_app);
        condition(find, results_in(find, tool_window).read(enabled_app), enabled_app)
    });
    CommandDispatcher::set_tool_window_enablement(app, id, enablement);
}

/// Enables the command `id` as [`enable_while`] does while `condition` holds for the results, which tells something of them. For an agent from which they are
/// withheld it is enabled always, and refuses by itself (DEBUGRUN-082).
pub(crate) fn enable_while_told(app: &mut App, id: CommandId, service: &Entity<FindInFiles>, condition: fn(&ResultSet) -> bool) {
    let asked = service.clone();
    let enablement: ToolWindowCommandEnablement = Rc::new(move |tool_window, enabled_app| {
        let set = results_in(asked.read(enabled_app), tool_window).read(enabled_app);
        condition(set) || set.check_reading(enabled_app).is_err()
    });
    CommandDispatcher::set_tool_window_enablement(app, id, enablement);
}

/// Returns what the argument `selection` says becomes of the other rows: they are unselected when it is left out.
fn selection_change(arguments: &CommandArguments) -> Result<SelectionChange, String> {
    let Some(text) = arguments.get("selection") else { return Ok(SelectionChange::Only) };
    SelectionChange::from_name(text).ok_or_else(|| format!("selection must be only, toggle or range, not \"{text}\"."))
}

/// Returns what the argument `moveFocus` says becomes of the focus: it moves into the document when it is left out.
fn document_focus(arguments: &CommandArguments) -> Result<DocumentFocus, String> {
    match arguments.get("moveFocus") {
        None | Some("true") => Ok(DocumentFocus::Moves),
        Some("false") => Ok(DocumentFocus::Stays),
        Some(_) => Err("moveFocus is either true or false.".to_owned()),
    }
}

/// Returns the number that the argument `name` is, or `None` when it is left out.
///
/// # Errors
///
/// Returns that it is none.
fn number_of<N: FromStr>(arguments: &CommandArguments, name: &str) -> Result<Option<N>, String> {
    arguments.get(name).map(|text| text.parse().map_err(|_| format!("{name} is a number, not \"{text}\"."))).transpose()
}

/// Returns what `arguments` ask for, and for the rest what the user chose last in the window of `service`.
///
/// # Errors
///
/// Returns which argument makes no sense, or what is wrong in the box Look in when no argument says where to look (FINDFILES-082).
fn request_of(service: &Entity<FindInFiles>, arguments: &CommandArguments, app: &App) -> Result<SearchRequest, String> {
    let is_apart = flag_of(arguments, "isApart")?.unwrap_or_default();
    let chosen_last = SearchChoices::chosen_last(app);
    let mut base = if is_apart { chosen_last.with_first_files() } else { chosen_last };
    if arguments.get("lookIn").is_none() {
        base.look_in = service.read(app).shown_look_in(app).1?;
    }
    let parts: Option<SearchedParts> = arguments.get("searchedParts").map(str::parse).transpose()?;
    let part = parts.map(|searched| (searched, arguments.get("partLabel").unwrap_or_default().to_owned()));
    Ok(SearchRequest {
        choices: choices_of(arguments, base, app)?,
        is_apart,
        part,
        tool_window: arguments.get("toolWindow").map(str::to_owned),
        names_part: arguments.get("documentPart").is_some(),
        start_at: number_of(arguments, "startAt")?,
        goes_in_rounds: flag_of(arguments, "goesInRounds")?.unwrap_or_default(),
        focus: document_focus(arguments)?,
    })
}

/// Returns what `arguments` choose, and for the rest what is in `choices`.
///
/// # Errors
///
/// Returns which argument makes no sense, or that an agent may not read the text that it would search for.
fn choices_of(arguments: &CommandArguments, mut choices: SearchChoices, app: &App) -> Result<SearchChoices, String> {
    choices.query = SharedSearch::query_with(app, choices.query, arguments)?;
    if let Some(name) = arguments.get("lookIn") {
        choices.look_in = LookIn::from_argument(name)?;
    }
    if let Some(name) = arguments.get("documentPart") {
        choices.document_part = ChosenPart::from_name(name)?;
    }
    if let Some(text) = arguments.get("fileTypes") {
        choices.file_types = FileTypes::new(text);
    }
    if let Some(value) = arguments.get("includeMiscellaneousFiles") {
        choices.should_include_miscellaneous_files = value.parse().map_err(|_| "includeMiscellaneousFiles is either true or false.".to_owned())?;
    }
    if let Some(value) = arguments.get("includeSubfolders") {
        choices.should_include_subfolders = value.parse().map_err(|_| "includeSubfolders is either true or false.".to_owned())?;
    }
    Ok(choices)
}

/// Returns the results of the window to which `arguments` say that those of a search are added, with what the user chose last for what they leave out, or
/// `None` when they have a window of their own. A search that `is_apart` has one unless the arguments say otherwise.
///
/// # Errors
///
/// Returns which argument makes no sense, or that the window is not there.
fn window_to_append_to(
    service: &Entity<FindInFiles>,
    (arguments, is_apart): (&CommandArguments, bool),
    app: &App,
) -> Result<Option<Entity<ResultSet>>, String> {
    let find = service.read(app);
    if !flag_of(arguments, "appendResults")?.unwrap_or(find.should_append && !is_apart) {
        return Ok(None);
    }
    arguments.get("appendWindow").map_or_else(|| Ok(find.window_to_append_to(app)), |number| find.open_set_named(number, app).map(Some))
}

/// Returns whether the argument `name` is on, or `None` when it is left out.
///
/// # Errors
///
/// Returns that it is neither on nor off.
fn flag_of(arguments: &CommandArguments, name: &str) -> Result<Option<bool>, String> {
    let is_on = |text: &str| text.parse().map_err(|_| format!("{name} is either true or false."));
    arguments.get(name).map(is_on).transpose()
}
