//! Integration tests of the review of the text editor's options (specs/options/pages/text-editor.md): what happens when one of them is used while something
//! else is under way, two of them together, and values in the settings file that make no sense.

use std::sync::Arc;

use gpui::{Modifiers, MouseButton, Pixels, Point, point, px};
use rustide_commands::CommandOutcome;
use rustide_language::fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService};
use rustide_testkit::Override;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    sticky_scroll::{code, put_caret_on, scroll_down, shell_with_code, sticky_numbers},
    text_editor::selections,
    text_surface_shell::{SurfaceShell, line_range, place_of},
};

/// The text of the tests about dragging, of which "two " (4 to 8) is selected.
const TEXT: &str = "one two three\nfour five\n";

/// [`TEXT`] after "two " was dropped before "five".
const MOVED: &str = "one three\nfour two five\n";

/// What a case is about, and what selects something else during the drag.
type SelectingElse = (&'static str, fn(&mut SurfaceShell));

/// Opens [`TEXT`], selects "two " and drags it before the character at `offset`, without letting go. Returns the window and where the pointer is.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn shell_with_drag(offset: usize) -> Result<(SurfaceShell, Point<Pixels>), String> {
    let mut shell = SurfaceShell::new("Text.txt", TEXT)?;
    shell.run("editor.set-selection", &[("anchor", "4"), ("head", "8")]);
    let (from, center) = (place_of(&mut shell, 5..6), place_of(&mut shell, offset..offset + 1));
    let to = point(center.x - px(2.5), center.y);
    shell.window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    shell.window.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    Ok((shell, to))
}

/// Lets the button go at `position`.
fn release(shell: &mut SurfaceShell, position: Point<Pixels>) {
    shell.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    shell.draw();
}

/// Returns every setting of the page Text Editor > General as agents read it.
fn settings_of_the_page(fixture: &EditorFixture) -> Vec<Value> {
    let listed = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let all = listed.as_array().cloned().unwrap_or_default();
    all.into_iter().filter(|setting| setting["page"] == json!("text-editor.general")).collect()
}

/// Covers TEXTDRAG-001, TEXTDRAG-010 and TEXTDRAG-014: a drag takes along the text that was selected at the press. When something else is selected before the
/// release, by a key or by an agent, that text must not be moved in its place.
#[test]
fn drag_when_something_else_is_selected_meanwhile_should_not_move_that() {
    let cases: [SelectingElse; 4] = [
        ("an agent selects a word", |shell| shell.run("editor.set-selection", &[("anchor", "0"), ("head", "3")])),
        ("an agent adds a selection", |shell| shell.run("edit.insert-caret", &[("anchor", "8"), ("head", "13")])),
        ("a key extends the selection", |shell| shell.window.simulate_keystrokes("shift-right")),
        ("a key selects back to the beginning", |shell| shell.window.simulate_keystrokes("shift-home")),
    ];
    let mut damaged = Vec::new();
    for (case, select_else) in cases {
        // Arrange
        let (mut shell, to) = shell_with_drag(19).expect("the window can be set up");
        select_else(&mut shell);

        // Act
        release(&mut shell, to);

        let text = shell.fixture.text();
        if ![TEXT, MOVED].contains(&text.as_str()) {
            damaged.push((case, text));
        }
    }

    // Assert
    assert!(damaged.is_empty(), "the drag was neither given up nor did it move its own text: {damaged:#?}");
}

/// Covers TEXTDRAG-012 with LINESPACE-005: when the rows get higher during a drag, the text goes to the row that is under the pointer then.
#[test]
fn drag_when_the_line_spacing_changes_meanwhile_should_drop_into_the_row_under_the_pointer() {
    // Arrange
    let (mut shell, to) = shell_with_drag(16).expect("the window can be set up");

    // Act
    shell.fixture.choose_setting("editor.line-spacing", json!("3.0"));
    shell.draw();
    release(&mut shell, to);

    // Assert: the first row reaches down to the pointer now.
    assert_eq!(shell.fixture.text(), "ontwo e three\nfour five\n");
}

