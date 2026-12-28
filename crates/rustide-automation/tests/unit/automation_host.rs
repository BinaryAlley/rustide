//! Unit tests for answering automation requests.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{
    AgentAccess, AgentPermission, Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome, CommandParameter, ParameterKind, PermissionNeed,
};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, Question, QuestionAnswer, QuestionKind, QuestionService, StatePart, StateRegistry, StatusMessage,
    register_question_commands,
};
use serde_json::{Value, json};

use crate::{
    AgentAccessDescription, ArgumentValues, AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType,
    PermissionDescription, RunOutcome, StateDescription, answer_request,
};

/// Answers `request` as [`answer_request`] does, with the permissions on that `is_on` says are, of those that a command needs.
fn answer_request_with(request: AutomationRequest, is_on: &dyn Fn(&AgentPermission) -> bool, app: &mut gpui::App) -> AutomationResponse {
    let arguments = match &request {
        AutomationRequest::RunCommand { arguments, .. } => arguments.clone().into_iter().collect(),
        AutomationRequest::ListCommands | AutomationRequest::ListStates | AutomationRequest::ReadState { .. } => CommandArguments::default(),
    };
    let needs_of = |command: &Command| match command.agent_access {
        AgentAccess::NeedsPermissions(needs) => needs.iter().map(PermissionNeed::permission).collect(),
        AgentAccess::DependsOnState { .. } => CommandDispatcher::agent_needs(app, command, &arguments).unwrap_or_default(),
        AgentAccess::Harmless | AgentAccess::UserOnly { .. } => Vec::new(),
    };
    let needed = CommandDispatcher::commands(app);
    let names_on = needed.iter().flat_map(needs_of).filter(|permission| is_on(permission)).map(|permission| permission.name).collect();
    CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| answer_request(request, agent_app))
}

/// The parameters of the test command: an optional path.
const PATH_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "path", description: "A path.", kind: ParameterKind::Path, is_required: false }];

/// Registers the commands and state the tests use.
fn register(app: &mut gpui::App) -> Result<(), String> {
    let handler: CommandHandler = Rc::new(|arguments, handler_app| {
        if arguments.get("path") == Some("/refused") {
            return Err("refused".to_owned());
        }
        StatusMessage::set(handler_app, "Done");
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CommandId::new("test.run"), "Run").with_shortcut("F5").with_parameters(PATH_PARAMETERS), Some(handler))
        .map_err(|error| error.to_string())?;
    CommandDispatcher::register(app, Command::new(CommandId::new("test.later"), "Later").not_implemented(), None).map_err(|error| error.to_string())?;
    StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!({ "answer": 42 }))).map_err(str::to_owned)
}

/// Covers NOTDONE-005: an agent can give the argument that a command needs so far, so the command is described to it as one that works.
#[test]
fn answer_request_when_a_command_works_only_with_an_argument_should_describe_it_as_implemented() {
    // Arrange
    let context = TestAppContext::single();
    let command = Command::new(CommandId::new("test.rename"), "Rename...").with_parameters(PATH_PARAMETERS).implemented_only_with("path");
    context.update(|app| CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");

    // Act
    let commands = context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let is_implemented = match commands {
        AutomationResponse::Commands { commands } => commands.first().map(|command| command.is_implemented),
        _ => None,
    };
    assert_eq!(is_implemented, Some(true));
}

#[test]
fn answer_request_when_listing_should_describe_commands_and_states() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");

    // Act
    let commands = context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let states = context.update(|app| answer_request(AutomationRequest::ListStates, app));

    // Assert
    assert_eq!(
        commands,
        AutomationResponse::Commands {
            commands: vec![
                CommandDescription {
                    id: "test.later".to_owned(),
                    label: "Later".to_owned(),
                    shortcut: None,
                    is_implemented: false,
                    parameters: Vec::new(),
                    agent_access: AgentAccessDescription::Harmless,
                    result_note: None,
                },
                CommandDescription {
                    id: "test.run".to_owned(),
                    label: "Run".to_owned(),
                    shortcut: Some("F5".to_owned()),
                    is_implemented: true,
                    parameters: vec![ParameterDescription {
                        name: "path".to_owned(),
                        description: "A path.".to_owned(),
                        parameter_type: ParameterType::Path,
                        is_required: false
                    }],
                    agent_access: AgentAccessDescription::Harmless,
                    result_note: None,
                },
            ],
        }
    );
    assert_eq!(
        states,
        AutomationResponse::States { states: vec![StateDescription { id: "test.state".to_owned(), description: "A state.".to_owned(), is_long: false }] }
    );
}

