//! Integration tests for the commands and the states of Exception Settings without a window, and for what the debugger is told (DEBUGRUN-065 to
//! DEBUGRUN-069).

use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest, ExceptionBreaks, ExceptionSelection, LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_user_interface::{CommandDispatcher, DebugService, DebugStart, fixtures::expect_other_threads};
use serde_json::{Value, json};

use crate::exception_settings_shell::ExceptionShell;

/// Checks or unchecks a type or a group.
const SET_BREAK: &str = "debug.set-exception-break";

/// Switches Continue When Unhandled in User Code.
const SET_CONTINUE: &str = "debug.set-exception-continue";

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A command, its arguments, and a part of the message with which it fails.
type RefusedCase = (&'static str, &'static [(&'static str, &'static str)], &'static str);

/// Covers DEBUGRUN-065 and DEBUGRUN-069: at first there is the group of the .NET runtime with nothing checked, and its first type is the one for all that are
/// not in the list.
#[test]
fn state_when_nothing_was_chosen_should_list_the_runtime_exceptions_unchecked() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");

    // Act
    let group = shell.group();

    // Assert
    let named = ["group", "name", "breaks"].map(|field| group.get(field).and_then(Value::as_str).unwrap_or_default());
    assert_eq!(named, ["dotnet", ".NET Runtime Exceptions", "none"]);
    assert_eq!(group.pointer("/types/0"), Some(&json!({ "type": "*", "breaks": false, "continuesWhenUnhandled": false, "isAdded": false })));
    assert_eq!(["breaks", "continuesWhenUnhandled", "isAdded"].map(|field| shell.types_with(field).len()), [0, 0, 0]);
    assert_eq!(shell.setting("debug.exceptions"), Value::Null, "nothing is written that the user did not choose");
}

/// Covers DEBUGRUN-065, DEBUGRUN-067 and DEBUGRUN-069: the commands check a type, all types that are not in the list, or a group, and say which of its types
/// break.
#[test]
fn set_exception_break_when_given_a_type_or_a_group_should_check_and_uncheck_it() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");
    let breaks = || shell.group().get("breaks").cloned().unwrap_or_default();

    // Act
    let outcomes = [
        shell.run(SET_BREAK, &[("type", "System.FormatException"), ("on", "true")]),
        shell.run(SET_BREAK, &[("type", "*"), ("on", "true")]),
        shell.run(SET_CONTINUE, &[("type", "System.IO.IOException"), ("on", "true")]),
    ];
    let (when_two, checked, continuing) = (breaks(), shell.types_with("breaks"), shell.types_with("continuesWhenUnhandled"));
    shell.run(SET_BREAK, &[("group", "dotnet"), ("on", "true")]);
    let when_all = breaks();
    shell.run(SET_BREAK, &[("type", "System.FormatException"), ("on", "false")]);
    let when_one_less = breaks();
    shell.run(SET_BREAK, &[("group", "dotnet"), ("on", "false")]);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!((checked, continuing), (vec!["*".to_owned(), "System.FormatException".to_owned()], vec!["System.IO.IOException".to_owned()]));
    assert_eq!([when_two, when_all, when_one_less, breaks()], ["some", "all", "some", "none"].map(Value::from));
}

/// Covers DEBUGRUN-066, DEBUGRUN-068 and DEBUGRUN-069: a type is added, deleted and everything put back by commands, and the settings have only what differs.
#[test]
fn restore_exception_defaults_when_types_were_added_and_deleted_should_put_everything_back() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");
    let first = shell.group();

    // Act
    shell.run("debug.add-exception", &[("type", " Shop.App.Cart+EmptyException ")]);
    shell.run("debug.delete-exception", &[("type", "System.FormatException")]);
    shell.run(SET_CONTINUE, &[("type", "Shop.App.Cart.EmptyException"), ("on", "true")]);
    let (added, changed, kept) = (shell.types_with("isAdded"), shell.group(), shell.setting("debug.exceptions"));
    let restored = shell.run("debug.restore-exception-defaults", &[]);

    // Assert
    assert_eq!(added, ["Shop.App.Cart.EmptyException"]);
    assert!(!changed.to_string().contains("System.FormatException"), "the deleted type is gone");
    let name = json!(["Shop.App.Cart.EmptyException"]);
    assert_eq!(kept, json!({ "dotnet": { "added": name, "deleted": ["System.FormatException"], "breaking": name, "continuing": name } }));
    assert_eq!((restored, shell.group(), shell.setting("debug.exceptions")), (CommandOutcome::Completed, first, json!({})));
}

/// Covers DEBUGRUN-066 and AGENTS.md rule 30: a generic type can be added, and the status bar says that the debugger does not pause at it.
#[test]
fn add_exception_when_the_type_is_generic_should_say_that_the_debugger_does_not_pause_at_it() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run("debug.add-exception", &[("type", "Shop.App.Wrapped`1")]);

    // Assert
    assert_eq!((outcome, shell.types_with("isAdded")), (CommandOutcome::Completed, vec!["Shop.App.Wrapped`1".to_owned()]));
    assert!(shell.status().contains("will not pause at Shop.App.Wrapped`1"), "{}", shell.status());
}