/// Covers TEXTDRAG-041: a CRLF line break is one character, which the caret passes in one step (OVERWRITE-010), so a place inside it is the one before it.
#[test]
fn move_selection_when_the_offset_is_inside_a_line_break_should_drop_before_the_line_break() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Text.txt", "one two\r\nthree\r\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "4")]);

    // Act
    let outcome = fixture.run("editor.move-selection", &[("offset", "8")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.text(), "twoone \r\nthree\r\n");
}

/// Covers EDITOR-116 and OVERWRITE-010: the caret never stands past the end of its line, and a CRLF line break is one character, so an offset inside it is the
/// place before it, for the caret and for both ends of a selection.
#[test]
fn set_selection_when_an_offset_is_inside_a_line_break_should_stand_before_the_line_break() {
    let cases = [
        ("editor.set-selection", "8", "8", vec![(7, 7)]),
        ("editor.set-selection", "8", "12", vec![(7, 12)]),
        ("editor.set-selection", "2", "8", vec![(2, 7)]),
        ("editor.set-selection", "7", "9", vec![(7, 9)]),
        ("editor.set-primary-selection", "8", "8", vec![(7, 7)]),
        ("edit.insert-caret", "8", "8", vec![(0, 0), (7, 7)]),
    ];
    for (command, anchor, head, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Text.txt", "one two\r\nthree\r\n").expect("the file opens");

        // Act
        let outcome = fixture.run(command, &[("anchor", anchor), ("head", head)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command} from {anchor} to {head}");
        assert_eq!(selections(&fixture), expected, "{command} from {anchor} to {head}");
    }
}

/// Covers TEXTDRAG-023: of several selections, a move takes out those with text, puts them down as one, and one step of undo brings all back.
#[test]
fn move_selection_when_a_rectangle_reaches_past_short_lines_should_take_only_its_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = "abcd\ne\nfghi\nend";
    fixture.open("Text.txt", text).expect("the file opens");
    let rectangle = [("anchorLine", "1"), ("anchorColumn", "3"), ("headLine", "3"), ("headColumn", "5")];
    let selected = fixture.run("editor.select-column-rectangle", &rectangle);

    // Act
    let outcome = fixture.run("editor.move-selection", &[("offset", "15")]);

    // Assert
    assert_eq!((selected, outcome), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(fixture.text(), "ab\ne\nfg\nendcd\nhi");
    fixture.run("edit.undo", &[]);
    assert_eq!(fixture.text(), text);
}

/// Covers OVERWRITE-012: an item of the completion list takes the place of the word that is being completed and of nothing behind it, and the typed character
/// that chose it then overwrites.
#[test]
fn insert_text_when_a_character_chooses_an_item_while_overwriting_should_overwrite_with_that_character_only() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut items = CompletionItemFixture::default();
    let item = items.create_with(CompletionItemOverrides { display_text: Override::Fixed("Plane".to_owned()), ..CompletionItemOverrides::default() });
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(vec![item]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Garden.cs", "class Garden { }\n-+*/\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "17"), ("head", "17")]);
    fixture.run("edit.toggle-overwrite-mode", &[]);

    // Act
    fixture.type_text("P");
    let list = fixture.completion_list();
    fixture.type_text(";");

    // Assert
    assert_ne!(list, Value::Null, "the list is open");
    assert_eq!(fixture.text(), "class Garden { }\nPlane;*/\n");
}

/// Covers OPTEDITOR-001, LINESPACE-001 and STICKY-031: a value in the settings file that a setting cannot have counts as the default of that setting, for the
/// editor and in what the options say.
#[test]
fn settings_when_their_values_make_no_sense_should_count_as_the_defaults() {
    // Arrange
    let mut shell = shell_with_code(false).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    put_caret_on(&shell.fixture, 75);
    shell.draw();
    let defaults = settings_of_the_page(&shell.fixture);
    let before = shell.fixture.state();
    let mut names = shell.fixture.setting_names();
    names.retain(|name| defaults.iter().any(|setting| setting["name"] == json!(name)));
    assert_eq!(names.len(), defaults.len(), "every setting of the page is tried: {names:?}");
    assert!(names.contains(&"editor.line-spacing"), "{names:?}");
    let nonsense = [json!("nonsense"), json!(-1), json!(1e300), json!(u64::MAX), json!(0), json!(""), json!([true]), json!({ "a": 1 })];
    for value in nonsense {
        for name in names.iter().copied() {
            // Act
            shell.fixture.choose_setting(name, value.clone());
            shell.draw();

            // Assert
            let told = settings_of_the_page(&shell.fixture).into_iter().find(|setting| setting["name"] == json!(name)).unwrap_or_default();
            let default = defaults.iter().find(|setting| setting["name"] == json!(name)).map_or_default(|setting| setting["default"].clone());
            assert_eq!(told["value"], default, "{name} is {value}: what the options say");
            assert_eq!(shell.fixture.state(), before, "{name} is {value}: what the editor does");
        }
    }
}

