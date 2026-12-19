//! Integration tests for [`TaskbarButton`]: how features show progress on the main window's button in the taskbar (MAINWIN-049), with a system that the test
//! plays.

use std::{cell::RefCell, io, rc::Rc};

use rustide_user_interface::{TaskbarButton, TaskbarProgress};
use serde_json::{Value, json};

use crate::file_command_shell::FileCommandShell;

/// What a system was asked to show, one after the other.
type Asked = Rc<RefCell<Vec<Option<TaskbarProgress>>>>;

/// A share of three quarters, not failed.
const SHARE: TaskbarProgress = TaskbarProgress::Share { completed: 9, total: 12, has_failed: false };

/// Shows `progress` for the thing `id`, or takes it away, as a feature does.
fn show(shell: &FileCommandShell, id: &'static str, progress: Option<TaskbarProgress>) {
    shell.context.update(|app| TaskbarButton::show(app, id, progress));
    shell.context.run_until_parked();
}

/// Connects the button to a system that answers each time with what `answer` returns, and returns what it is asked.
fn connect(shell: &FileCommandShell, answer: fn() -> io::Result<()>) -> Asked {
    let asked = Asked::default();
    let recorded = Rc::clone(&asked);
    let system = Rc::new(move |progress| {
        recorded.borrow_mut().push(progress);
        answer()
    });
    shell.context.update(|app| TaskbarButton::connect(app, system));
    shell.context.run_until_parked();
    asked
}

/// Returns the state of the button.
fn state(shell: &FileCommandShell) -> Value {
    shell.state("shell.taskbar-button")
}

/// Covers MAINWIN-049: everything the button can show can be read, also without a system to show it, which is so in a test and without a main window.
#[test]
fn show_when_there_is_no_taskbar_should_say_in_the_state_what_would_be_shown() {
    // Arrange
    let cases = [
        (Some(TaskbarProgress::WithoutShare), json!({ "shows": "withoutShare" })),
        (Some(SHARE), json!({ "shows": "share", "completed": 9, "total": 12, "hasFailed": false })),
        (
            Some(TaskbarProgress::Share { completed: 12, total: 12, has_failed: true }),
            json!({ "shows": "share", "completed": 12, "total": 12, "hasFailed": true }),
        ),
        (None, json!({ "shows": "nothing" })),
    ];
    let shell = FileCommandShell::new().expect("the shell can be set up");
    assert_eq!(state(&shell), json!({ "shows": "nothing" }), "at first");

    for (progress, expected) in cases {
        // Act
        show(&shell, "test.first", progress);

        // Assert
        assert_eq!(state(&shell), expected);
    }
}

/// Covers MAINWIN-049: of several things the one that began first shows, however often the others change, and the next one when it ends. A thing that begins
/// again begins last.
#[test]
fn show_when_several_things_run_should_show_the_one_that_began_first() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let asked = connect(&shell, || Ok(()));
    let share = |completed| Some(TaskbarProgress::Share { completed, total: 12, has_failed: false });
    let failed = Some(TaskbarProgress::Share { completed: 1, total: 2, has_failed: true });
    let band = Some(TaskbarProgress::WithoutShare);
    let steps = [
        ("test.first", band, band),
        // An error does not come before what began earlier.
        ("test.second", failed, band),
        ("test.first", share(1), share(1)),
        ("test.third", share(5), share(1)),
        ("test.third", None, share(1)),
        ("test.first", None, failed),
        ("test.first", share(7), failed),
        ("test.second", None, share(7)),
        ("test.first", None, None),
        ("test.never-shown", None, None),
    ];

    for (id, progress, expected) in steps {
        // Act
        show(&shell, id, progress);

        // Assert
        assert_eq!(asked.borrow().last().copied().flatten(), expected, "after {id}: {progress:?}");
    }
    assert_eq!(asked.borrow().as_slice(), [band, share(1), failed, share(7), None], "the system is asked only when something else is to be seen");
}

/// Covers MAINWIN-049: the main window may open after something has begun, and the system may say that it has a new button.
#[test]
fn connect_when_something_shows_already_should_ask_the_system_for_it_and_again_when_the_button_is_new() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let without_anything = connect(&shell, || Ok(()));
    shell.context.update(TaskbarButton::show_again);
    show(&shell, "test.first", Some(SHARE));

    // Act
    let asked = connect(&shell, || Ok(()));
    let at_first = asked.borrow().clone();
    shell.context.update(TaskbarButton::show_again);
    let when_new = asked.borrow().clone();

    // Assert
    assert_eq!(without_anything.borrow().as_slice(), [Some(SHARE)], "an empty button needs no words, and the system that was replaced is asked no more");
    assert_eq!((at_first, when_new), (vec![Some(SHARE)], vec![Some(SHARE), Some(SHARE)]));
}

/// Covers MAINWIN-049: where a system refuses, nothing is reported, since the status bar shows the same, and it is asked again for the next change.
#[test]
fn show_when_the_system_refuses_should_report_nothing_and_go_on() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let asked = connect(&shell, || Err(io::Error::other("this desktop has no such thing")));
    let before = (shell.status(), shell.state("error-list.entries"), shell.state("output.text"));

    // Act
    show(&shell, "test.first", Some(TaskbarProgress::WithoutShare));
    show(&shell, "test.first", Some(SHARE));

    // Assert
    assert_eq!(asked.borrow().as_slice(), [Some(TaskbarProgress::WithoutShare), Some(SHARE)]);
    assert_eq!(state(&shell), json!({ "shows": "share", "completed": 9, "total": 12, "hasFailed": false }), "what was asked for can be read all the same");
    assert_eq!((shell.status(), shell.state("error-list.entries"), shell.state("output.text")), before);
}
