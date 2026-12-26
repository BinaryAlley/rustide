//! Integration tests for finding and replacing in the two texts of a comparison (COMPARE-047).

use std::path::PathBuf;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, StateRegistry, active_document};
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::{quick_find_shell::QuickFindShell, replace_shell::open_to_replace};

/// The text of the file, with two matches of "word" more than the earlier one.
const NOW: &str = "first word\nword word\nlast\n";

/// The earlier text.
const EARLIER: &str = "first word\nlast\n";

/// Opens a comparison of [`EARLIER`] with a file that holds [`NOW`], whose tab stays open too.
///
/// # Errors
///
/// Returns why there is none.
fn compare(shell: &QuickFindShell) -> Result<(), String> {
    let file = PathBuf::from(shell.open("Sample.txt", NOW)?);
    let comparison = ComparisonWithFile {
        file: file.clone(),
        earlier_path: file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: EARLIER.to_owned(), encoding: TextEncoding::Utf8, line_ending: None },
        version: "Working tree".into(),
    };
    shell.context.update(|app| comparison.open(app))?;
    shell.settle();
    Ok(())
}

/// Returns the text on `side` and the start and end of what is selected there.
///
/// # Errors
///
/// Returns that no comparison is active or its text is not there.
fn side(shell: &QuickFindShell, side: ComparedSide) -> Result<(String, usize, usize), String> {
    shell.context.read(|app| {
        let entry = active_document(app).ok_or("no tab is open")?;
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().map_err(|_| "the active tab is no comparison")?;
        let model = comparison.read(app).editor(side).read(app).model().ok_or("the text is not there")?;
        let selected = model.selection().range();
        Ok((model.snapshot().to_text(), selected.start.get(), selected.end.get()))
    })
}

/// Returns the state of the box of the text that is called `side`.
fn box_of(shell: &QuickFindShell, side: &str) -> Value {
    let boxes = shell.state("quick-find.boxes");
    boxes.as_array().and_then(|all| all.iter().find(|entry| entry["side"] == side)).cloned().unwrap_or_default()
}

/// Covers COMPARE-047: the box is that of the side with the keyboard, each side has its own, and a step selects a match on that side only.
#[test]
fn quick_find_when_run_in_a_comparison_should_search_the_side_with_the_keyboard() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");

    // Act
    let opened = shell.run("edit.quick-find", &[]);

    // Assert
    shell.find("word");
    let right = box_of(&shell, "right");
    let closed_left = box_of(&shell, "left");
    shell.run("comparison.switch-side", &[]);
    shell.run("edit.quick-find", &[]);
    shell.find("word");
    let left = box_of(&shell, "left");
    let before = side(&shell, ComparedSide::Right).expect("the right text is there");
    shell.run("comparison.go-to-difference", &[("index", "0")]);
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!((&right["isOpen"], &right["matchCount"]), (&Value::Bool(true), &3.into()), "{right}");
    assert_eq!(closed_left["isOpen"], false, "{closed_left}");
    assert_eq!((&left["isOpen"], &left["matchCount"]), (&Value::Bool(true), &1.into()), "{left}");
    assert_eq!(before.0, NOW);
}

/// Covers COMPARE-047: a step from match to match stays in the side.
#[test]
fn find_next_when_the_left_text_has_the_keyboard_should_select_a_match_there() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    shell.run("comparison.switch-side", &[]);
    shell.run("edit.quick-find", &[]);
    shell.find("last");
    let right_before = side(&shell, ComparedSide::Right).expect("the right text is there");

    // Act
    let outcome = shell.run("quick-find.find-next", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(side(&shell, ComparedSide::Left), Ok((EARLIER.to_owned(), 11, 15)));
    assert_eq!(side(&shell, ComparedSide::Right), Ok(right_before));
}

/// Covers COMPARE-047 and COMPARE-048: what is replaced at the right is replaced in the document, and the left text stays as it is.
#[test]
fn replace_all_when_run_in_a_comparison_should_change_the_right_text_only() {
    for (is_left, expected) in [(false, "first term\nterm term\nlast\n"), (true, NOW)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        compare(&shell).expect("the comparison opens");
        if is_left {
            shell.run("comparison.switch-side", &[]);
        }
        open_to_replace(&shell, ("word", "term"));

        // Act
        let outcome = shell.run("quick-find.replace-all", &[]);

        // Assert
        let texts = [ComparedSide::Left, ComparedSide::Right].map(|each| side(&shell, each).map(|(text, ..)| text));
        assert_eq!(texts, [Ok(EARLIER.to_owned()), Ok(expected.to_owned())], "left: {is_left}: {outcome:?}");
    }
}

/// Covers COMPARE-047: one match after the other can be replaced at the right.
#[test]
fn replace_next_when_run_at_the_right_should_replace_the_selected_match() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    open_to_replace(&shell, ("last", "end"));
    shell.run("quick-find.find-next", &[]);

    // Act
    let outcome = shell.run("quick-find.replace-next", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(side(&shell, ComparedSide::Right).map(|(text, ..)| text), Ok("first word\nword word\nend\n".to_owned()));
}

/// Covers COMPARE-105 until agents may read comparisons: an agent neither searches one nor reads what was searched for there.
#[test]
fn quick_find_when_an_agent_asks_in_a_comparison_should_refuse() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    shell.run("edit.quick-find", &[]);
    shell.find("last");

    // Act
    let outcome = shell.run_as_an_agent("edit.quick-find", &[]);

    // Assert
    let told = shell.as_an_agent(|app| StateRegistry::read(app, "quick-find.boxes")).unwrap_or_default();
    assert_ne!(outcome, CommandOutcome::Completed);
    assert!(told.as_array().is_some_and(|all| all.iter().all(|entry| entry.get("side").is_none())), "{told}");
    assert!(shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("edit.quick-find"))), "a person can still search it");
}