/// Covers STICKY-020, STICKY-021 and LINESPACE-005 in a split editor: when the rows get higher, each pane keeps its own sticky lines right, and a pane that
/// gets the focus afterwards shows its caret below them.
#[test]
fn split_editor_when_rows_are_spaced_and_lines_are_sticky_should_keep_the_caret_of_each_pane_below_them() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    shell.run("window.split-editor", &[]);
    for line in [75, 175] {
        put_caret_on(&shell.fixture, line);
        shell.run("window.next-split-pane", &[]);
    }

    // Act
    shell.fixture.choose_setting("editor.line-spacing", json!("3.0"));
    shell.draw();

    // Assert
    for _ in 0..2 {
        shell.run("window.next-split-pane", &[]);
        shell.run("editor.caret-up", &[]);
        let state = shell.fixture.state();
        let (caret, first) = (state["caret"]["line"].as_u64().unwrap_or_default(), state["firstVisibleLine"].as_u64().unwrap_or_default());
        assert!(sticky_numbers(&state).is_some_and(|lines| !lines.is_empty()), "lines are sticky: {}", state["stickyLines"]);
        assert!(caret >= first, "the caret is on line {caret}, and the first line that is not covered is {first}");
    }
}

/// Covers INVISCHAR-040 and EDITOR-103: switching placeholders on while a rectangle is selected leaves the selection where it is in the text, and extending the
/// rectangle goes on from the same character.
#[test]
fn column_selection_when_placeholders_are_switched_on_meanwhile_should_go_on_from_the_same_character() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Text.txt", "a\u{200b}bcdefghijkl\nabcdefghijklmnopqrstuvw\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "5"), ("head", "5")]);
    fixture.run("editor.column-extend-right", &[]);
    let before = fixture.state()["selections"].clone();

    // Act
    fixture.choose_setting("editor.view-zero-width-characters", json!(true));
    let switched = fixture.state()["selections"].clone();
    let extended = fixture.run("editor.column-extend-right", &[]);

    // Assert
    assert_eq!((extended, &switched), (CommandOutcome::Completed, &before));
    let first = fixture.state()["selections"][0].clone();
    assert_eq!((first["anchor"].as_u64(), first["head"].as_u64()), (Some(5), Some(7)), "{first}");
}

/// Covers STICKY-010 and LINESPACE-003 with the zoom (EDITOR-043): sticky lines are as high as the rows below them, whatever is chosen in which order.
#[test]
fn sticky_lines_when_spacing_and_zoom_change_together_should_be_as_high_as_the_rows() {
    for (spacing, zoom) in [("1.15", "150"), ("3.0", "60"), ("2.5", "400")] {
        // Arrange
        let mut shell = shell_with_code(true).expect("the window can be set up");
        scroll_down(&shell.fixture, 60);

        // Act
        shell.run("editor.set-zoom", &[("percent", zoom)]);
        shell.fixture.choose_setting("editor.line-spacing", json!(spacing));
        put_caret_on(&shell.fixture, 75);
        shell.draw();

        // Assert
        let count = sticky_numbers(&shell.fixture.state()).map_or(0, |lines| lines.len());
        let lines = shell.window.debug_bounds("editor-sticky-lines").expect("lines stay at the top");
        let text = code();
        let row = f32::from(place_of(&mut shell, line_range(&text, 76)).y - place_of(&mut shell, line_range(&text, 75)).y);
        let sticky_row = f32::from(lines.size.height) / f32::from(u8::try_from(count).unwrap_or(u8::MAX));
        assert!((sticky_row - row).abs() <= 1.0, "{spacing} at {zoom}%: a sticky line is {sticky_row} high, and a row {row}");
    }
}
