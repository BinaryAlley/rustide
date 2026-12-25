//! The tab Events, its filter, its search and what an agent may read of it: DIAGTOOLS-052, DIAGTOOLS-060, DIAGTOOLS-070 to DIAGTOOLS-076, DIAGTOOLS-122.

use std::{collections::BTreeSet, path::Path, time::Duration};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_diagnostic_tools_window::{PauseKind, Resumption};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, READ_PROGRAM_OUTPUT, StateRegistry};
use serde_json::{Value, json};

use crate::diagnostic_shell::{DiagnosticShell, ORDERS, texts};

/// Returns the shell after a session with a breakpoint at 2 seconds, an exception and an output after it, and a step at 4 seconds, where it stands.
fn shell_with_events() -> Result<DiagnosticShell, String> {
    let shell = DiagnosticShell::new()?;
    shell.run_session(1_000);
    shell.pause(2_000, PauseKind::Breakpoint, 20);
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        tools.add_exception(Duration::from_millis(2_500), Some(7), "Shop.CartException: the cart is empty", context);
        tools.add_output(Duration::from_millis(3_000), None, "password 1234", context);
    });
    shell.pause(4_000, PauseKind::Step, 21);
    shell.run("diagnostic-tools.reset-view", &[]);
    Ok(shell)
}

/// Returns an agent that was given the folder with the file of the pauses, unlike an agent without a connection.
pub(crate) fn agent_with_folder(shell: &DiagnosticShell) -> CommandOrigin {
    let connection = AgentConnectionId::new(7);
    let folder = Path::new(ORDERS).parent().map(|folder| FolderPlace::new(folder.to_path_buf()).follow());
    shell.context.update(|app| AgentFolders::give(app, connection, folder.into_iter().collect()));
    CommandOrigin::Agent(Some(connection))
}

/// Returns the state `id` as `origin` reads it while the permission Read Program Output alone is on.
fn read_with_output(shell: &DiagnosticShell, origin: CommandOrigin, id: &'static str) -> Value {
    let reading = BTreeSet::from([READ_PROGRAM_OUTPUT.name]);
    let read = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, reading, |origin_app| StateRegistry::read(origin_app, id)));
    read.unwrap_or_default()
}

/// Covers DIAGTOOLS-070, DIAGTOOLS-071, DIAGTOOLS-073: every column says what was observed, and the present pause is marked until the program goes on.
#[test]
fn events_state_when_read_should_have_every_column() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");

    // Act
    let state = shell.part("debug.diagnostic-events", 0, 200);

    // Assert
    let step = json!({ "id": 3, "kind": "step", "event": "Step: Orders.cs line 21", "time": "4.00s", "duration": "2,000ms", "thread": "[24060]", "isPresent": true, "isSelected": false, "hasSource": true });
    assert_eq!(state.pointer("/events/3"), Some(&step));
    assert_eq!(state.pointer("/events/1/thread"), Some(&json!("[7]")));
    assert_eq!(state.pointer("/events/1/duration"), Some(&json!("")));
    assert_eq!(state.pointer("/events/0/isPresent"), Some(&json!(false)));
    let expected = ["Breakpoint: Orders.cs line 20", "Exception: Shop.CartException: the cart is empty", "Output: password 1234", "Step: Orders.cs line 21"];
    assert_eq!(shell.events(), expected);

    // Act
    shell.collect(|tools, context| tools.go_on(Resumption::Continue, context));

    // Assert
    assert_eq!(shell.part("debug.diagnostic-events", 3, 1).pointer("/events/0/isPresent"), Some(&json!(false)));
}

/// Covers DIAGTOOLS-034, DIAGTOOLS-060: Summary counts the events of the selection and all, and the list shows those of the selection.
#[test]
fn events_when_a_stretch_is_selected_should_follow_it() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    assert_eq!(shell.window("/summary/0/links/0/label"), "Show Events (4 of 4)");

    // Act
    shell.run("diagnostic-tools.select-time", &[("start", "2000"), ("end", "2600")]);

    // Assert
    assert_eq!(shell.window("/summary/0/links/0/label"), "Show Events (1 of 4)");
    assert_eq!(shell.events().len(), 1);
}