/// Covers FILECMD-045: agents see where a command says that its result is read.
#[test]
fn answer_request_when_a_command_says_where_its_result_is_read_should_pass_that_on() {
    // Arrange
    let context = TestAppContext::single();
    let command = Command::new(CommandId::new("test.save"), "Save").with_result_note("Read the state test.saves.");
    context.update(|app| CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");

    // Act
    let listed = context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let AutomationResponse::Commands { commands } = &listed else { panic!("unexpected response: {listed:?}") };
    let notes: Vec<Option<&str>> = commands.iter().map(|described| described.result_note.as_deref()).collect();
    assert_eq!(notes, [Some("Read the state test.saves.")]);
    let text = serde_json::to_string(&listed).expect("responses can be written");
    assert_eq!(serde_json::from_str::<AutomationResponse>(&text).ok(), Some(listed));
}

#[test]
fn answer_request_when_running_commands_should_report_each_outcome() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");
    let run = |command: &str, arguments: &[(&str, &str)]| AutomationRequest::RunCommand {
        command: command.to_owned(),
        arguments: arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<BTreeMap<_, _>>(),
    };

    // Act
    let completed = context.update(|app| answer_request(run("test.run", &[]), app));
    let failed = context.update(|app| answer_request(run("test.run", &[("path", "/refused")]), app));
    let unknown_argument = context.update(|app| answer_request(run("test.run", &[("colour", "red")]), app));
    let not_implemented = context.update(|app| answer_request(run("test.later", &[]), app));
    let unknown = context.update(|app| answer_request(run("test.missing", &[]), app));

    // Assert
    assert_eq!(completed, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Done".to_owned() } });
    assert_eq!(failed, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message: "refused".to_owned() } });
    assert!(matches!(unknown_argument, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains("colour")));
    assert_eq!(
        not_implemented,
        AutomationResponse::CommandRun { outcome: RunOutcome::NotImplemented { message: "Later is not available in Rustide yet.".to_owned() } }
    );
    assert_eq!(unknown, AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand });
}

/// Covers AGENTS.md rule 63: an input that only features give is neither offered to an agent nor taken from one.
#[test]
fn answer_request_when_an_input_is_only_for_features_should_refuse_it() {
    // Arrange
    let context = TestAppContext::single();
    context
        .update(|app| {
            let command = Command::new(CommandId::new("test.search"), "Search").with_feature_parameters(PATH_PARAMETERS);
            CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))
        })
        .expect("the id is new");
    let arguments = BTreeMap::from([("path".to_owned(), "/a".to_owned())]);

    // Act
    let listed = context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let run = context.update(|app| answer_request(AutomationRequest::RunCommand { command: "test.search".to_owned(), arguments: arguments.clone() }, app));
    let by_a_feature = context.update(|app| CommandDispatcher::run(CommandId::new("test.search"), &arguments.into_iter().collect(), app));

    // Assert
    assert!(matches!(listed, AutomationResponse::Commands { commands } if commands.iter().all(|command| command.parameters.is_empty())));
    assert!(matches!(run, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains("path")));
    assert_eq!(by_a_feature, CommandOutcome::Completed);
}

#[test]
fn answer_request_when_reading_states_should_return_the_value_or_an_error() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");

    // Act
    let known = context.update(|app| answer_request(AutomationRequest::ReadState { state: "test.state".to_owned(), start: None, count: None }, app));
    let unknown = context.update(|app| answer_request(AutomationRequest::ReadState { state: "test.missing".to_owned(), start: None, count: None }, app));

    // Assert
    assert_eq!(known, AutomationResponse::State { state: "test.state".to_owned(), value: json!({ "answer": 42 }) });
    assert!(matches!(unknown, AutomationResponse::Error { message } if message.contains("test.missing")));
}

/// The number of items of the long state the tests use.
const ITEM_COUNT: usize = 2_500;

/// Registers the long state `test.long`, whose items are the numbers up to [`ITEM_COUNT`], and the whole state `test.whole`. Returns how often the long state
/// was read and how many of its items were made.
fn register_long_state(app: &mut gpui::App) -> Rc<RefCell<(usize, usize)>> {
    let work: Rc<RefCell<(usize, usize)>> = Rc::default();
    let done = Rc::clone(&work);
    let reader = Rc::new(move |_: &gpui::App, part: StatePart| {
        let items: Vec<usize> = (0..ITEM_COUNT).skip(part.start()).take(part.count()).collect();
        let (reads, made) = *done.borrow();
        *done.borrow_mut() = (reads + 1, made + items.len());
        json!({ "items": items, "itemCount": ITEM_COUNT, "firstItem": part.start() })
    });
    StateRegistry::register_long(app, "test.long", "A long state.", reader).expect("the id is new");
    StateRegistry::register(app, "test.whole", "A whole state.", Rc::new(|_| json!({ "answer": 42 }))).expect("the id is new");
    work
}

/// Returns the request for the part of the state `state` that begins at `start` and holds `count` items.
fn read_part(state: &str, start: Option<usize>, count: Option<usize>) -> AutomationRequest {
    AutomationRequest::ReadState { state: state.to_owned(), start, count }
}

/// Covers LONGSTATE-040.
#[test]
fn answer_request_when_listing_states_should_say_which_are_long() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_long_state);

    // Act
    let states = context.update(|app| answer_request(AutomationRequest::ListStates, app));

    // Assert
    let expected = [("test.long", "A long state.", true), ("test.whole", "A whole state.", false)];
    let expected = expected.map(|(id, description, is_long)| StateDescription { id: id.to_owned(), description: description.to_owned(), is_long });
    assert_eq!(states, AutomationResponse::States { states: expected.to_vec() });
}

