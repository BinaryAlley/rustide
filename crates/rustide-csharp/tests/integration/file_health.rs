//! Behavior tests for the file health indicator and the commands that go from one issue to the next (DIAG-061, DIAG-062 in specs/editor/diagnostics.md), in a
//! window, with a language host that the test plays.

use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Modifiers, Pixels};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, Setting, StatusMessage};
use serde_json::{Value, json};

use crate::{
    diagnostics_drawing::DrawnShell,
    diagnostics_shell::{Diagnostic, outcome_of},
};

/// The setting for the indicator (DIAG-061).
const SHOW_FILE_HEALTH_INDICATOR: Setting<bool> = Setting { name: "editor.show-file-health-indicator", default: true, description: "" };

/// The debug selector of the indicator.
const INDICATOR: &str = "editor-file-health";

/// A file with a message, an error, a warning and an error in this order.
const SAMPLE: &str = "aa bb cc dd\n";

/// Returns what is found in [`SAMPLE`].
fn sample_diagnostics() -> [Diagnostic; 4] {
    [Diagnostic::new("message", 0..2), Diagnostic::new("error", 3..5), Diagnostic::new("warning", 6..8), Diagnostic::new("error", 9..11)]
}

/// Returns what the state tells of a file with `error_count` errors and `warning_count` warnings, after `reached` was gone to.
fn health(error_count: usize, warning_count: usize, reached: Option<&str>) -> Value {
    json!({ "errorCount": error_count, "warningCount": warning_count, "reachedSeverity": reached })
}

impl DrawnShell {
    /// Returns where the part `selector` of the indicator is drawn, if it is.
    fn part(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(selector)
    }

    /// Clicks on the part `selector` of the indicator, and draws what came of it.
    ///
    /// # Errors
    ///
    /// Returns that it is not drawn.
    fn click(&mut self, selector: &'static str) -> Result<(), String> {
        let place = self.part(selector).ok_or_else(|| format!("{selector} is not drawn"))?;
        self.window.simulate_click(place.center(), Modifiers::none());
        self.draw();
        Ok(())
    }

    /// Returns the offset of the caret.
    fn caret(&self) -> Value {
        self.diagnostics.shell.active_state("selection").get("head").cloned().unwrap_or_default()
    }

    /// Returns what the indicator tells agents.
    fn health(&self) -> Value {
        self.diagnostics.shell.active_state("fileHealth")
    }
}

/// Covers DIAG-061: the indicator tells the numbers of errors and warnings, a 0 too, or that there is nothing, and agents read the same.
#[test]
fn open_file_when_the_answer_comes_should_tell_the_health_of_the_file() {
    let parts = ["editor-error-count", "editor-warning-count", "editor-previous-issue", "editor-next-issue", "icon-test-passed"];
    let numbers = [true, true, true, true, false];
    let cases = [
        ("errors and a warning", sample_diagnostics().to_vec(), health(2, 1, None), numbers),
        ("a warning alone", vec![Diagnostic::new("warning", 0..2)], health(0, 1, None), numbers),
        ("a message alone", vec![Diagnostic::new("message", 0..2)], health(0, 0, None), [false, false, false, false, true]),
        ("nothing", Vec::new(), health(0, 0, None), [false, false, false, false, true]),
    ];
    for (case, found, expected, drawn) in cases {
        // Act
        let mut shell = DrawnShell::new(SAMPLE, &found).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Assert
        assert_eq!(shell.health(), expected, "case: {case}");
        assert_eq!(parts.map(|part| shell.part(part).is_some()), drawn, "case: {case}");
        let zoom_box = shell.part("editor-zoom-box").expect("the zoom box is drawn");
        let indicator = shell.part(INDICATOR).expect("the indicator is drawn");
        let position = shell.part("editor-caret-position").expect("the place of the caret is drawn");
        assert!(zoom_box.right() < indicator.left() && indicator.right() < position.left(), "case: {case}: the indicator is not right of the zoom box");
    }
}

