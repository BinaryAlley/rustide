//! The commands of Find in Files and what they take.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandEnablement, CommandHandler, StartingCommandHandler};

use crate::{FindInFiles, find_step::StepDirection, look_in::LookIn, search_choices::SearchChoices};

/// Lists every match (FINDFILES-020).
const FIND_ALL: CommandId = CommandId::new("find-in-files.find-all");
/// Goes to the next match (FINDFILES-023).
const FIND_NEXT: CommandId = CommandId::new("find-in-files.find-next");
/// Goes to the previous match (FINDFILES-023).
const FIND_PREVIOUS: CommandId = CommandId::new("find-in-files.find-previous");
/// Goes to the first match in the next file (FINDFILES-023).
const SKIP_FILE: CommandId = CommandId::new("find-in-files.skip-file");
/// Runs the search of the results again (FINDFILES-038).
const REFRESH: CommandId = CommandId::new("find-in-files.refresh");
/// Ends what runs (FINDFILES-021).
const STOP: CommandId = CommandId::new("find-in-files.stop");
/// Goes to a result (FINDFILES-034).
const GO_TO_RESULT: CommandId = CommandId::new("find-in-files.go-to-result");
/// Goes to the next result (FINDFILES-035).
const NEXT_RESULT: CommandId = CommandId::new("find-in-files.next-result");
/// Goes to the previous result (FINDFILES-035).
const PREVIOUS_RESULT: CommandId = CommandId::new("find-in-files.previous-result");

/// The input of the commands that search.
const SEARCH_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "text",
        description: "The text to search for; the one that was searched for last when left out.",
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
    CommandParameter {
        name: "lookIn",
        description: "Where to search: entire-solution, current-project, current-directory, all-open-documents or current-document; as the user chose last when left out. The state find-in-files.search says which of them there are.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`GO_TO_RESULT`].
const RESULT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "result",
    description: "The id of a result, as the state find-in-files.results lists it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Registers the commands, which keep `service` alive.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_find_commands(app: &mut App, service: &Entity<FindInFiles>) -> Result<(), CommandError> {
    register_searches(app, service)?;
    let stopped = service.clone();
    let stop: CommandHandler = Rc::new(move |_, handler_app| stopped.update(handler_app, FindInFiles::stop));
    CommandDispatcher::register(app, Command::new(STOP, "Stop Find"), Some(stop))?;
    enable_while(app, STOP, service, FindInFiles::is_running);
    let chosen = service.clone();
    let go_to_result: CommandHandler = Rc::new(move |arguments, handler_app| {
        let id = arguments.get("result").unwrap_or_default();
        FindInFiles::go_to_result(&chosen, id, handler_app)
    });
    CommandDispatcher::register(app, Command::new(GO_TO_RESULT, "Go to Find Result").with_parameters(RESULT_PARAMETERS), Some(go_to_result))?;
    for (id, label, is_forward) in [(NEXT_RESULT, "Next Find Result", true), (PREVIOUS_RESULT, "Previous Find Result", false)] {
        let listed = service.clone();
        let go_to_neighbor: CommandHandler = Rc::new(move |_, handler_app| FindInFiles::go_to_neighbor(&listed, is_forward, handler_app));
        CommandDispatcher::register(app, Command::new(id, label), Some(go_to_neighbor))?;
        enable_while(app, id, service, FindInFiles::has_results);
    }
    Ok(())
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
        let choices = choices_of(arguments, handler_app)?;
        searched.update(handler_app, |find, context| find.find_all(choices, context))
    });
    CommandDispatcher::register_starting(app, Command::new(FIND_ALL, "Find All in Files").with_parameters(SEARCH_PARAMETERS), find_all)?;
    for (id, label, direction) in steps {
        let stepping = service.clone();
        let step: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
            let choices = choices_of(arguments, handler_app)?;
            stepping.update(handler_app, |find, context| find.find_match(choices, direction, context))
        });
        CommandDispatcher::register_starting(app, Command::new(id, label).with_parameters(SEARCH_PARAMETERS), step)?;
    }
    let refreshed = service.clone();
    let refresh: StartingCommandHandler = Rc::new(move |_, handler_app| refreshed.update(handler_app, FindInFiles::refresh));
    CommandDispatcher::register_starting(app, Command::new(REFRESH, "Refresh Find Results"), refresh)?;
    enable_while(app, REFRESH, service, FindInFiles::has_searched);
    Ok(())
}

/// Enables the command `id` while `condition` holds for `service`.
fn enable_while(app: &mut App, id: CommandId, service: &Entity<FindInFiles>, condition: fn(&FindInFiles) -> bool) {
    let asked = service.clone();
    let enablement: CommandEnablement = Rc::new(move |enabled_app| condition(asked.read(enabled_app)));
    CommandDispatcher::set_enablement(app, id, enablement);
}

/// Returns what `arguments` choose, and for the rest what the user chose last.
///
/// # Errors
///
/// Returns which argument makes no sense.
fn choices_of(arguments: &CommandArguments, app: &App) -> Result<SearchChoices, String> {
    let mut choices = SearchChoices::chosen_last(app);
    if let Some(text) = arguments.get("text") {
        text.clone_into(&mut choices.query.text);
    }
    let query = &mut choices.query;
    for (name, option) in [
        ("matchCase", &mut query.should_match_case),
        ("matchWholeWord", &mut query.should_match_whole_word),
        ("useRegularExpressions", &mut query.should_use_expressions),
    ] {
        match arguments.get(name) {
            Some("true") => *option = true,
            Some("false") => *option = false,
            Some(_) => return Err(format!("{name} is either true or false.")),
            None => {}
        }
    }
    if let Some(name) = arguments.get("lookIn") {
        choices.look_in = LookIn::from_name(name).ok_or_else(|| format!("There is no place to look in called \"{name}\"."))?;
    }
    Ok(choices)
}