/// Covers LONGSTATE-010 to LONGSTATE-013, and LONGSTATE-030: no more items are made than are returned.
#[test]
fn answer_request_when_reading_a_part_of_a_long_state_should_return_at_most_1000_items_from_the_start() {
    // Arrange
    let cases = [
        (None, None, 0..200),
        (None, Some(0), 0..0),
        (None, Some(1), 0..1),
        (Some(0), Some(1_000), 0..1_000),
        (None, Some(1_001), 0..1_000),
        (Some(2_000), Some(usize::MAX), 2_000..2_500),
        (Some(2_499), None, 2_499..2_500),
        (Some(2_500), None, 2_500..2_500),
        (Some(usize::MAX), Some(usize::MAX), 0..0),
    ];

    for (start, count, expected) in cases {
        let context = TestAppContext::single();
        let work = context.update(register_long_state);

        // Act
        let answer = context.update(|app| answer_request(read_part("test.long", start, count), app));

        // Assert
        let item_count = expected.len();
        let value = json!({ "items": expected.collect::<Vec<_>>(), "itemCount": ITEM_COUNT, "firstItem": start.unwrap_or(0) });
        assert_eq!(answer, AutomationResponse::State { state: "test.long".to_owned(), value }, "start: {start:?}, count: {count:?}");
        assert_eq!(*work.borrow(), (1, item_count), "start: {start:?}, count: {count:?}");
    }
}

/// Covers LONGSTATE-003 and LONGSTATE-014: a state that is not long refuses the arguments, also those that ask for the default part.
#[test]
fn answer_request_when_a_part_of_a_state_that_is_not_long_is_read_should_refuse_and_name_the_argument() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_long_state);
    let cases = [(Some(3), None, "start"), (None, Some(3), "count"), (Some(0), None, "start"), (None, Some(200), "count")];

    for (start, count, argument) in cases {
        // Act
        let answer = context.update(|app| answer_request(read_part("test.whole", start, count), app));

        // Assert
        let names_both = |message: &str| message.contains(argument) && message.contains("test.whole");
        assert!(matches!(&answer, AutomationResponse::Error { message } if names_both(message)), "{argument}: {answer:?}");
    }
    let whole = context.update(|app| answer_request(read_part("test.whole", None, None), app));
    assert_eq!(whole, AutomationResponse::State { state: "test.whole".to_owned(), value: json!({ "answer": 42 }) });
}

#[test]
fn answer_request_when_a_part_of_an_unknown_state_is_read_should_say_that_there_is_no_such_state() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_long_state);
    let without_part = context.update(|app| answer_request(read_part("test.missing", None, None), app));

    // Act
    let answer = context.update(|app| answer_request(read_part("test.missing", Some(1), Some(2)), app));

    // Assert
    assert!(matches!(&answer, AutomationResponse::Error { message } if message.contains("test.missing")), "answer: {answer:?}");
    assert_eq!(answer, without_part);
}

/// Covers LONGSTATE-021: each answer shows the list as it is at that moment, also when it became shorter since the last one.
#[test]
fn answer_request_when_the_list_became_shorter_should_answer_for_the_new_list() {
    // Arrange
    let context = TestAppContext::single();
    let items: Rc<RefCell<Vec<u32>>> = Rc::new(RefCell::new((0..10).collect()));
    let read_items = Rc::clone(&items);
    let reader = Rc::new(move |_: &gpui::App, part: StatePart| {
        let listed: Vec<u32> = read_items.borrow().iter().copied().skip(part.start()).take(part.count()).collect();
        json!({ "items": listed, "itemCount": read_items.borrow().len(), "firstItem": part.start() })
    });
    context.update(|app| StateRegistry::register_long(app, "test.items", "Items.", reader)).expect("the id is new");
    let read = || context.update(|app| answer_request(read_part("test.items", Some(4), Some(4)), app));
    let shown = |value: Value| AutomationResponse::State { state: "test.items".to_owned(), value };
    let before = read();
    items.borrow_mut().truncate(3);

    // Act
    let after = read();

    // Assert
    assert_eq!(before, shown(json!({ "items": [4, 5, 6, 7], "itemCount": 10, "firstItem": 4 })));
    assert_eq!(after, shown(json!({ "items": [], "itemCount": 3, "firstItem": 4 })));
}

/// The arguments of a request, as pairs of names and values.
type ArgumentPairs = &'static [(&'static str, &'static str)];

/// A permission of the tests.
const COMMIT: AgentPermission = AgentPermission { name: "Commit", description: "Changes the history." };

/// Another permission of the tests.
const PUSH: AgentPermission = AgentPermission { name: "Push", description: "Sends commits to others." };

/// A third permission of the tests.
const DISCARD: AgentPermission = AgentPermission { name: "Discard Unsaved Work", description: "Loses what was not saved." };