/// Covers DIAGTOOLS-074: the filter has a box and a count for each kind that has events, and one dimmed row without any.
#[test]
fn filter_menu_when_there_are_kinds_should_have_a_box_for_each() {
    // Arrange
    let empty = DiagnosticShell::new().expect("the shell opens");
    let shell = shell_with_events().expect("the shell opens");
    let rows = |opened: &DiagnosticShell| texts(&opened.window(""), "/filterRows", "label");

    // Assert
    assert_eq!(rows(&empty).len(), 1);
    assert_eq!(empty.window("/filterRows/0/isEnabled"), false);
    assert_eq!(rows(&shell), ["Exception (1)", "Output (1)"]);

    // Act
    shell.run("diagnostic-tools.toggle-event-kind", &[("kind", "output")]);

    // Assert
    assert_eq!(shell.events().len(), 3);
    assert_eq!(shell.window("/filterRows/1/isChecked"), false);
    assert!(matches!(shell.run("diagnostic-tools.toggle-event-kind", &[("kind", "step")]), CommandOutcome::Failed { .. }));
}

/// Covers DIAGTOOLS-075: the search also holds for what comes while the program runs.
#[test]
fn search_events_when_run_should_filter_the_list() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");

    // Act
    shell.run("diagnostic-tools.search-events", &[("text", "PASSWORD")]);
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        tools.add_output(Duration::from_secs(5), None, "another password", context);
        tools.add_output(Duration::from_secs(5), None, "nothing", context);
    });

    // Assert
    assert_eq!(shell.events(), ["Output: password 1234", "Output: another password"]);
    assert_eq!(shell.window("/search"), "PASSWORD");
}

/// Covers DIAGTOOLS-052, DIAGTOOLS-072: a bar selects its stretch and its event; an event without a place has no source to go to.
#[test]
fn select_stretch_when_run_should_select_the_stretch_and_its_event() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    assert!(!shell.is_enabled("diagnostic-tools.go-to-source"));

    // Act
    let outcome = shell.run("diagnostic-tools.select-stretch", &[("event", "3")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.collected("/selection"), json!({ "startMilliseconds": 2_000, "endMilliseconds": 4_000 }));
    let selected = shell.part("debug.diagnostic-events", 0, 200);
    assert_eq!(selected.pointer("/events/2/isSelected"), Some(&json!(true)));
    assert!(shell.is_enabled("diagnostic-tools.go-to-source"));

    // Act
    shell.run("diagnostic-tools.select-event", &[("event", "1")]);

    // Assert
    assert!(!shell.is_enabled("diagnostic-tools.go-to-source"));
    assert!(matches!(shell.run("diagnostic-tools.select-stretch", &[("event", "1")]), CommandOutcome::Failed { .. }));
    assert!(matches!(shell.run("diagnostic-tools.select-event", &[("event", "99")]), CommandOutcome::Failed { .. }));
    assert!(matches!(shell.run("diagnostic-tools.select-event", &[]), CommandOutcome::Failed { .. }));
}

/// Covers DIAGTOOLS-052 with DIAGTOOLS-135: a bar whose event was left out selects its stretch, and the event that was selected before no longer is.
#[test]
fn select_stretch_when_its_event_was_left_out_should_select_the_stretch() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    shell.collect(|tools, context| {
        tools.go_on(Resumption::Continue, context);
        (0..10_100).for_each(|_| tools.add_output(Duration::from_secs(5), None, "again", context));
    });
    let oldest = || shell.part("debug.diagnostic-events", 0, 1).pointer("/events/0").cloned().unwrap_or_default();
    let number = oldest().get("id").and_then(Value::as_u64).unwrap_or_default();
    shell.run("diagnostic-tools.select-event", &[("event", &number.to_string())]);
    let selected_before = oldest().get("isSelected").cloned();

    // Act
    let outcome = shell.run("diagnostic-tools.select-stretch", &[("event", "0")]);
    let stretch = shell.collected("/selection");
    shell.run("diagnostic-tools.reset-view", &[]);

    // Assert
    assert!(number > 3, "the pauses were left out, and the oldest event is {number}");
    assert_eq!((outcome, stretch), (CommandOutcome::Completed, json!({ "startMilliseconds": 0, "endMilliseconds": 2_000 })));
    assert_eq!((selected_before, oldest().get("isSelected")), (Some(json!(true)), Some(&json!(false))));
}

