//! Integration tests for [`StatusMessage`]: the command that a click on the message runs.

use gpui::{point, px};
use rustide_commands::{CommandId, CommandOrigin, Guarded};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    file_command_shell::EXPLORER,
    status_bar_shell::{DISABLED, PLANNED, StatusBarShell, WORKS},
};

/// The message of the tests.
const MESSAGE: &str = "Build failed, 2 errors";

/// Shows [`MESSAGE`], with `command` when there is one.
fn show_message(status_bar: &StatusBarShell, command: Option<CommandId>) {
    status_bar.shell.context.update(|app| match command {
        Some(id) => StatusMessage::set_with_command(app, MESSAGE, id),
        None => StatusMessage::set(app, MESSAGE),
    });
}

/// Covers BUILD-054: the command belongs to one message. The next one, also one with the same text, has only the command it brings itself.
#[test]
fn set_with_command_when_another_message_comes_should_keep_the_command_for_its_own_message_only() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let command_now = || status_bar.shell.context.read(StatusMessage::command);
    let at_first = command_now();

    // Act
    let commands = [Some(WORKS), None, Some(PLANNED), Some(WORKS), None].map(|command| {
        show_message(&status_bar, command);
        (command_now(), status_bar.shell.status())
    });

    // Assert
    assert_eq!(at_first, None);
    assert_eq!(commands, [Some(WORKS), None, Some(PLANNED), Some(WORKS), None].map(|command| (command, MESSAGE.to_owned())));
}

/// Covers NOTDONE-006 for the message: the state names its command as it does for an item, and without one it is what it was before.
#[test]
fn set_with_command_when_the_message_shows_should_list_the_command_in_the_state_as_the_command_registry_says() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");

    // Act
    let states: [Value; 4] = [Some(WORKS), Some(DISABLED), Some(PLANNED), None].map(|command| {
        show_message(&status_bar, command);
        status_bar.state()
    });

    // Assert
    let expected = [
        json!({ "text": MESSAGE, "command": "test.works", "isImplemented": true, "isEnabled": true }),
        json!({ "text": MESSAGE, "command": "test.disabled", "isImplemented": true, "isEnabled": false }),
        json!({ "text": MESSAGE, "command": "test.planned", "isImplemented": false, "isEnabled": true }),
        json!({ "text": MESSAGE }),
    ];
    assert_eq!(states, expected);
}

/// Covers BUILD-054: a click on the text, not beside it, acts on the message that shows, and leaves the focus where the user is working when the message has a
/// command (FILECMD-005).
#[test]
fn set_with_command_when_the_message_is_clicked_should_run_the_command_of_the_message_that_shows() {
    // Arrange
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let explorer_focus = status_bar.shell.explorer_focus();

    for (case, command, expected_runs) in [("a command", Some(WORKS), 1), ("a disabled command", Some(DISABLED), 0), ("no command", None, 0)] {
        show_message(&status_bar, command);
        status_bar.window.run_until_parked();
        let message = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
        let runs_before = status_bar.runs();

        // Act
        status_bar.click(point(message.right() + px(20.0), message.center().y));
        let runs_beside = status_bar.runs() - runs_before;
        status_bar.shell.show(EXPLORER);
        status_bar.window.run_until_parked();
        status_bar.click(message.center());

        // Assert
        assert_eq!((runs_beside, status_bar.runs() - runs_before), (0, expected_runs), "case: {case}");
        let is_focus_kept = status_bar.window.update(|window, _| explorer_focus.is_focused(window));
        assert!(is_focus_kept || command.is_none(), "case: {case}: the explorer still has the focus");
        assert_eq!(status_bar.shell.status(), MESSAGE, "case: {case}: the click itself says nothing");
    }
}