/// The parameters of the test command that is dangerous for one of its answers only.
const ANSWER_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "answer", description: "The answer.", kind: ParameterKind::Text, is_required: true }];

/// Why no agent may run the test command that is for the user only.
const ENABLE_ALL_REASON: &str = "Only the user can change what AI agents may do.";

/// The commands the permission tests run: identifier, parameters and whether agents may run them.
const LIMITED_COMMANDS: [(&str, &[CommandParameter], AgentAccess); 5] = [
    ("test.harmless", &[], AgentAccess::Harmless),
    ("test.commit", &[], AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)])),
    ("test.commit-and-push", &[], AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)])),
    (
        "test.answer",
        ANSWER_PARAMETERS,
        AgentAccess::NeedsPermissions(&[PermissionNeed::ForArgument { permission: &DISCARD, parameter: "answer", values: &["dont-save"] }]),
    ),
    ("test.enable-all", &[], AgentAccess::UserOnly { reason: ENABLE_ALL_REASON }),
];

/// The status bar message before each request of the permission tests.
const UNTOUCHED: &str = "nothing has changed this message";

/// Registers [`LIMITED_COMMANDS`] and the permissions they name, and `test.later`, which needs [`COMMIT`] and does nothing yet. Returns the identifiers of the
/// commands that ran.
fn register_limited_commands(app: &mut gpui::App) -> Rc<RefCell<Vec<&'static str>>> {
    let ran: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    for permission in [COMMIT, PUSH, DISCARD] {
        CommandDispatcher::add_permission(app, permission).expect("the name is new");
    }
    for (id, parameters, access) in LIMITED_COMMANDS {
        let handler_ran = Rc::clone(&ran);
        let handler: CommandHandler = Rc::new(move |_, handler_app| {
            handler_ran.borrow_mut().push(id);
            StatusMessage::set(handler_app, "Done");
            Ok(())
        });
        let command = Command::new(CommandId::new(id), id).with_parameters(parameters).with_agent_access(access);
        CommandDispatcher::register(app, command, Some(handler)).expect("the id is new");
    }
    let later = Command::new(CommandId::new("test.later"), "Later")
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]))
        .not_implemented();
    CommandDispatcher::register(app, later, None).expect("the id is new");
    StatusMessage::set(app, UNTOUCHED);
    ran
}

/// Returns the request to run `command` with `arguments`.
fn run_request(command: &str, arguments: &[(&str, &str)]) -> AutomationRequest {
    let arguments = arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    AutomationRequest::RunCommand { command: command.to_owned(), arguments }
}

/// Returns why the command did not run, or `None` when `response` says anything else.
fn refusal(response: &AutomationResponse) -> Option<&str> {
    match response {
        AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } => Some(message),
        AutomationResponse::Commands { .. }
        | AutomationResponse::CommandRun { .. }
        | AutomationResponse::States { .. }
        | AutomationResponse::State { .. }
        | AutomationResponse::Error { .. } => None,
    }
}

/// Covers ADR 0006, points 2 and 3, and GITBASE-087: the result says that the command did not run, names every permission that is missing and says who can
/// turn it on.
#[test]
fn answer_request_when_a_command_needs_permissions_should_refuse_it_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let ran = context.update(register_limited_commands);
    let cases: [(&str, ArgumentPairs, &[&str]); 3] = [
        ("test.commit", &[], &["Commit"]),
        ("test.commit-and-push", &[], &["Commit", "Push"]),
        ("test.answer", &[("answer", "dont-save")], &["Discard Unsaved Work"]),
    ];

    for (command, arguments, names) in cases {
        // Act
        let response = context.update(|app| answer_request(run_request(command, arguments), app));

        // Assert
        let message = refusal(&response).unwrap_or_default();
        assert!(names.iter().all(|name| message.contains(name)), "{command}: {response:?}");
        assert!(message.contains("did not run") && message.contains("Only the user can turn"), "{command}: {response:?}");
        assert_eq!(*ran.borrow(), Vec::<&str>::new(), "{command}");
        assert_eq!(context.read(StatusMessage::text).as_ref(), UNTOUCHED, "{command}");
    }
}

/// Covers ADR 0006, points 2 and 4.
#[test]
fn answer_request_when_a_command_or_its_argument_needs_no_permission_should_run_it() {
    // Arrange
    let context = TestAppContext::single();
    let ran = context.update(register_limited_commands);
    let cases: [(&str, ArgumentPairs); 3] = [("test.harmless", &[]), ("test.answer", &[("answer", "save")]), ("test.answer", &[("answer", "cancel")])];

    for (command, arguments) in cases {
        // Act
        let response = context.update(|app| answer_request(run_request(command, arguments), app));

        // Assert
        let completed = AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Done".to_owned() } };
        assert_eq!(response, completed, "{command} {arguments:?}");
    }
    assert_eq!(*ran.borrow(), ["test.harmless", "test.answer", "test.answer"]);
}

