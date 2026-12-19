//! Integration tests for going from a message in [`rustide_output_window::OutputWindow`] to the code, and for the box around the message opened last
//! (OUTPUT-050 to OUTPUT-053, OUTPUT-056, BUILDBASE-005).

use std::{fs, path::Path};

use gpui::{Bounds, Hsla, Modifiers, Pixels, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::{OutputEntry, OutputMessage, Severity};
use serde_json::{Value, json};

use crate::output_window_shell::{OutputWindowShell, TextPlace, message, numbered, plain};

/// What a user, or an agent, does in the shell to open the place of the message in a line.
type WayToGo = fn(&mut OutputWindowShell, usize);

/// The code the messages of the tests name places in: 200 lines, each with its number from 1.
fn code() -> String {
    (1..=200).fold(String::new(), |text, number| text + "code " + &number.to_string() + "\n")
}

/// Returns the shell with the lines: 0 plain; 1 an error at line 100, column 6 of the file; 2 and 3 a warning of two lines at line 7 without a column; 4 a
/// message without a place; 5 an error at line 100 again.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_messages() -> Result<OutputWindowShell, String> {
    let shell = OutputWindowShell::new()?;
    let path = shell.write_file("Customer.txt", &code())?;
    let output = shell.register("Build")?;
    output.append([
        plain("Building the shop"),
        message("Customer.txt(100,6): error CS0103: no such name", Severity::Error, &path, 100, Some(6)),
        message("Customer.txt(7): warning CS0168: never used\n  in the second line", Severity::Warning, &path, 7, None),
        OutputEntry { message: Some(OutputMessage { severity: Severity::Error, place: None }), ..plain("error without place") },
        message("Customer.txt(100,6): error CS0103: no such name again", Severity::Error, &path, 100, Some(6)),
    ]);
    shell.settle();
    shell.window.run_until_parked();
    Ok(shell)
}

/// Opens the place of the message in the line `line` by double-clicking it.
fn double_click(shell: &mut OutputWindowShell, line: usize) {
    shell.double_click_text((line, 3));
}

/// Opens the place of the message in the line `line` by pressing Enter on it.
fn press_enter(shell: &mut OutputWindowShell, line: usize) {
    shell.click_text((line, 3), Modifiers::none());
    shell.press("enter");
}

/// Opens the place of the message in the line `line` with the first row of the context menu that is about messages.
fn choose_from_the_menu(shell: &mut OutputWindowShell, line: usize) {
    shell.right_click_text((line, 3));
    shell.click("menu-0-row-3");
}

/// Opens the place of the message in the line `line` with the command, as an agent does.
fn run_the_command(shell: &mut OutputWindowShell, line: usize) {
    shell.run("output.go-to-message", &[("line", &line.to_string())]);
}

/// Covers OUTPUT-050, OUTPUT-051, OUTPUT-056 and OUTPUT-061: the file opens with the line in view and the caret at the column, and the editor has the focus,
/// also from the second line of a message.
#[test]
fn double_click_text_when_the_line_belongs_to_a_message_should_open_its_place_in_the_editor() {
    let ways: [(&str, WayToGo); 4] =
        [("double click", double_click), ("Enter", press_enter), ("context menu", choose_from_the_menu), ("command", run_the_command)];
    for (name, go) in ways {
        for (line, expected_line, expected_character) in [(1, 100, 6), (2, 7, 1), (3, 7, 1)] {
            // Arrange
            let mut shell = shell_with_messages().expect("the shell can be set up");

            // Act
            go(&mut shell, line);
            shell.wait_for_document();

            // Assert
            let editor = shell.editor();
            let number = |field: &str| editor.get(field).and_then(Value::as_u64).unwrap_or_default();
            assert_eq!(editor.get("caret"), Some(&json!({ "line": expected_line, "character": expected_character })), "{name}, line {line}: {editor}");
            let (first, count) = (number("firstVisibleLine"), number("visibleRowCount"));
            assert!((first..first + count).contains(&expected_line), "{name}, line {line}: {count} lines from {first} on are visible");
            shell.press("shift-right");
            let selection = shell.editor().get("selection").cloned().unwrap_or_default();
            assert_ne!(selection.get("anchor"), selection.get("head"), "{name}, line {line}: the editor does not have the focus");
        }
    }
}

/// Covers OUTPUT-050: on a line that names no place, a message or not, a double click selects the word, and Enter does nothing.
#[test]
fn double_click_text_when_the_line_names_no_place_should_select_the_word_and_open_nothing() {
    for (line, expected) in [(0, "Building"), (4, "error")] {
        // Arrange
        let mut shell = shell_with_messages().expect("the shell can be set up");

        // Act
        double_click(&mut shell, line);
        let selected = shell.copy();
        shell.press("enter");
        shell.settle();

        // Assert
        assert_eq!(selected, expected, "line {line}");
        assert_eq!(shell.state("shell.documents").get("documents"), Some(&json!([])), "line {line}");
        assert_eq!(shell.field("openedLine"), Value::Null, "line {line}");
    }
}

