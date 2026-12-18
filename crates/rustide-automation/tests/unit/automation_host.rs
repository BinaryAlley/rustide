//! Unit tests for answering automation requests.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, StatePart, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType, RunOutcome, StateDescription, answer_request};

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
                CommandDescription { id: "test.later".to_owned(), label: "Later".to_owned(), shortcut: None, is_implemented: false, parameters: Vec::new() },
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
                },
            ],
        }
    );
    assert_eq!(
        states,
        AutomationResponse::States { states: vec![StateDescription { id: "test.state".to_owned(), description: "A state.".to_owned(), is_long: false }] }
    );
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