/// Covers ADR 0006, point 3, and GITBASE-087: the refusal is the same whatever else would keep the command from running.
#[test]
fn answer_request_when_a_dangerous_command_could_not_run_anyway_should_give_the_same_refusal() {
    // Arrange
    let context = TestAppContext::single();
    let ran = context.update(register_limited_commands);
    let commit = CommandId::new("test.commit");
    let refused = context.update(|app| answer_request(run_request("test.commit", &[]), app));
    let asked = Rc::new(RefCell::new(0));
    let enablement_asked = Rc::clone(&asked);
    context.update(|app| {
        let enablement = Rc::new(move |_: &gpui::App| {
            *enablement_asked.borrow_mut() += 1;
            false
        });
        CommandDispatcher::set_enablement(app, commit, enablement);
    });

    // Act
    let disabled = context.update(|app| answer_request(run_request("test.commit", &[]), app));
    let with_unknown_argument = context.update(|app| answer_request(run_request("test.commit", &[("colour", "red")]), app));
    let not_implemented = context.update(|app| answer_request(run_request("test.later", &[]), app));

    // Assert
    assert!(refusal(&refused).is_some_and(|message| message.contains("Only the user can turn")), "{refused:?}");
    assert_eq!((&disabled, &with_unknown_argument), (&refused, &refused));
    assert!(refusal(&not_implemented).is_some_and(|message| message.contains("Commit") && message.contains("Only the user can turn")), "{not_implemented:?}");
    assert_eq!((*asked.borrow(), ran.borrow().len()), (0, 0));
}

/// Covers ADR 0006, point 7: whatever an agent adds to a request, the command stays refused, and no request turns a permission on.
#[test]
fn answer_request_when_an_agent_claims_to_have_the_permission_should_still_refuse() {
    // Arrange
    let context = TestAppContext::single();
    let ran = context.update(register_limited_commands);
    let claims: [ArgumentPairs; 5] =
        [&[("permission", "Commit")], &[("permissions", "Commit")], &[("isOn", "true")], &[("confirmed", "true")], &[("force", "true"), ("Commit", "true")]];

    for claim in claims {
        // Act
        let response = context.update(|app| answer_request(run_request("test.commit", claim), app));

        // Assert
        assert!(refusal(&response).is_some_and(|message| message.contains("Only the user can turn")), "{claim:?}: {response:?}");
    }
    let in_the_request = r#"{"type":"runCommand","body":{"command":"test.commit","arguments":{},"permissions":["Commit"]}}"#;
    let parsed = serde_json::from_str::<AutomationRequest>(in_the_request);
    assert!(matches!(&parsed, Err(error) if error.to_string().contains("permissions")), "{parsed:?}");
    let after = context.update(|app| answer_request(run_request("test.commit", &[]), app));
    assert!(refusal(&after).is_some(), "{after:?}");
    assert_eq!(*ran.borrow(), Vec::<&str>::new());
}

/// Covers ADR 0006, point 2, and GITBASE-087: a person runs the same command through the menus, keys and buttons.
#[test]
fn run_when_a_person_runs_a_command_that_is_refused_to_agents_should_run_it() {
    // Arrange
    let context = TestAppContext::single();
    let ran = context.update(register_limited_commands);
    let refused = context.update(|app| answer_request(run_request("test.commit", &[]), app));

    // Act
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("test.commit"), &CommandArguments::default(), app));

    // Assert
    assert!(refusal(&refused).is_some(), "{refused:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(*ran.borrow(), ["test.commit"]);
}

/// What a request with some permissions on leads to: the command runs, or the refusal names the first permission and not the second.
type Expected = Result<(), (&'static str, &'static str)>;

/// Covers ADR 0006, points 3 and 9: the permissions become settings, so the check works with some of them on. Only code inside this crate can say which are.
#[test]
fn answer_request_with_when_permissions_are_on_should_run_what_they_cover_and_name_only_the_missing_ones() {
    // Arrange
    let cases: [(&str, &[&str], ArgumentPairs, Expected); 7] = [
        ("test.commit", &["Commit"], &[], Ok(())),
        ("test.commit", &["Push"], &[], Err(("Commit", "Push"))),
        ("test.commit-and-push", &["Commit", "Push"], &[], Ok(())),
        ("test.commit-and-push", &["Commit"], &[], Err(("Push", "Commit"))),
        ("test.commit-and-push", &["Push"], &[], Err(("Commit", "Push"))),
        ("test.answer", &["Discard Unsaved Work"], &[("answer", "dont-save")], Ok(())),
        ("test.answer", &["Commit"], &[("answer", "dont-save")], Err(("Discard Unsaved Work", "Commit"))),
    ];

    for (command, names_on, arguments, expected) in cases {
        let context = TestAppContext::single();
        let ran = context.update(register_limited_commands);
        let is_on = |permission: &AgentPermission| names_on.contains(&permission.name);

        // Act
        let response = context.update(|app| answer_request_with(run_request(command, arguments), &is_on, app));

        // Assert
        match expected {
            Ok(()) => assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{command}: {response:?}"),
            Err((missing, not_named)) => {
                let names_the_missing_one = refusal(&response).is_some_and(|message| message.contains(missing) && !message.contains(not_named));
                assert!(names_the_missing_one, "{command} with {names_on:?}: {response:?}");
            }
        }
        assert_eq!(ran.borrow().len(), usize::from(expected.is_ok()), "{command} with {names_on:?}");
    }
}

