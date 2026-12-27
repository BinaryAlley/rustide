//! Integration tests for the setting that edits a rectangle as one box (EDITOR-144, OPTEDITOR-002).

use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// Whether a rectangle is one box.
const SETTING: &str = "editor.box-selection";

/// Returns the shell with `Text.txt` open, whose rectangles are boxes when `is_on`.
///
/// # Errors
///
/// Returns why the document could not be opened.
fn open(is_on: bool, text: &str) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    fixture.choose_setting(SETTING, json!(is_on));
    fixture.open("Text.txt", text)?;
    Ok(fixture)
}

/// Selects the two characters in the second and third column of the first two lines, as Shift+Alt with the arrows does.
fn select_two_rows(fixture: &EditorFixture) {
    fixture.run("editor.set-selection", &[("anchor", "1"), ("head", "1")]);
    for id in ["editor.column-extend-down", "editor.column-extend-right", "editor.column-extend-right"] {
        fixture.run(id, &[]);
    }
}

/// Returns how many carets the active document has.
fn caret_count(fixture: &EditorFixture) -> Option<usize> {
    fixture.state().get("selections").and_then(Value::as_array).map(Vec::len)
}

/// Covers EDITOR-144 and EDITOR-103: an arrow key leaves a box with one caret, and moves every caret without the setting. A change of the setting counts for
/// the rectangle that is selected.
#[test]
fn arrow_key_when_a_rectangle_is_selected_should_do_what_the_setting_says() {
    for (at_first, is_on, expected) in [(true, true, 1), (false, false, 2), (false, true, 1), (true, false, 2)] {
        // Arrange
        let fixture = open(at_first, "abcd\nabcd\nabcd").expect("the file opens");
        select_two_rows(&fixture);
        let before = caret_count(&fixture);

        // Act
        fixture.choose_setting(SETTING, json!(is_on));
        fixture.run("editor.caret-right", &[]);

        // Assert
        assert_eq!((before, caret_count(&fixture)), (Some(2), Some(expected)), "{at_first}, then {is_on}");
    }
}

/// Covers EDITOR-144: a box that is copied or cut is pasted as a box at one caret; without the setting its lines are pasted as they are.
#[test]
fn paste_when_a_rectangle_was_copied_should_do_what_the_setting_says() {
    for (is_on, expected) in [(true, "bcabcd\nbcabcd\nabcd"), (false, "bc\nbcabcd\nabcd\nabcd")] {
        // Arrange
        let fixture = open(is_on, "abcd\nabcd\nabcd").expect("the file opens");
        select_two_rows(&fixture);

        // Act
        fixture.run("edit.copy", &[]);
        fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        fixture.run("edit.paste", &[]);
        let pasted = fixture.text();
        fixture.run("edit.undo", &[]);
        select_two_rows(&fixture);
        fixture.run("edit.cut", &[]);
        fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        fixture.run("edit.paste", &[]);

        // Assert
        assert_eq!(pasted, expected, "{is_on}");
        assert_eq!(fixture.text(), expected.replacen("abcd", "ad", 2), "{is_on}: cut");
    }
}

/// Covers EDITOR-144 and EDITOR-071: text that was no box, and a whole line, are pasted as always while the setting is on.
#[test]
fn paste_when_no_box_was_copied_should_be_as_without_the_setting() {
    for (anchor, head, expected) in [("0", "8", "ab\ncd\nabab\ncd\nab"), ("0", "0", "ab\nab\ncd\nab")] {
        // Arrange
        let fixture = open(true, "ab\ncd\nab").expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", anchor), ("head", head)]);

        // Act
        fixture.run("edit.copy", &[]);
        fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        fixture.run("edit.paste", &[]);

        // Assert
        assert_eq!(fixture.text(), expected, "{anchor} to {head}");
    }
}
