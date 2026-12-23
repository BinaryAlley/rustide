//! Integration tests for the red marks of the counters and the headings, whose clicks belong to stage 2 (TESTEXP-040, TESTEXP-045, NOTDONE-003 to
//! NOTDONE-006).

use std::rc::Rc;

use gpui::{Bounds, Pixels, VisualTestContext};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, to_color};
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, click};

/// The command of a click on a counter.
const FILTER_BY_STATE: &str = "test.filter-by-state";

/// The command of a click on a heading.
const SORT: &str = "test.sort";

/// Returns `isImplemented` of everything that the field `field` of the window's state lists.
fn marks(shell: &TestExplorerShell, field: &str) -> Vec<Value> {
    shell.window_state(field).as_array().into_iter().flatten().map(|entry| entry.get("isImplemented").cloned().unwrap_or_default()).collect()
}

/// Makes `command` one that works, as the change that builds it will.
fn implement(shell: &TestExplorerShell, command: &'static str) {
    let registered = shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(command), "Built"), Some(Rc::new(|_, _| Ok(())))));
    assert!(registered.is_ok(), "{command}: {registered:?}");
    shell.context.update(|app| app.refresh_windows());
    shell.context.run_until_parked();
}

/// Returns how many washes of the not-implemented red `window` has painted inside `place`.
fn washes_in(window: &mut VisualTestContext, place: Bounds<Pixels>) -> usize {
    let wash = to_color(Theme::dark().colors.not_implemented_icon_wash);
    window.update(|drawn, _| {
        let area = place.scale(drawn.scale_factor());
        drawn.painted_quads().iter().filter(|quad| quad.background.as_solid() == Some(wash) && area.contains(&quad.bounds.center())).count()
    })
}

/// Covers TESTEXP-040, TESTEXP-045, NOTDONE-005 and NOTDONE-006: the state says of each counter and each column that it does nothing yet, until its command
/// is built.
#[test]
fn window_state_when_the_commands_of_stage_2_are_not_built_should_mark_the_counters_and_the_columns() {
    for (field, command) in [("counters", FILTER_BY_STATE), ("columns", SORT)] {
        // Arrange
        let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

        // Act
        let before = marks(&shell, field);
        implement(&shell, command);
        let after = marks(&shell, field);

        // Assert
        assert_eq!((before.len(), after.len()), (4, 4), "{field}");
        assert!(before.iter().all(|mark| *mark == json!(false)), "{field}: {before:?}");
        assert!(after.iter().all(|mark| *mark == json!(true)), "{field}: {after:?}");
    }
}

/// Covers TESTEXP-040 and NOTDONE-003: each counter has the red wash over its glyph, and loses it when its command is built.
#[test]
fn counters_when_their_command_is_not_built_should_have_the_red_wash() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    let counters = ["test-counter-all", "test-counter-passed", "test-counter-failed", "test-counter-notRun"];

    // Act
    let washes = |drawn: &mut VisualTestContext| {
        counters.map(|counter| {
            let place = bounds_of(drawn, counter);
            washes_in(drawn, place)
        })
    };
    let before = washes(&mut window);
    implement(&shell, FILTER_BY_STATE);
    let after = washes(&mut window);

    // Assert
    assert_eq!((before, after), ([1; 4], [0; 4]));
}

/// Covers TESTEXP-040, TESTEXP-045 and AGENTS.md rule 30: a click on a counter or on a heading says that this is not available yet, and changes nothing.
#[test]
fn counter_and_heading_when_clicked_should_say_that_they_do_nothing_yet() {
    for (control, command) in [("test-counter-passed", FILTER_BY_STATE), ("test-explorer-heading-duration", SORT)] {
        // Arrange
        let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
        let mut window = shell.open_window();
        let (names, status_before) = (shell.names(), shell.status_bar());

        // Act
        click(&mut window, control);
        let status = shell.status_bar();

        // Assert
        assert_ne!(status, status_before, "{control}");
        let CommandOutcome::NotImplemented { message } = shell.run(command, &[]) else { panic!("{command} is not a placeholder") };
        assert_eq!(status, message, "{control}");
        assert_eq!(shell.names(), names, "{control}");
    }
}