/// Covers ADR 0006, point 6: agents see the permissions of a command, for which arguments it needs them and whether they are on.
#[test]
fn answer_request_with_when_listing_commands_should_describe_their_permissions() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_limited_commands);
    let is_on = |permission: &AgentPermission| permission.name == "Push";
    let described = |permission: AgentPermission, is_expected_on: bool, for_argument: Option<ArgumentValues>| PermissionDescription {
        name: permission.name.to_owned(),
        description: permission.description.to_owned(),
        is_on: is_expected_on,
        for_argument,
    };
    let needs = |permissions: Vec<PermissionDescription>| AgentAccessDescription::NeedsPermissions { permissions };
    let answer = ArgumentValues { parameter: "answer".to_owned(), values: vec!["dont-save".to_owned()] };

    // Act
    let response = context.update(|app| answer_request_with(AutomationRequest::ListCommands, &is_on, app));

    // Assert
    let AutomationResponse::Commands { commands } = response else { panic!("unexpected response: {response:?}") };
    let access: Vec<(&str, AgentAccessDescription)> = commands.iter().map(|command| (command.id.as_str(), command.agent_access.clone())).collect();
    assert_eq!(
        access,
        [
            ("test.answer", needs(vec![described(DISCARD, false, Some(answer))])),
            ("test.commit", needs(vec![described(COMMIT, false, None)])),
            ("test.commit-and-push", needs(vec![described(COMMIT, false, None), described(PUSH, true, None)])),
            ("test.enable-all", AgentAccessDescription::UserOnly { reason: ENABLE_ALL_REASON.to_owned() }),
            ("test.harmless", AgentAccessDescription::Harmless),
            ("test.later", needs(vec![described(COMMIT, false, None)])),
        ]
    );
}

/// Covers ADR 0006, point 7, and the form of the refusals of OPTIONS-080 and MCPOPTIONS-053: no permission allows a command that is for the user only, so its
/// refusal names none and gives the reason of the command. A person still runs it.
#[test]
fn answer_request_with_when_the_command_is_for_the_user_only_should_refuse_it_whatever_is_on() {
    for is_everything_on in [false, true] {
        // Arrange
        let context = TestAppContext::single();
        let ran = context.update(register_limited_commands);
        let is_on = |_: &AgentPermission| is_everything_on;

        // Act
        let response = context.update(|app| answer_request_with(run_request("test.enable-all", &[]), &is_on, app));
        let with_claim = context.update(|app| answer_request_with(run_request("test.enable-all", &[("permission", "Commit")]), &is_on, app));

        // Assert
        assert_eq!(refusal(&response), Some("This did not run. Only the user can change what AI agents may do."));
        assert_eq!(with_claim, response);
        assert_eq!(context.read(StatusMessage::text).as_ref(), UNTOUCHED);
        assert_eq!(*ran.borrow(), Vec::<&str>::new());
        let by_a_person = context.update(|app| CommandDispatcher::run(CommandId::new("test.enable-all"), &CommandArguments::default(), app));
        assert_eq!(by_a_person, CommandOutcome::Completed);
    }
}

/// Covers ADR 0006, points 3 and 9: until there are settings, every permission is off, whatever the features add.
#[test]
fn answer_request_when_listing_commands_should_say_that_every_permission_is_off() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_limited_commands);

    // Act
    let response = context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let AutomationResponse::Commands { commands } = response else { panic!("unexpected response: {response:?}") };
    let permissions: Vec<PermissionDescription> = commands
        .into_iter()
        .flat_map(|command| match command.agent_access {
            AgentAccessDescription::NeedsPermissions { permissions } => permissions,
            AgentAccessDescription::Harmless | AgentAccessDescription::DependsOnState { .. } | AgentAccessDescription::UserOnly { .. } => Vec::new(),
        })
        .collect();
    assert_eq!(permissions.len(), 5);
    assert!(permissions.iter().all(|permission| !permission.is_on), "{permissions:?}");
}