/// Covers QUICKFIND-013: what stands in front of the message stays while messages come and go, is in the state, and goes when it is taken back.
#[test]
fn set_standing_text_when_messages_come_should_stay_in_front_of_them() {
    // Arrange
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let alone = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");

    // Act
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text(app, Some("3 of 17".into())));
    status_bar.window.run_until_parked();
    let without_message = ["status-bar-standing-text", "status-bar-message"].map(|part| status_bar.window.debug_bounds(part).is_some());
    show_message(&status_bar, None);
    status_bar.window.run_until_parked();

    // Assert
    assert_eq!(without_message, [true, false], "that Rustide is ready is no message to show behind it");
    let [standing, message] = ["status-bar-standing-text", "status-bar-message"].map(|part| status_bar.window.debug_bounds(part).expect("it is drawn"));
    assert_eq!((standing.left(), standing.center().y), (alone.left(), alone.center().y));
    assert!(message.left() > standing.right(), "{message:?}, {standing:?}");
    assert_eq!((status_bar.state(), status_bar.shell.status()), (json!({ "standingText": "3 of 17", "text": MESSAGE }), MESSAGE.to_owned()));
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text(app, None));
    status_bar.window.run_until_parked();
    assert_eq!(status_bar.window.debug_bounds("status-bar-message").map(|place| place.left()), Some(alone.left()));
    assert_eq!(status_bar.state(), json!({ "text": MESSAGE }));
}

/// Covers DEBUGRUN-082: a number that tells something of a sensitive text is withheld from an agent without the permission, also after another message has
/// come. A person reads it, and the next text in its place is no secret because of it.
#[test]
fn set_standing_text_about_when_an_agent_reads_the_status_bar_should_withhold_it_without_the_permission() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let read_as_agent = |names_on: &[&'static str]| {
        let names_on = names_on.iter().copied().collect();
        status_bar.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
                StateRegistry::states(agent_app)
                    .into_iter()
                    .filter_map(|(id, _)| StateRegistry::read(agent_app, id))
                    .map(|state| state.to_string())
                    .collect::<String>()
            })
        })
    };

    // Act
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text_about(app, Some("3 of 17".into()), Some(&READ_PROGRAM_OUTPUT)));
    show_message(&status_bar, None);
    let (withheld, allowed, of_a_person) = (read_as_agent(&[]), read_as_agent(&[READ_PROGRAM_OUTPUT.name]), status_bar.state());
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text(app, Some("3 of 17".into())));

    // Assert
    assert!(!withheld.contains("3 of 17") && withheld.contains(MESSAGE), "{withheld}");
    assert!(allowed.contains("3 of 17"), "{allowed}");
    assert_eq!(of_a_person, json!({ "standingText": "3 of 17", "text": MESSAGE }));
    assert!(read_as_agent(&[]).contains("3 of 17"), "a text that is about nothing sensitive is withheld");
}

/// Covers DEBUGRUN-082 (Why a command failed): that nothing stands there can tell something, too. An agent gets the same words then, and a person sees nothing.
#[test]
fn set_standing_text_about_when_there_is_none_should_tell_an_agent_only_that_it_is_withheld() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let read_as_agent = || {
        status_bar.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                StateRegistry::read(agent_app, "shell.status-bar").unwrap_or_default()
            })
        })
    };

    // Act
    let told = [Some("3 of 17".into()), None].map(|standing| {
        status_bar.shell.context.update(|app| StatusMessage::set_standing_text_about(app, standing, Some(&READ_PROGRAM_OUTPUT)));
        read_as_agent()
    });
    let of_a_person = status_bar.state();
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text(app, None));
    let of_nothing = read_as_agent();

    // Assert
    assert_eq!(told[0], told[1]);
    assert!(told[1]["standingText"].as_str().is_some_and(|words| words.contains(READ_PROGRAM_OUTPUT.name)), "{}", told[1]);
    assert_eq!((&of_a_person["standingText"], &of_nothing["standingText"]), (&json!(null), &json!(null)));
}

/// Covers QUICKFIND-013 and MAINWIN-048: where room is short the message is cut off, and what stands in front of it is not.
#[test]
fn set_standing_text_when_the_message_is_long_should_cut_off_only_the_message() {
    // Arrange
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    let show = |shell: &mut StatusBarShell, message: &str| {
        shell.shell.context.update(|app| StatusMessage::set(app, message.to_owned()));
        shell.window.run_until_parked();
        ["status-bar-standing-text", "status-bar-message"].map(|part| shell.window.debug_bounds(part).expect("it is drawn"))
    };
    status_bar.shell.context.update(|app| StatusMessage::set_standing_text(app, Some("3 of 17".into())));
    let [with_short, _] = show(&mut status_bar, MESSAGE);

    // Act
    let [with_long, message] = show(&mut status_bar, &"a long message ".repeat(100));

    // Assert
    assert_eq!(with_long, with_short);
    assert!(message.left() > with_long.right() && message.right() <= status_bar.bar().right(), "{message:?}");
}