/// Covers OUTPUT-050: the editor may be anywhere in the file that is open already; the place comes into view all the same.
#[test]
fn double_click_text_when_the_file_is_open_already_should_go_to_the_place_in_it() {
    // Arrange
    let mut shell = shell_with_messages().expect("the shell can be set up");
    double_click(&mut shell, 2);
    shell.wait_for_document();
    shell.show();

    // Act
    double_click(&mut shell, 5);
    shell.settle();

    // Assert
    assert_eq!(shell.editor().get("caret"), Some(&json!({ "line": 100, "character": 6 })));
    assert_eq!(shell.state("shell.documents").get("documents").and_then(Value::as_array).map(Vec::len), Some(1));
}

/// Returns the colors near the left and the right end of `row`, where no text and no selection is.
fn ends_of(shell: &mut OutputWindowShell, row: Bounds<Pixels>) -> [Option<Hsla>; 2] {
    [point(row.left() + px(4.0), row.center().y), point(row.right() - px(4.0), row.center().y)].map(|position| shell.color_at(position))
}

/// Returns which of the lines 0 to 5 have the box of the message opened last.
fn boxed_lines(shell: &mut OutputWindowShell) -> Vec<usize> {
    let fill = shell.color(|theme| theme.colors.output_opened_line_fill);
    let mut boxed = Vec::new();
    for line in 0..6 {
        let row = shell.row(line).unwrap_or_default();
        let ends = ends_of(shell, row);
        assert_eq!(ends[0], ends[1], "line {line}: the box does not go over the full row");
        if ends[0] == Some(fill) {
            boxed.push(line);
        }
    }
    boxed
}

/// Covers OUTPUT-053 and THEMEDARK-212: the box is over the full row of the message opened last, by a person or an agent, until another one is opened. Moving
/// the caret does not take it away, and neither do lines that arrive.
#[test]
fn render_when_places_were_opened_should_mark_the_last_one_only() {
    // Arrange
    let mut shell = shell_with_messages().expect("the shell can be set up");
    let before = (boxed_lines(&mut shell), shell.field("openedLine"));

    // Act
    double_click(&mut shell, 1);
    shell.wait_for_document();
    let first = (boxed_lines(&mut shell), shell.field("openedLine"));
    shell.show();
    shell.click_text((0, 2), Modifiers::none());
    let after_moving = boxed_lines(&mut shell);
    run_the_command(&mut shell, 5);
    shell.settle();
    let second = (boxed_lines(&mut shell), shell.field("openedLine"));

    // Assert
    assert_eq!(before, (vec![], Value::Null));
    assert_eq!(first, (vec![1], json!(1)));
    assert_eq!(after_moving, [1]);
    assert_eq!(second, (vec![5], json!(5)));
}

/// Covers OUTPUT-053 and OUTPUT-011: the box goes when the output is emptied, and belongs to its own output.
#[test]
fn render_when_the_output_is_emptied_or_another_is_chosen_should_show_no_box() {
    // Arrange
    let mut shell = shell_with_messages().expect("the shell can be set up");
    let other = shell.register("Git").expect("the name is new");
    other.append(numbered(6));
    shell.settle();
    double_click(&mut shell, 1);
    shell.wait_for_document();

    // Act
    shell.run("output.select-source", &[("name", "Git")]);
    let in_the_other = (boxed_lines(&mut shell), shell.field("openedLine"));
    shell.run("output.select-source", &[("name", "Build")]);
    let after_returning = (boxed_lines(&mut shell), shell.field("openedLine"));
    shell.run("output.select-source", &[("name", "Git")]);
    run_the_command(&mut shell, 1);
    drop(other.clear());
    other.append(numbered(6));
    shell.settle();

    // Assert
    assert_eq!(in_the_other, (vec![], Value::Null));
    assert_eq!(after_returning, (vec![1], json!(1)));
    assert_eq!((boxed_lines(&mut shell), shell.field("openedLine")), (vec![], Value::Null));
}

/// Covers OUTPUT-053: emptying the output that has the box takes the box away, also when as many lines follow.
#[test]
fn render_when_the_output_with_the_box_is_emptied_should_show_no_box() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines([]).expect("the shell can be set up");
    let path = shell.write_file("Customer.txt", &code()).expect("the file can be written");
    output.append([message("Customer.txt(7): warning CS0168: never used", Severity::Warning, &path, 7, None)]);
    output.append(numbered(5));
    shell.settle();
    run_the_command(&mut shell, 0);
    shell.settle();
    let before = boxed_lines(&mut shell);

    // Act
    drop(output.clear());
    output.append(numbered(6));
    shell.settle();

    // Assert
    assert_eq!(before, [0]);
    assert_eq!((boxed_lines(&mut shell), shell.field("openedLine")), (vec![], Value::Null));
}

