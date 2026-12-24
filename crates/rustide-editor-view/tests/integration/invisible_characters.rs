//! Integration tests for showing characters that cannot be seen (specs/editor/invisible-characters.md): the settings, the command and the state.

use std::{ops::Range, slice};

use gpui::{Modifiers, Pixels, Point, point, px};
use rustide_commands::{CommandAvailability, CommandId, CommandOutcome};
use rustide_theme::{Theme, ThemeColors};
use rustide_user_interface::{CommandDispatcher, StateRegistry, to_color};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{click, peek, peeking_fixture_on, run_peek},
    sticky_scroll::{STICKY_SCROLL, shell_with_placeholders, sticky_numbers},
    text_surface_shell::{LOWER, SurfaceShell, lower_fill, place_of},
};

/// Edit > Advanced > View White Space.
const VIEW_WHITE_SPACE: &str = "edit.view-white-space";

/// The setting `View bidirectional text control characters`.
const VIEW_BIDIRECTIONAL_CONTROLS: &str = "editor.view-bidirectional-control-characters";

/// The setting `View zero-width characters`.
const VIEW_ZERO_WIDTH: &str = "editor.view-zero-width-characters";

/// Returns what the state of the active document of `fixture` says at `name` about the characters that cannot be seen, or `null`.
fn shown(fixture: &EditorFixture, name: &str) -> Value {
    fixture.state().get("invisibleCharacters").and_then(|fields| fields.get(name)).cloned().unwrap_or(Value::Null)
}

/// Returns what the state of the editor inside the peek view of the active document says at `name` about the characters that cannot be seen, or `null`.
fn shown_inside(fixture: &EditorFixture, name: &str) -> Value {
    peek(fixture).pointer(&format!("/editor/invisibleCharacters/{name}")).cloned().unwrap_or(Value::Null)
}

/// Covers INVISCHAR-004: the command has its name and its keys, and can be used only while a document is there.
#[test]
fn view_white_space_when_registered_should_have_its_keys_and_need_a_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let is_enabled = || fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(VIEW_WHITE_SPACE)));

    // Act
    let command = fixture.command(VIEW_WHITE_SPACE).expect("the command is registered");
    let without_document = is_enabled();
    fixture.open("Plain.txt", "a b").expect("the file opens");
    let with_document = is_enabled();

    // Assert
    assert_eq!((command.label, command.shortcut, command.availability), ("View White Space", Some("Ctrl+E, S"), CommandAvailability::Available));
    assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(VIEW_WHITE_SPACE))), "AGENTS.md rule 30");
    assert_eq!((without_document, with_document), (false, true));
}

/// Covers INVISCHAR-002, INVISCHAR-004, INVISCHAR-040 and INVISCHAR-041: the command turns white space on and off in every open editor and in the peek view,
/// and neither the text nor the caret changes.
#[test]
fn view_white_space_when_run_should_show_and_hide_white_space_in_every_open_editor() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    run_peek(&fixture);
    let use_path = fixture.active_path().expect("a document is open");
    let before = (fixture.text(), fixture.selection(), fixture.version());
    let mut seen = vec![(shown(&fixture, "viewsWhiteSpace"), shown_inside(&fixture, "viewsWhiteSpace"))];

    // Act
    let outcomes = [(); 2].map(|()| {
        let outcome = fixture.run(VIEW_WHITE_SPACE, &[]);
        seen.push((shown(&fixture, "viewsWhiteSpace"), shown_inside(&fixture, "viewsWhiteSpace")));
        outcome
    });
    let after = (fixture.text(), fixture.selection(), fixture.version());
    fixture.open("Other.txt", "\tx").expect("the file opens");
    fixture.run(VIEW_WHITE_SPACE, &[]);
    let in_other = shown(&fixture, "viewsWhiteSpace");
    fixture.run("file.open-file", &[("path", &use_path)]);
    let in_first = shown(&fixture, "viewsWhiteSpace");

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(seen, [false, true, false].map(|is_on| (json!(is_on), json!(is_on))), "the document and the peek view");
    assert_eq!(after, before);
    assert_eq!((in_other, in_first), (json!(true), json!(true)), "a document that is not in front follows as well");
}

/// Covers INVISCHAR-004 and INVISCHAR-040: what the command chose is kept, and a document opened after the next start shows it.
#[test]
fn view_white_space_when_rustide_starts_again_should_be_as_it_was_left() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = || EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");
    let fixture = start();
    fixture.open("Plain.txt", "a b").expect("the file opens");

    // Act
    fixture.run(VIEW_WHITE_SPACE, &[]);
    fixture.quit();
    let again = start();
    again.open("Plain.txt", "a b").expect("the file opens");

    // Assert
    assert_eq!(shown(&again, "viewsWhiteSpace"), json!(true));
}