/// A message is taken back by whoever showed it, but not one that somebody else has shown since, nor one with a command.
#[test]
fn take_back_when_another_message_shows_should_leave_it() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");

    // Act
    let left = [(MESSAGE, None), ("Another message", None), (MESSAGE, Some(WORKS))].map(|(taken, command)| {
        show_message(&status_bar, command);
        status_bar.shell.context.update(|app| StatusMessage::take_back(app, taken));
        status_bar.shell.status()
    });

    // Assert
    assert_eq!(left, [StatusMessage::READY, MESSAGE, MESSAGE]);
}

/// Shows `text` as a message that only an agent with Read Program Output may read.
fn show_guarded(status_bar: &StatusBarShell, text: &str) {
    let guarded = Guarded::new(text.to_owned(), Some(&READ_PROGRAM_OUTPUT));
    status_bar.shell.context.update(|app| StatusMessage::set_guarded(app, guarded));
}

/// Returns the state of the status bar as an agent with the permissions `names_on` reads it.
fn state_for_agent(status_bar: &StatusBarShell, names_on: &[&'static str]) -> Value {
    let names_on = names_on.iter().copied().collect();
    status_bar.shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| StateRegistry::read(agent_app, "shell.status-bar"))
            .unwrap_or_default()
    })
}

/// Covers DEBUGRUN-082: a person sees a guarded message, and an agent without the permission the one before it, with its command, as if nothing had come.
#[test]
fn set_guarded_when_an_agent_reads_the_status_bar_should_tell_it_the_message_before() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    show_message(&status_bar, Some(WORKS));
    let before = state_for_agent(&status_bar, &[]);

    // Act
    show_guarded(&status_bar, "token7413 was not found.");
    let (withheld, allowed) = (state_for_agent(&status_bar, &[]), state_for_agent(&status_bar, &[READ_PROGRAM_OUTPUT.name]));
    let of_a_person = status_bar.state();
    show_message(&status_bar, None);

    // Assert
    assert_eq!(withheld, before);
    assert_eq!([&allowed, &of_a_person], [&json!({ "text": "token7413 was not found." }); 2]);
    assert_eq!(state_for_agent(&status_bar, &[]), json!({ "text": MESSAGE }));
}

/// Covers DEBUGRUN-082: that a guarded message was taken back is not told either.
#[test]
fn take_back_when_the_message_is_guarded_should_change_nothing_for_an_agent() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    show_message(&status_bar, None);
    show_guarded(&status_bar, "token7413 was not found.");

    // Act
    status_bar.shell.context.update(|app| StatusMessage::take_back(app, "token7413 was not found."));

    // Assert
    assert_eq!(status_bar.shell.status(), StatusMessage::READY);
    assert_eq!(state_for_agent(&status_bar, &[]), json!({ "text": MESSAGE }));
}

/// Covers GITBASE-031 and DEBUGRUN-082: a message that comes back is as guarded as it was, and has its command again. What stands in front of it stays.
#[test]
fn restore_when_another_message_came_should_show_the_earlier_one_as_it_was() {
    // Arrange
    let status_bar = StatusBarShell::new(|_| Vec::new(), |_| Vec::new()).expect("the shell can be set up");
    show_message(&status_bar, Some(WORKS));
    let with_command = status_bar.shell.context.read(StatusMessage::current);
    show_guarded(&status_bar, "token7413 was not found.");
    let guarded = status_bar.shell.context.read(StatusMessage::current);

    // Act
    let shown = [guarded, with_command].map(|earlier| {
        show_message(&status_bar, None);
        status_bar.shell.context.update(|app| {
            StatusMessage::set_standing_text(app, Some("3 of 17".into()));
            StatusMessage::restore(app, earlier);
        });
        (status_bar.shell.status(), status_bar.shell.context.read(StatusMessage::command), state_for_agent(&status_bar, &[]).to_string())
    });

    // Assert
    let [(guarded_text, guarded_command, guarded_state), (text, command, _)] = shown;
    assert_eq!((guarded_text.as_str(), guarded_command), ("token7413 was not found.", None));
    assert!(!guarded_state.contains("token7413") && guarded_state.contains("3 of 17"), "{guarded_state}");
    assert_eq!((text.as_str(), command), (MESSAGE, Some(WORKS)));
}