/// Covers DEBUGRUN-068: what the settings file has holds from the start, and what changes there later is followed.
#[test]
fn register_when_the_settings_have_choices_should_follow_them() {
    // Arrange
    let shell = ExceptionShell::with_choices(Some(json!({ "dotnet": { "added": ["Shop.App.CartException"], "breaking": ["Shop.App.CartException"] } })))
        .expect("the shell can be set up");

    // Act
    let at_first = shell.types_with("breaks");
    shell.choose_setting("debug.exceptions", json!({ "dotnet": { "breaking": ["System.FormatException"] } }));

    // Assert
    assert_eq!((at_first, shell.types_with("breaks")), (vec!["Shop.App.CartException".to_owned()], vec!["System.FormatException".to_owned()]));
}

/// Covers DEBUGRUN-068: names in the settings file that make no sense are left out, and the others stay, also when the user changes something then.
#[test]
fn register_when_one_name_in_the_settings_makes_no_sense_should_keep_the_others() {
    // Arrange
    let added = json!(["Shop.App.CartException", "Shop.App.Other Exception"]);
    let breaking = json!(["Shop.App.CartException", "System.Exception System.IO.IOException", 7]);
    let choices = json!({ "dotnet": { "added": added, "deleted": ["", "System.ArithmeticException"], "breaking": breaking, "breaksAtOthers": true } });
    let shell = ExceptionShell::with_choices(Some(choices)).expect("the shell can be set up");

    // Act
    let at_first = shell.types_with("breaks");
    shell.run(SET_BREAK, &[("type", "System.FormatException"), ("on", "true")]);

    // Assert
    assert_eq!(at_first, ["*", "Shop.App.CartException"]);
    let kept = json!({
        "added": ["Shop.App.CartException"],
        "deleted": ["System.ArithmeticException"],
        "breaking": ["Shop.App.CartException", "System.FormatException"],
        "breaksAtOthers": true,
    });
    assert_eq!(shell.setting("debug.exceptions"), json!({ "dotnet": kept }));
}

/// Covers DEBUGRUN-069 and AGENTS.md rule 30: a command that cannot do what it is asked says why and changes nothing.
#[test]
fn commands_when_their_arguments_make_no_sense_should_say_why_and_change_nothing() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");
    let before = shell.group();
    let cases: [RefusedCase; 16] = [
        (SET_BREAK, &[("on", "true")], "type is missing"),
        (SET_BREAK, &[("type", "*"), ("group", "dotnet"), ("on", "true")], "not both"),
        (SET_BREAK, &[("type", "System.FormatException")], "on is missing"),
        (SET_BREAK, &[("type", "System.FormatException"), ("on", "yes")], "\"yes\""),
        (SET_BREAK, &[("type", "Shop.App.CartException"), ("on", "true")], "Shop.App.CartException"),
        (SET_BREAK, &[("group", "another"), ("on", "true")], "dotnet"),
        (SET_CONTINUE, &[("type", "a b"), ("on", "true")], "letters"),
        ("debug.add-exception", &[("type", "!System.Exception")], "begins with"),
        ("debug.add-exception", &[("type", "")], "missing"),
        ("debug.delete-exception", &[("type", "*")], "Only a type"),
        ("debug.delete-exception", &[("type", "Shop.App.CartException")], "in the list"),
        ("exception-settings.select-row", &[("type", "System.FormatException")], "does not show"),
        ("exception-settings.toggle-group", &[("group", "another")], "another"),
        ("exception-settings.search", &[], "text is missing"),
        ("exception-settings.toggle-column", &[("column", "conditions")], "additional-actions"),
        ("exception-settings.toggle-column", &[], "column is missing"),
    ];
    for (command, arguments, expected) in cases {
        // Act
        let reason = shell.refusal(command, arguments);

        // Assert
        assert!(reason.contains(expected) && reason.ends_with('.'), "{command} {arguments:?}: {reason}");
        assert_eq!(shell.status(), reason, "the status bar says it too");
    }
    assert_eq!(shell.group(), before);
}

/// Covers DEBUGRUN-069: no command of the window needs a permission, and only Edit Conditions is not implemented (DEBUGRUN-065). Those of the window at an
/// exception (DEBUGRUN-127) are tested in `exception_window.rs`.
#[test]
fn commands_when_registered_should_need_no_permission_and_work_but_one() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");

    // Act
    let commands: Vec<_> = shell.context.read(CommandDispatcher::commands);
    let is_of_the_window = |id: &str| id.contains("exception") && !id.starts_with("exception-window.");
    let of_the_window: Vec<_> = commands.iter().filter(|command| is_of_the_window(command.id.as_str())).collect();
    let undone: Vec<&str> = shell
        .context
        .read(|app| of_the_window.iter().filter(|command| !CommandDispatcher::is_implemented(app, command.id)).map(|command| command.id.as_str()).collect());

    // Assert
    assert_eq!(of_the_window.len(), 17);
    assert!(of_the_window.iter().all(|command| command.agent_access == AgentAccess::Harmless), "{of_the_window:?}");
    assert_eq!(undone, ["exception-settings.edit-conditions"]);
    assert!(matches!(shell.run("exception-settings.edit-conditions", &[]), CommandOutcome::NotImplemented { .. }));
}