/// Covers DIAGTOOLS-076: the state says how many events were left out.
#[test]
fn events_when_very_many_came_should_say_how_many_were_left_out() {
    // Arrange
    let shell = DiagnosticShell::new().expect("the shell opens");
    shell.run_session(1_000);

    // Act
    shell.collect(|tools, context| (0..10_100).for_each(|_| tools.add_output(Duration::from_secs(1), None, "again", context)));

    // Assert
    let state = shell.part("debug.diagnostic-events", 0, 1);
    assert_eq!(state.get("leftOut"), Some(&json!(100)));
    assert_eq!(state.get("eventCount"), Some(&json!(10_000)));
    assert!(shell.window("/leftOutText").as_str().is_some_and(|text| text.contains("100")));
}

/// Covers DIAGTOOLS-122: while the user has not allowed it, an agent reads neither the text of output and exceptions, nor what a search finds in it.
#[test]
fn events_state_when_an_agent_reads_should_keep_the_text_back() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    let agent = agent_with_folder(&shell);
    let read = |id: &'static str| shell.context.update(|app| CommandDispatcher::run_for(app, agent, |origin_app| StateRegistry::read(origin_app, id)));

    // Act
    let state = read("debug.diagnostic-events").expect("the state is registered");

    // Assert
    assert!(!state.to_string().contains("password") && !state.to_string().contains("CartException"), "{state}");
    assert!(state.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains("Read Program Output")));
    assert_eq!(state.pointer("/events/0/event"), Some(&json!("Breakpoint: Orders.cs line 20")));
    assert_eq!(state.pointer("/events/2/kind"), Some(&json!("output")));

    // Act
    let arguments = CommandArguments::default().with("text", "password 1");
    let search = CommandId::new("diagnostic-tools.search-events");
    shell.context.update(|app| CommandDispatcher::run_for(app, agent, |origin_app| CommandDispatcher::run(search, &arguments, origin_app)));
    let searched = read("debug.diagnostic-events").expect("the state is registered");

    // Assert
    assert_eq!(searched.get("eventCount"), Some(&Value::Null), "how many were found tells what the text is");
    assert_eq!(searched.get("events"), Some(&json!([])));
}

/// Covers DIAGTOOLS-148: a search finds the place of a pause for an agent that may use its file. One that may not, as without a solution and a folder, reads
/// that nothing matches, in the list and in the text of the window in place of the list. What both can read is found for both.
#[test]
fn search_events_when_the_place_is_outside_should_tell_an_agent_that_nothing_matches() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    let agents = [agent_with_folder(&shell), CommandOrigin::Agent(None)];

    for (text, expected) in [("orders.cs", [(2, None), (0, Some("No event matches."))]), ("step", [(1, None), (1, None)])] {
        // Act
        shell.run("diagnostic-tools.search-events", &[("text", text)]);

        // Assert
        for (agent, (count, message)) in agents.into_iter().zip(expected) {
            let events = read_with_output(&shell, agent, "debug.diagnostic-events");
            let window = read_with_output(&shell, agent, "diagnostic-tools.window");
            assert_eq!(texts(&events, "/events", "event").len(), count, "{text}, {agent:?}: {events}");
            assert_eq!((events.get("eventCount"), window.get("eventsMessage")), (Some(&json!(count)), Some(&json!(message))), "{text}, {agent:?}");
        }
    }
}

/// Covers DIAGTOOLS-139: what a person searches for is not told to an agent that may not read what the program writes, and `withheld` names the permission. An
/// empty search is told, and with the permission so is every other.
#[test]
fn search_events_when_a_person_searches_should_not_tell_an_agent_the_text_without_the_permission() {
    // Arrange
    let shell = shell_with_events().expect("the shell opens");
    let agent = agent_with_folder(&shell);
    let read = || {
        let window =
            shell.context.update(|app| CommandDispatcher::run_for(app, agent, |origin_app| StateRegistry::read(origin_app, "diagnostic-tools.window")));
        window.unwrap_or_default()
    };
    let before = read();

    // Act
    shell.run("diagnostic-tools.search-events", &[("text", "password 1234")]);
    let without_permission = read();
    let with_permission = read_with_output(&shell, agent, "diagnostic-tools.window");

    // Assert
    assert_eq!((before.get("search"), before.get("withheld")), (Some(&json!("")), Some(&Value::Null)));
    assert!(!without_permission.to_string().contains("password"), "{without_permission}");
    assert_eq!(without_permission.get("search"), Some(&Value::Null));
    assert!(without_permission.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains(READ_PROGRAM_OUTPUT.name)), "{without_permission}");
    assert_eq!((with_permission.get("search"), with_permission.get("withheld")), (Some(&json!("password 1234")), Some(&Value::Null)));
}
