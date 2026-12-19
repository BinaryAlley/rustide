//! Integration tests for the command that the controls of the window "Find and Replace" run (FINDFILES-061).

use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    find_shell::{RESULTS, SEARCH, refusal, shop, value_at},
    window_shell::{SET_CHOICE, WindowShell},
};

/// The choices that are on or off.
const OPTIONS: [&str; 3] = ["matchCase", "matchWholeWord", "useRegularExpressions"];

/// Returns what the window shows of each choice: the text, the options and where to look.
fn shown(windows: &WindowShell) -> Value {
    let options = OPTIONS.map(|option| value_at(&windows.control(option), "/isChecked").clone());
    json!([windows.find_window("text"), options, windows.find_window("lookIn")])
}

/// Covers FINDFILES-061: each choice changes alone and nothing is searched, also while the window is closed.
#[test]
fn set_choice_when_run_should_change_that_choice_and_search_nothing() {
    let cases = [
        ("text", "Total", json!(["Total", [false, false, false], "entire-solution"])),
        ("text", "", json!(["", [false, false, false], "entire-solution"])),
        ("matchCase", "true", json!(["", [true, false, false], "entire-solution"])),
        ("matchWholeWord", "true", json!(["", [false, true, false], "entire-solution"])),
        ("useRegularExpressions", "true", json!(["", [false, false, true], "entire-solution"])),
        ("lookIn", "current-document", json!(["", [false, false, false], "current-document"])),
    ];

    for (choice, value, expected) in cases {
        // Arrange
        let files = shop();
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.open(&files.path("Shop/App/Cart.cs"));

        // Act
        let outcome = windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{choice}");
        assert_eq!(shown(&windows), expected, "{choice}");
        assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null, "{choice}");
        assert_eq!(windows.shell.state(SEARCH)["earlierTexts"], json!([]), "{choice}: only a search makes it an earlier text");
    }
}

/// Covers FINDFILES-061: a choice that was turned on can be turned off again.
#[test]
fn set_choice_when_an_option_is_turned_off_should_leave_it_off() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    for option in OPTIONS {
        // Act
        windows.shell.run(SET_CHOICE, &[("choice", option), ("value", "true")]);
        let on = value_at(&windows.control(option), "/isChecked").clone();
        windows.shell.run(SET_CHOICE, &[("choice", option), ("value", "false")]);

        // Assert
        assert_eq!((on, value_at(&windows.control(option), "/isChecked").clone()), (json!(true), json!(false)), "{option}");
    }
}

/// Covers FINDFILES-061: what makes no sense is refused with a reason, and nothing changes.
#[test]
fn set_choice_when_the_arguments_make_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let before = shown(&windows);
    let cases: [&[(&str, &str)]; 6] = [
        &[("choice", "colour"), ("value", "true")],
        &[("choice", "matchCase"), ("value", "perhaps")],
        &[("choice", "lookIn"), ("value", "the-moon")],
        &[("choice", "matchCase")],
        &[("value", "true")],
        &[],
    ];

    for arguments in cases {
        // Act
        let outcome = windows.shell.run(SET_CHOICE, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(shown(&windows), before, "{arguments:?}");
    }
}

/// Covers FINDFILES-061 and FINDFILES-064: the choices are the user's, so the command is for the user only.
#[test]
fn set_choice_when_an_agent_runs_it_should_refuse_and_change_nothing() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let before = shown(&windows);
    let registered = windows.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(SET_CHOICE)));

    // Act
    let arguments = CommandArguments::default().with("choice", "matchCase").with("value", "true");
    let outcome = windows.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(SET_CHOICE), &arguments, agent_app))
    });

    // Assert
    assert!(registered.is_some_and(|command| matches!(command.agent_access, AgentAccess::UserOnly { .. })), "it is not for the user only");
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shown(&windows), before);
}