/// Covers DEBUGRUN-064 and DEBUGRUN-069: selecting, searching, showing only what is checked and the line for a name work without a window.
#[test]
fn view_commands_when_run_without_a_window_should_change_what_the_window_shows() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");
    let count = || shell.window_state("rowCount");
    let enabled = || {
        ["add", "delete", "edit-conditions", "continue-when-unhandled"].map(|name| {
            shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(Box::leak(format!("exception-settings.{name}").into_boxed_str()))))
        })
    };

    // Act
    let at_first = (count(), enabled());
    shell.run("exception-settings.search", &[("text", "FORMATEXC")]);
    let searched = (count(), shell.window_state("search"));
    shell.run("exception-settings.select-row", &[("group", "dotnet")]);
    let with_group = enabled();
    shell.run("exception-settings.select-row", &[("type", "System.FormatException")]);
    let with_type = enabled();
    shell.run("exception-settings.continue-when-unhandled", &[]);
    let continuing = shell.types_with("continuesWhenUnhandled");
    shell.run("exception-settings.show-only-enabled", &[]);
    let nothing_matches = (count(), shell.window_state("message"));
    shell.run("exception-settings.search", &[("text", "")]);
    let nothing_checked = (count(), shell.window_state("message"));
    shell.run("exception-settings.show-only-enabled", &[]);
    shell.run("exception-settings.delete", &[]);

    // Assert
    assert_eq!(at_first, (json!(1), [false; 4]));
    assert_eq!(searched, (json!(5), json!("FORMATEXC")), "the group and the four types whose name has the text");
    assert_eq!((with_group, with_type), ([true, false, true, true], [true; 4]));
    assert_eq!(continuing, ["System.FormatException"]);
    assert_eq!(nothing_matches, (json!(0), json!("No exception matches the search.")));
    assert_eq!(nothing_checked, (json!(0), json!("No exception is checked.")));
    assert!(!shell.group().to_string().contains("\"System.FormatException\""), "the selected type was deleted");
    assert!(!shell.is_enabled("exception-settings.delete"), "nothing is selected any more");
}

/// Returns what `program` was told about exceptions last, once it was told `count` times.
fn told_last(shell: &ExceptionShell, program: &FakeDebuggedProgram, count: usize) -> Option<AdapterRequest> {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        let told: Vec<_> = program.requests().into_iter().filter(|request| matches!(request, AdapterRequest::SetExceptionBreakpoints { .. })).collect();
        if told.len() >= count {
            return told.into_iter().next_back();
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    None
}

/// Covers DEBUGRUN-065 to DEBUGRUN-067: the debugger is told what is checked before the program starts, and every change while it runs, also for a type that
/// the user added.
#[test]
fn set_exception_break_when_a_program_is_debugged_should_tell_the_debugger() {
    // Arrange
    let shell = ExceptionShell::new().expect("the shell can be set up");
    expect_other_threads(&shell.context);
    let adapter = FakeDebugAdapter::answering();
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect: Box::new(adapter.connector()) };
    let only = |names: &[&str]| ExceptionSelection::Only(names.iter().map(|name| (*name).to_owned()).collect());
    let request = |thrown, unhandled_by_user| Some(AdapterRequest::set_exception_breakpoints(&ExceptionBreaks { thrown, unhandled_by_user }));
    shell.run(SET_BREAK, &[("type", "System.FormatException"), ("on", "true")]);

    // Act
    let begun = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.begin(start, context)));
    shell.context.run_until_parked();
    let program = adapter.next_program().expect("the debugger is started");
    let at_the_start = told_last(&shell, &program, 1);
    shell.run("debug.add-exception", &[("type", "Shop.App.CartException")]);
    let when_added = told_last(&shell, &program, 2);
    shell.run(SET_CONTINUE, &[("group", "dotnet"), ("on", "true")]);
    let when_continuing = told_last(&shell, &program, 3);

    // Assert
    assert!(begun.is_ok(), "{begun:?}");
    assert_eq!(at_the_start, request(only(&["System.FormatException"]), ExceptionSelection::All));
    assert_eq!(when_added, request(only(&["Shop.App.CartException", "System.FormatException"]), ExceptionSelection::All));
    assert_eq!(when_continuing, request(only(&["Shop.App.CartException", "System.FormatException"]), ExceptionSelection::None));
}