/// Covers DIAG-042 and DIAG-061: when diagnostics were left out, agents read which numbers can be too small. What is less bad is left out first, so the
/// numbers of what is worse than something that is there are right.
#[test]
fn open_file_when_diagnostics_were_left_out_should_tell_which_numbers_can_be_too_small() {
    let (error, warning, message) = (Diagnostic::new("error", 0..2), Diagnostic::new("warning", 3..5), Diagnostic::new("message", 6..8));
    let cases = [
        ("errors alone", vec![error.clone()], json!(["errors", "warnings"])),
        ("a warning too", vec![error.clone(), warning.clone()], json!(["warnings"])),
        ("a message too", vec![error, warning, message], Value::Null),
    ];
    for (case, found, expected) in cases {
        // Arrange
        let mut shell = DrawnShell::waiting(SAMPLE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.diagnostics.request(1).expect("the document is asked about");
        let mut outcome = outcome_of(SAMPLE, &found);
        outcome["omittedCount"] = json!(3);

        // Act
        shell.diagnostics.answer(&request, &outcome).expect("the application reads");

        // Assert
        assert!(shell.diagnostics.shell.wait_until(|_| !shell.health().is_null()), "case: {case}: the answer was not taken");
        shell.draw();
        assert_eq!(shell.health().get("incompleteCounts").cloned().unwrap_or_default(), expected, "case: {case}");
        assert!(shell.part("editor-error-count").is_some(), "case: {case}: the numbers are not drawn");
    }
}

/// Covers DIAG-036 and DIAG-061: before the first answer nothing is known, so the indicator is not there.
#[test]
fn open_file_when_no_answer_has_come_should_show_no_indicator() {
    // Act
    let mut shell = DrawnShell::waiting(SAMPLE).expect("the file opens");

    // Assert
    assert_eq!((shell.health(), shell.part(INDICATOR)), (Value::Null, None));
}

/// Covers DIAG-061 and OPTEDITOR-001: the setting takes the indicator away and brings it back at once.
#[test]
fn set_when_the_setting_of_the_indicator_changes_should_hide_and_show_it() {
    // Arrange
    let mut shell = DrawnShell::new(SAMPLE, &sample_diagnostics()).expect("the file opens");

    for (is_on, expected) in [(false, Value::Null), (true, health(2, 1, None))] {
        // Act
        shell.diagnostics.choose(&SHOW_FILE_HEALTH_INDICATOR, is_on);
        shell.draw();

        // Assert
        assert_eq!((shell.health(), shell.part(INDICATOR).is_some()), (expected, is_on), "the setting is {is_on}");
    }
}

/// Covers DIAG-061: a click on either number shows the Error List.
#[test]
fn simulate_click_when_it_is_on_a_number_should_show_the_error_list() {
    // Arrange
    let mut shell = DrawnShell::new(SAMPLE, &sample_diagnostics()).expect("the file opens");
    let shown = Rc::new(Cell::new(0));
    let counted = Rc::clone(&shown);
    let show = Rc::new(move |_: &_, _: &mut _| {
        counted.set(counted.get() + 1);
        Ok(())
    });
    let command = Command::new(CommandId::new("view.error-list"), "Error List");
    shell.window.update(|_, app| CommandDispatcher::register(app, command, Some(show))).expect("no window has the command yet");

    // Act
    for part in ["editor-error-count", "editor-warning-count"] {
        shell.click(part).expect("the number is drawn");
    }

    // Assert
    assert_eq!(shown.get(), 2);
}

/// Covers DIAG-062: the arrows and the commands put the caret at the start of the next or previous error or warning, round at the ends, and the severity of the
/// one reached is told until the caret moves on.
#[test]
fn simulate_click_when_it_is_on_an_arrow_should_go_from_one_issue_to_the_next() {
    // Arrange
    let mut shell = DrawnShell::new(SAMPLE, &sample_diagnostics()).expect("the file opens");
    let steps = [
        ("editor-next-issue", 3, "error"),
        ("editor-next-issue", 6, "warning"),
        ("editor-next-issue", 9, "error"),
        ("editor-next-issue", 3, "error"),
        ("editor-previous-issue", 9, "error"),
        ("editor-previous-issue", 6, "warning"),
    ];

    for (index, (arrow, place, severity)) in steps.into_iter().enumerate() {
        // Act
        shell.click(arrow).expect("the arrow is drawn");

        // Assert
        assert_eq!((shell.caret(), shell.health()), (json!(place), health(2, 1, Some(severity))), "step {index}");
    }
    for (command, place) in [("edit.next-issue", 9), ("edit.previous-issue", 6)] {
        assert_eq!(shell.diagnostics.shell.run(command), CommandOutcome::Completed, "{command}");
        assert_eq!(shell.caret(), json!(place), "{command}");
    }
    shell.diagnostics.shell.run("editor.caret-right");
    assert_eq!(shell.health(), health(2, 1, None), "the caret has moved on");
}

/// Covers DIAG-062: with nothing to go to the caret stays, and the status bar says so.
#[test]
fn next_issue_when_there_is_none_should_say_so_in_the_status_bar() {
    for (case, shell) in [("nothing is wrong", DrawnShell::new(SAMPLE, &[])), ("no answer yet", DrawnShell::waiting(SAMPLE))] {
        // Arrange
        let mut shell = shell.unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let before = shell.window.update(|_, app| StatusMessage::text(app));

        // Act
        let outcome = shell.diagnostics.shell.run("edit.next-issue");

        // Assert
        let after = shell.window.update(|_, app| StatusMessage::text(app));
        assert_eq!((outcome, shell.caret()), (CommandOutcome::Completed, json!(0)), "case: {case}");
        assert!(after != before && after.contains("errors or warnings"), "case: {case}: {after}");
    }
}