/// Covers INVISCHAR-004: each setting has its default and its place on the page Text Editor > General, and agents may change it.
#[test]
fn options_settings_when_read_should_list_the_settings_of_invisible_characters_on_their_page() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let expected = [
        ("editor.view-white-space", "View whitespace", false),
        ("editor.view-bidirectional-control-characters", "View bidirectional text control characters", true),
        ("editor.view-zero-width-characters", "View zero-width characters", false),
    ];

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);

    // Assert
    let all = settings.as_array().cloned().unwrap_or_default();
    for (name, label, default) in expected {
        let setting = all.iter().find(|each| each.get("name") == Some(&json!(name))).cloned().unwrap_or_default();
        let fields = ["label", "page", "default", "value", "isForUserOnly"].map(|field| setting.get(field).cloned().unwrap_or(Value::Null));
        assert_eq!(fields, [json!(label), json!("text-editor.general"), json!(default), json!(default), json!(false)], "{name}");
    }
}

/// Returns how wide the text in `range`, counted in bytes, is drawn in `shell`.
fn width_of(shell: &mut SurfaceShell, range: Range<usize>) -> f32 {
    shell.mark(&LOWER, slice::from_ref(&range));
    shell.painted(lower_fill).first().map_or(0.0, |quad| quad.bounds.size.width.as_f32())
}

/// Returns how many sides of the boxes of placeholders are painted in `shell`.
fn box_sides(shell: &mut SurfaceShell) -> usize {
    let colors: ThemeColors = Theme::dark().colors;
    let wanted = to_color(colors.character_placeholder);
    shell.window.update(|drawn, _| drawn.painted_quads()).iter().filter(|quad| quad.border_color == wanted).count()
}

/// Covers INVISCHAR-010, INVISCHAR-011, INVISCHAR-013, INVISCHAR-031 and INVISCHAR-040: without anyone choosing it, a character that turns the direction of
/// text is drawn as wide as the letters of its code, with a box, and with the setting off as one character without a box, at once.
#[test]
fn bidirectional_control_characters_when_drawn_should_have_a_box_while_the_setting_is_on() {
    // Arrange: the control character is the three bytes from 2 to 5.
    let mut shell = SurfaceShell::new("Plain.txt", "ab\u{202e}cd\n").expect("the editor opens");
    let letter = width_of(&mut shell, 0..1);

    // Act
    let shown = (width_of(&mut shell, 2..5), box_sides(&mut shell));
    shell.fixture.choose_setting(VIEW_BIDIRECTIONAL_CONTROLS, json!(false));
    shell.draw();
    let hidden = (width_of(&mut shell, 2..5), box_sides(&mut shell));

    // Assert
    // What is painted begins and ends at whole pixels.
    assert!((shown.0 / letter - 6.0).abs() < 0.5, "{shown:?}, a letter is {letter} wide");
    assert!((hidden.0 / letter - 1.0).abs() < 0.5, "{hidden:?}, a letter is {letter} wide");
    assert_eq!((shown.1, hidden.1), (4, 0));
}

/// Covers INVISCHAR-030 and INVISCHAR-031: a click on a placeholder puts the caret at its nearer side, and one behind it goes to the letter that is drawn
/// there.
#[test]
fn placeholder_when_clicked_should_put_the_caret_at_its_nearer_side() {
    // Arrange
    let mut shell = SurfaceShell::new("Plain.txt", "ab\u{202e}cd\n").expect("the editor opens");
    let letter = width_of(&mut shell, 0..1) / shell.window.update(|window, _| window.scale_factor());
    let middle = place_of(&mut shell, 2..5);
    let behind = place_of(&mut shell, 5..6);
    let beside = |place: Point<Pixels>, letters: f32| point(place.x + px(letters * letter), place.y);

    // Act
    let carets = [beside(middle, -2.0), beside(middle, 2.0), beside(behind, 0.4)].map(|position| {
        click(&mut shell, position, Modifiers::default());
        shell.fixture.selection()
    });

    // Assert
    assert_eq!(carets, [(2, 2), (5, 5), (6, 6)]);
}

/// Covers INVISCHAR-032, INVISCHAR-040 and INVISCHAR-041: the state of every editor and of the peek view says whether these characters are shown and lists
/// their placeholders, and the text stays as it is.
#[test]
fn bidirectional_control_characters_when_in_view_should_be_listed_with_their_places() {
    // Arrange: the state is what an agent reads.
    let text = "class Use { Target target; }\n// a\u{202e}b\u{2066}\n";
    let (fixture, _service, _target) = peeking_fixture_on(text).expect("the fixture can be set up");
    run_peek(&fixture);

    // Act
    let shown_at_first = ["viewsBidirectionalControlCharacters", "placeholders"].map(|name| shown(&fixture, name));
    let inside_at_first = shown_inside(&fixture, "viewsBidirectionalControlCharacters");
    fixture.choose_setting(VIEW_BIDIRECTIONAL_CONTROLS, json!(false));
    let shown_later = ["viewsBidirectionalControlCharacters", "placeholders"].map(|name| shown(&fixture, name));
    let inside_later = shown_inside(&fixture, "viewsBidirectionalControlCharacters");

    // Assert: the second line begins at byte 29.
    let expected = json!([{ "offset": 33, "line": 2, "code": "U+202E" }, { "offset": 37, "line": 2, "code": "U+2066" }]);
    assert_eq!(shown_at_first, [json!(true), expected]);
    assert_eq!(shown_later, [json!(false), json!([])]);
    assert_eq!((inside_at_first, inside_later), (json!(true), json!(false)));
    assert_eq!(fixture.text(), text);
}