/// What a command needs now in a test: its name, the needs, the names of the permissions that are on, and the refusal after its first sentence, if any.
type NeedsCase = (&'static str, Result<Vec<&'static AgentPermission>, &'static str>, &'static [&'static str], Option<&'static str>);

/// Covers QUESTION-062 and ADR 0006, points 3 to 5: what a command needs in the state Rustide is in now is checked where everything else is, so the refusal
/// reads the same, names what is missing, and leaves the command untouched.
#[test]
fn answer_request_with_when_the_needs_depend_on_the_state_should_refuse_what_is_missing_now() {
    // Arrange
    let needs_now: [NeedsCase; 6] = [
        ("nothing", Ok(vec![]), &[], None),
        (
            "one",
            Ok(vec![&COMMIT]),
            &[],
            Some("It needs the permission Commit, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions."),
        ),
        ("one that is on", Ok(vec![&COMMIT]), &["Commit"], None),
        (
            "two",
            Ok(vec![&DISCARD, &PUSH]),
            &[],
            Some(
                "It needs the permissions Discard Unsaved Work and Push, which are off for AI agents. Only the user can turn them on, in Tools > Options > MCP > Dangerous Actions.",
            ),
        ),
        (
            "two, one on",
            Ok(vec![&DISCARD, &PUSH]),
            &["Push"],
            Some(
                "It needs the permission Discard Unsaved Work, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions.",
            ),
        ),
        ("only the user", Err(ENABLE_ALL_REASON), &["Commit", "Push", "Discard Unsaved Work"], Some(ENABLE_ALL_REASON)),
    ];

    for (case, needs, names_on, expected) in needs_now {
        let context = TestAppContext::single();
        let ran = context.update(register_limited_commands);
        let count = Rc::clone(&ran);
        context.update(|app| {
            let id = CommandId::new("test.depends");
            let handler: CommandHandler = Rc::new(move |_, _| {
                count.borrow_mut().push("test.depends");
                Ok(())
            });
            let command = Command::new(id, "Depends").with_agent_access(AgentAccess::DependsOnState { explanation: "It depends." });
            CommandDispatcher::register(app, command, Some(handler)).expect("the id is new");
            CommandDispatcher::set_agent_needs(app, id, Rc::new(move |_, _| needs.clone()));
        });
        let is_on = |permission: &AgentPermission| names_on.contains(&permission.name);

        // Act
        let response = context.update(|app| answer_request_with(run_request("test.depends", &[]), &is_on, app));

        // Assert
        assert_eq!(refusal(&response), expected.map(|reason| format!("This did not run. {reason}")).as_deref(), "case: {case}");
        assert_eq!(ran.borrow().len(), usize::from(expected.is_none()), "case: {case}");
    }
}

/// Covers ADR 0006, points 2, 3 and 6: agents see that the needs of a command change, and a command that does not say what it needs now stays closed to them.
#[test]
fn answer_request_when_the_needs_depend_on_the_state_should_describe_that_and_refuse_without_an_answer() {
    // Arrange
    let context = TestAppContext::single();
    let command = Command::new(CommandId::new("test.depends"), "Depends").with_agent_access(AgentAccess::DependsOnState { explanation: "It depends." });
    context.update(|app| CommandDispatcher::register(app, command, Some(Rc::new(|_, _| Ok(()))))).expect("the id is new");

    // Act
    let listed = context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let response = context.update(|app| answer_request(run_request("test.depends", &[]), app));

    // Assert
    let AutomationResponse::Commands { commands } = listed else { panic!("unexpected response: {listed:?}") };
    let access: Vec<&AgentAccessDescription> = commands.iter().map(|described| &described.agent_access).collect();
    assert_eq!(access, [&AgentAccessDescription::DependsOnState { explanation: "It depends.".to_owned() }]);
    assert!(refusal(&response).is_some_and(|message| message.starts_with("This did not run.")), "{response:?}");
}

/// The answers of the question of these tests. Going on needs two permissions, and the way out none.
const GO_ON_OR_CANCEL: &[QuestionAnswer] = &[
    QuestionAnswer { id: "go-on", permissions: &[&DISCARD, &PUSH], is_default: false, is_way_out: false },
    QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true },
];

/// Asks a question with the answers [`GO_ON_OR_CANCEL`] that only the user can answer when `user_only` says why. Returns its number and the answers it gets.
fn ask(context: &TestAppContext, user_only: Option<&'static str>) -> (String, Rc<RefCell<Vec<&'static str>>>) {
    let answers: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let given = Rc::clone(&answers);
    let question = Question {
        kind: "test.kind",
        origin: CommandOrigin::User,
        title: "Go On".into(),
        text: "Go on?".into(),
        items: Vec::new(),
        note: None,
        labels: vec![("go-on", "Go On".into()), ("cancel", "Cancel".into())],
    };
    let id = context.update(|app| {
        register_question_commands(app).expect("the ids are new");
        QuestionService::register(app, QuestionKind { id: "test.kind", description: "d", answers: GO_ON_OR_CANCEL, user_only }).expect("the kind is valid");
        QuestionService::ask(app, question, move |answer, _| given.borrow_mut().push(answer)).expect("no question is open")
    });
    (id.to_string(), answers)
}