/// Covers OUTCOLOR-005: in the box, selected text still has the fill of a selection.
#[test]
fn render_when_text_in_the_box_is_selected_should_draw_the_selection_over_the_box() {
    // Arrange
    let mut shell = shell_with_messages().expect("the shell can be set up");
    double_click(&mut shell, 1);
    shell.wait_for_document();
    shell.show();

    // Act
    shell.drag((1, 0), (1, 8));

    // Assert
    let (selected, boxed) = (shell.color(|theme| theme.colors.selection_fill), shell.color(|theme| theme.colors.output_opened_line_fill));
    let places: [(TextPlace, Hsla); 3] = [((1, 2), selected), ((1, 7), selected), ((1, 12), boxed)];
    for (place, expected) in places {
        let position = shell.point_in(place);
        assert_eq!(shell.color_at(position), Some(expected), "place: {place:?}");
    }
}

/// Covers BUILDBASE-005 and NAVHIST-024: opening a place records the window and then the document, and going back activates the window with the caret on the
/// line it was on.
#[test]
fn double_click_text_when_a_place_is_opened_should_record_the_window_then_the_document() {
    // Arrange
    let mut shell = shell_with_messages().expect("the shell can be set up");
    double_click(&mut shell, 1);
    shell.wait_for_document();
    let rows = shell.state("shell.navigation-history").get("rows").and_then(Value::as_array).cloned().unwrap_or_default();

    // Act
    shell.run("view.navigate-backward", &[]);

    // Assert
    let kinds: Vec<&Value> = rows.iter().filter_map(|row| row.get("kind")).collect();
    assert_eq!(kinds.first(), Some(&&json!("document")), "the newest place is the document: {rows:?}");
    assert_eq!(rows.get(1).and_then(|row| row.get("toolWindow")), Some(&json!("output")), "rows: {rows:?}");
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("output")));
    assert_eq!(shell.caret().map(|(line, _)| line), Some(1));
}

/// Covers OUTPUT-056 and AGENTS.md rule 30: without a line, the command acts on the line of the caret, and does not look as if it had worked when that names
/// no place.
#[test]
fn run_when_no_line_is_given_should_use_the_line_of_the_caret() {
    for (line, opened) in [(0, Value::Null), (1, json!(1))] {
        // Arrange
        let mut shell = shell_with_messages().expect("the shell can be set up");
        shell.click_text((line, 2), Modifiers::none());

        // Act
        let outcome = shell.run("output.go-to-message", &[]);

        // Assert
        let has_run = outcome == CommandOutcome::Completed;
        assert_eq!(has_run, !opened.is_null(), "line {line}: {outcome:?}");
        assert_eq!(shell.field("openedLine"), opened, "line {line}");
    }
}

/// Covers OUTPUT-056 and OUTPUT-062: the toolbar's button opens the place of the message of the caret's line, and is disabled where that names none.
#[test]
fn click_button_when_the_caret_is_on_a_message_should_open_its_place() {
    for (line, opened) in [(0, Value::Null), (1, json!(1))] {
        // Arrange
        let mut shell = shell_with_messages().expect("the shell can be set up");
        shell.click_text((line, 3), Modifiers::none());
        let is_enabled = shell.toolbar_entry("output.go-to-message").get("isEnabled").cloned();

        // Act
        shell.click("output.go-to-message-button");

        // Assert
        assert_eq!(is_enabled, Some(json!(!opened.is_null())), "line {line}");
        assert_eq!(shell.field("openedLine"), opened, "line {line}");
    }
}

/// Covers OUTPUT-052 and AGENTS.md rule 24: a file that is gone is opened as any other, and its document says why it cannot be read.
#[test]
fn double_click_text_when_the_file_is_gone_should_open_a_document_that_says_so() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    let output = shell.register("Build").expect("the name is new");
    let path = shell.write_file("Gone.txt", "").expect("the file can be written");
    fs::remove_file(&path).expect("the file can be removed");
    output.append([message("Gone.txt(1): error: gone", Severity::Error, Path::new(&path), 1, None)]);
    shell.settle();

    // Act
    double_click(&mut shell, 0);
    shell.wait_for_document();

    // Assert
    assert_eq!(shell.editor().get("status"), Some(&json!("failed")), "editor: {}", shell.editor());
    assert_eq!(shell.field("openedLine"), json!(0));
}