/// Covers INVISCHAR-020, INVISCHAR-021, INVISCHAR-032, INVISCHAR-040 and INVISCHAR-041: characters without a width have placeholders once the setting is on, in
/// the document and in the peek view, and a byte order mark at the start of the file has none.
#[test]
fn zero_width_characters_when_the_setting_is_turned_on_should_be_listed_with_their_places() {
    // Arrange: the second line begins at byte 29.
    let text = "class Use { Target target; }\nna\u{200b}me\u{feff}\n";
    let (fixture, _service, _target) = peeking_fixture_on(text).expect("the fixture can be set up");
    run_peek(&fixture);

    // Act
    let before = ["viewsZeroWidthCharacters", "placeholders"].map(|name| shown(&fixture, name));
    let inside_before = shown_inside(&fixture, "viewsZeroWidthCharacters");
    fixture.choose_setting(VIEW_ZERO_WIDTH, json!(true));
    let after = ["viewsZeroWidthCharacters", "placeholders"].map(|name| shown(&fixture, name));
    let inside_after = shown_inside(&fixture, "viewsZeroWidthCharacters");
    let kept = fixture.text();
    fixture.open("Marked.txt", "\u{feff}name").expect("the file opens");
    let in_marked = shown(&fixture, "placeholders");

    // Assert
    let expected = json!([{ "offset": 31, "line": 2, "code": "U+200B" }, { "offset": 36, "line": 2, "code": "U+FEFF" }]);
    assert_eq!(before, [json!(false), json!([])]);
    assert_eq!(after, [json!(true), expected]);
    assert_eq!((inside_before, inside_after), (json!(false), json!(true)));
    assert_eq!(kept, text);
    assert_eq!(in_marked, json!([]), "the mark is not part of the text");
}

/// Covers INVISCHAR-020: a character without a width is drawn as wide as the letters of its code, with a box, while the setting is on.
#[test]
fn zero_width_characters_when_drawn_should_have_a_box_while_the_setting_is_on() {
    // Arrange: the character is the three bytes from 2 to 5.
    let mut shell = SurfaceShell::new("Plain.txt", "ab\u{200b}cd\n").expect("the editor opens");
    let letter = width_of(&mut shell, 0..1);

    // Act
    let hidden = box_sides(&mut shell);
    shell.fixture.choose_setting(VIEW_ZERO_WIDTH, json!(true));
    shell.draw();
    let shown = (width_of(&mut shell, 2..5), box_sides(&mut shell));

    // Assert
    assert!((shown.0 / letter - 6.0).abs() < 0.5, "{shown:?}, a letter is {letter} wide");
    assert_eq!((hidden, shown.1), (0, 4));
}

/// Returns how many dots of spaces are painted in `shell`.
fn dots(shell: &mut SurfaceShell) -> usize {
    shell.painted(|colors| colors.white_space_mark).len()
}

/// Covers INVISCHAR-034: a sticky line has the box of its placeholder and the marks of its white space, although its own row is out of view.
#[test]
fn sticky_lines_when_they_have_characters_that_cannot_be_seen_should_show_them() {
    // Arrange: the sticky lines `namespace Shop`, `    class Basket` and `        void Fill()` have 15 spaces.
    let mut shell = shell_with_placeholders(&[3]).expect("the window can be set up");
    shell.run(VIEW_WHITE_SPACE, &[]);
    shell.draw();
    let numbers = sticky_numbers(&shell.fixture.state());

    // Act
    let with_sticky_lines = (box_sides(&mut shell), dots(&mut shell));
    shell.fixture.choose_setting(STICKY_SCROLL, json!(false));
    shell.draw();
    let without = (box_sides(&mut shell), dots(&mut shell));

    // Assert
    assert_eq!(numbers, Some(vec![1, 3, 5]));
    assert_eq!((with_sticky_lines.0, without.0), (4, 0));
    assert_eq!(with_sticky_lines.1, without.1 + 15);
}

/// Covers INVISCHAR-042: the placeholders of sticky lines are listed, those of the lines behind them are not.
#[test]
fn placeholders_when_lines_are_sticky_should_be_listed_for_the_lines_that_can_be_seen() {
    // Arrange: line 61 is at the top of the view, so the three sticky lines cover it and the two below it.
    let shell = shell_with_placeholders(&[3, 62, 70]).expect("the window can be set up");

    // Act
    let placeholders = shown(&shell.fixture, "placeholders");

    // Assert
    let lines: Vec<Value> = placeholders.as_array().into_iter().flatten().filter_map(|each| each.get("line").cloned()).collect();
    assert_eq!(lines, [json!(3), json!(70)]);
}