/// Covers QUESTION-062 and QUESTION-063: an agent needs every permission of the answer it gives, and never one for the way out.
#[test]
fn answer_request_with_when_an_agent_answers_a_question_should_ask_for_the_permissions_of_that_answer() {
    // Arrange
    let cases: [(&str, &[&str], &[&str]); 5] = [
        ("go-on", &[], &["Discard Unsaved Work", "Push"]),
        ("go-on", &["Push"], &["Discard Unsaved Work"]),
        ("go-on", &["Discard Unsaved Work"], &["Push"]),
        ("go-on", &["Discard Unsaved Work", "Push"], &[]),
        ("cancel", &[], &[]),
    ];

    for (answer, names_on, missing) in cases {
        let context = TestAppContext::single();
        let (question, answers) = ask(&context, None);
        let is_on = |permission: &AgentPermission| names_on.contains(&permission.name);
        let request = run_request("window.answer-question", &[("question", &question), ("answer", answer)]);

        // Act
        let response = context.update(|app| answer_request_with(request, &is_on, app));

        // Assert
        let message = refusal(&response);
        let named: Vec<&str> = ["Discard Unsaved Work", "Push"].into_iter().filter(|name| message.is_some_and(|text| text.contains(name))).collect();
        assert_eq!(named, missing, "{answer} with {names_on:?}: {response:?}");
        assert_eq!(answers.borrow().as_slice(), if missing.is_empty() { vec![answer] } else { vec![] }, "{answer} with {names_on:?}");
    }
}

/// Covers QUESTION-066: no permission lets an agent answer a question that only the user can answer, not even with the way out.
#[test]
fn answer_request_with_when_only_the_user_may_answer_should_refuse_every_answer_whatever_is_on() {
    for answer in ["go-on", "cancel"] {
        // Arrange
        let context = TestAppContext::single();
        let (question, answers) = ask(&context, Some(ENABLE_ALL_REASON));
        let request = run_request("window.answer-question", &[("question", &question), ("answer", answer)]);

        // Act
        let response = context.update(|app| answer_request_with(request, &|_| true, app));

        // Assert
        assert_eq!(refusal(&response), Some("This did not run. Only the user can change what AI agents may do."), "{answer}");
        assert_eq!(*answers.borrow(), Vec::<&str>::new(), "{answer}");
        let arguments = CommandArguments::default().with("question", question.as_str()).with("answer", answer);
        let by_a_person = context.update(|app| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app));
        assert_eq!(by_a_person, CommandOutcome::Completed, "{answer}");
        assert_eq!(*answers.borrow(), [answer]);
    }
}

/// Covers QUESTION-064: the result of a command that asked is no "done": it names the question and says that nothing has happened yet.
#[test]
fn answer_request_when_the_command_asks_should_say_that_a_question_is_open() {
    // Arrange
    let context = TestAppContext::single();
    let origins: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let seen = Rc::clone(&origins);
    context.update(|app| {
        register_question_commands(app).expect("the ids are new");
        QuestionService::register(app, QuestionKind { id: "test.kind", description: "d", answers: GO_ON_OR_CANCEL, user_only: None })
            .expect("the kind is valid");
        let handler: CommandHandler = Rc::new(move |_, handler_app| {
            let origin = CommandDispatcher::origin(handler_app);
            seen.borrow_mut().push(origin);
            let labels = vec![("go-on", "Go On".into()), ("cancel", "Cancel".into())];
            let question = Question { kind: "test.kind", origin, title: "Go On".into(), text: "Go on?".into(), items: Vec::new(), note: None, labels };
            QuestionService::ask(handler_app, question, |_, _| {}).map(drop).map_err(|error| error.to_string())
        });
        CommandDispatcher::register(app, Command::new(CommandId::new("test.ask"), "Ask"), Some(handler)).expect("the id is new");
    });

    // Act
    let response = context.update(|app| answer_request(run_request("test.ask", &[]), app));

    // Assert
    let state = context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let AutomationResponse::CommandRun { outcome: RunOutcome::Asked { question, message } } = &response else { panic!("unexpected response: {response:?}") };
    assert_eq!((state.get("id"), state.get("causedBy")), (Some(&json!(question)), Some(&json!("agent"))));
    assert!(message.contains(&question.to_string()) && message.contains("shell.question") && message.contains("window.answer-question"), "{message}");
    assert_eq!(*origins.borrow(), [CommandOrigin::Agent(None)]);
}

/// Covers DEBUGRUN-082, OUTPUT-063 and CONTAINERS-103 at the place that answers agents: a state is read for the agent that asks, so a state can keep back what
/// that agent may not read. Afterwards nobody is behind what happens.
#[test]
fn answer_request_when_a_state_is_read_should_read_it_for_the_agent() {
    // Arrange
    let context = TestAppContext::single();
    let read_for: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
    let noted = Rc::clone(&read_for);
    let reader = Rc::new(move |app: &gpui::App| {
        noted.borrow_mut().push(CommandDispatcher::origin(app));
        Value::Null
    });
    context.update(|app| StateRegistry::register(app, "test.reader", "Who reads.", reader)).expect("the id is new");

    // Act
    context.update(|app| answer_request(read_part("test.reader", None, None), app));

    // Assert
    assert_eq!(*read_for.borrow(), [CommandOrigin::Agent(None)]);
    assert_eq!(context.read(CommandDispatcher::origin), CommandOrigin::Rustide);
}
