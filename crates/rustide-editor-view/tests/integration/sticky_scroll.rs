//! Integration tests for sticky scroll (specs/editor/sticky-scroll.md): which lines stay, the caret beside them, the settings, the command and the state.
//! What is drawn and what the pointer does is in `sticky_scroll_drawing`.

use std::{path::Path, sync::Arc};

use rustide_commands::{CommandAvailability, CommandId, CommandOutcome};
use rustide_editor::BraceStructureProvider;
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, line_range, surface_of},
};

/// The setting that turns sticky lines on.
pub(crate) const STICKY_SCROLL: &str = "editor.sticky-scroll";

/// The setting for how many there are at most.
pub(crate) const MAXIMUM: &str = "editor.maximum-sticky-lines";

/// The setting for which of too many stay.
pub(crate) const PREFERRED: &str = "editor.sticky-lines-to-prefer";

/// The command that turns them on or off.
pub(crate) const TOGGLE: &str = "editor.toggle-sticky-scroll";

/// The line, counted from 1, that closes the first method of [`code`].
const FIRST_METHOD_END: usize = 107;

/// Returns C# code of 292 lines: a namespace on line 1, a class on line 3, a method on lines 5 to 107 and one on lines 108 to 210, each brace in a line of
/// its own, and 80 lines of comments after the last brace.
pub(crate) fn code() -> String {
    let steps = "            Step();\n".repeat(100);
    let after = "// after\n".repeat(80);
    format!(
        "namespace Shop\n{{\n    class Basket\n    {{\n        void Fill()\n        {{\n{steps}        }}\n        void Empty()\n        {{\n{steps}        }}\n    }}\n}}\n{after}"
    )
}

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns a fixture with [`code`] open and nothing drawn, whose view has sticky lines when `is_on`.
///
/// # Errors
///
/// Returns why the fixture could not be set up.
fn fixture_with_code(is_on: bool) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    fixture.register_structure_provider(is_csharp, Arc::new(BraceStructureProvider));
    fixture.choose_setting(STICKY_SCROLL, json!(is_on));
    fixture.open("Basket.cs", &code())?;
    Ok(fixture)
}

/// Returns a window with [`code`] open, whose editor has sticky lines when `is_on`.
///
/// # Errors
///
/// Returns why the window could not be set up.
pub(crate) fn shell_with_code(is_on: bool) -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Other.txt", "x")?;
    shell.fixture.register_structure_provider(is_csharp, Arc::new(BraceStructureProvider));
    shell.fixture.choose_setting(STICKY_SCROLL, json!(is_on));
    shell.fixture.open("Basket.cs", &code())?;
    shell.draw();
    shell.surface = surface_of(&shell.fixture)?;
    Ok(shell)
}

/// Returns a window with [`code`] that has U+202E before the first letter of each of `lines`, counted from 1 and in ascending order, scrolled by 60 rows, with
/// the caret on line 80 and three sticky lines: 1, 3 and 5.
///
/// # Errors
///
/// Returns why the window could not be set up.
pub(crate) fn shell_with_placeholders(lines: &[usize]) -> Result<SurfaceShell, String> {
    let mut shell = shell_with_code(true)?;
    // From the last on, so that the places of the others stay.
    for line in lines.iter().rev() {
        let text = code();
        let range = line_range(&text, *line);
        let indentation = text.get(range.clone()).map_or(0, |found| found.len() - found.trim_start().len());
        let place = (range.start + indentation).to_string();
        shell.run("editor.set-selection", &[("anchor", &place), ("head", &place)]);
        shell.run("editor.insert-text", &[("text", "\u{202e}")]);
    }
    let caret = line_range(&shell.fixture.text(), 80).start.to_string();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    scroll_down(&shell.fixture, 60);
    shell.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
    shell.draw();
    Ok(shell)
}

/// Scrolls the text of `fixture` by `rows` rows down.
pub(crate) fn scroll_down(fixture: &EditorFixture, rows: usize) {
    for _ in 0..rows {
        fixture.run("editor.scroll-line-down", &[]);
    }
}

/// Puts the caret at the start of the line `line` of [`code`], counted from 1.
pub(crate) fn put_caret_on(fixture: &EditorFixture, line: usize) {
    let start = line_range(&code(), line).start.to_string();
    fixture.run("editor.set-selection", &[("anchor", &start), ("head", &start)]);
}

/// Returns the numbers of the sticky lines in `state`, from top to bottom, or `None` when it says nothing of them.
pub(crate) fn sticky_numbers(state: &Value) -> Option<Vec<u64>> {
    let lines = state.get("stickyLines")?.as_array()?;
    Some(lines.iter().filter_map(|line| line.get("line")?.as_u64()).collect())
}

/// Returns the number that `pointer` leads to in the state of the active document.
pub(crate) fn number_at(fixture: &EditorFixture, pointer: &str) -> u64 {
    fixture.state().pointer(pointer).and_then(Value::as_u64).unwrap_or_default()
}

/// Returns the line of the caret, the first line that is not covered, and the last one in view, all counted from 1.
fn caret_and_view(fixture: &EditorFixture) -> (u64, u64, u64) {
    let first = number_at(fixture, "/firstVisibleLine");
    (number_at(fixture, "/caret/line"), first, first + number_at(fixture, "/visibleRowCount").saturating_sub(1))
}

/// Covers STICKY-001, STICKY-030 and STICKY-040: the first lines of the blocks around the text in view are the sticky lines, outermost first, and what is in
/// view begins below them.
#[test]
fn document_state_when_the_text_is_scrolled_should_list_the_first_lines_of_the_blocks_around_it() {
    // Arrange
    let fixture = fixture_with_code(true).expect("the fixture can be set up");
    let at_the_top = fixture.state();

    // Act
    scroll_down(&fixture, 20);

    // Assert
    let state = fixture.state();
    assert_eq!(sticky_numbers(&at_the_top), Some(Vec::new()), "STICKY-001: none at the very top");
    let expected = json!([
        { "line": 1, "text": "namespace Shop" },
        { "line": 3, "text": "    class Basket" },
        { "line": 5, "text": "        void Fill()" },
    ]);
    assert_eq!(state.get("stickyLines"), Some(&expected));
    assert_eq!(state.get("firstVisibleLine"), Some(&json!(24)), "20 lines are scrolled out and three are covered");
    let rows = |document: &Value| document.get("visibleRowCount").and_then(Value::as_u64);
    assert_eq!(rows(&state).map(|count| count + 3), rows(&at_the_top), "STICKY-040: the covered rows do not count");
}

/// Covers STICKY-030: nothing stays by default.
#[test]
fn document_state_when_the_setting_was_not_changed_should_have_no_sticky_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_structure_provider(is_csharp, Arc::new(BraceStructureProvider));
    fixture.open("Basket.cs", &code()).expect("the file opens");

    // Act
    scroll_down(&fixture, 20);

    // Assert
    assert_eq!(sticky_numbers(&fixture.state()), Some(Vec::new()));
    assert_eq!(number_at(&fixture, "/firstVisibleLine"), 21);
}

/// Covers STICKY-003 and STICKY-001: a line goes when its block ends, and the block that follows takes its place.
#[test]
fn document_state_when_a_block_ends_should_give_its_place_to_the_next_one() {
    // Arrange
    let fixture = fixture_with_code(true).expect("the fixture can be set up");

    // Act
    scroll_down(&fixture, FIRST_METHOD_END - 2);
    let at_the_end = fixture.state();
    scroll_down(&fixture, 1);
    let in_the_next = fixture.state();
    scroll_down(&fixture, 120);
    let after_all = fixture.state();

    // Assert
    assert_eq!(sticky_numbers(&at_the_end), Some(vec![1, 3]), "the end of the method is up at its place");
    assert_eq!(sticky_numbers(&in_the_next), Some(vec![1, 3, 108]));
    assert_eq!(sticky_numbers(&after_all), Some(Vec::new()), "no block is around the last lines");
}

/// Covers STICKY-004, STICKY-005, STICKY-031, STICKY-032 and STICKY-033: each setting is followed at once, and each value of the one for too many lines.
#[test]
fn settings_when_changed_should_decide_at_once_how_many_lines_stay_and_which() {
    // Arrange
    let fixture = fixture_with_code(true).expect("the fixture can be set up");
    scroll_down(&fixture, 20);
    let now = |name: &'static str, value: Value| {
        fixture.choose_setting(name, value);
        sticky_numbers(&fixture.state())
    };

    // Act
    let inner_two = now(MAXIMUM, json!(2));
    let outer_two = now(PREFERRED, json!("outer"));
    let outer_one = now(MAXIMUM, json!(1));
    let inner_one = now(PREFERRED, json!("inner"));
    let many = now(MAXIMUM, json!(100));
    let off = now(STICKY_SCROLL, json!(false));

    // Assert
    assert_eq!(inner_two, Some(vec![3, 5]), "STICKY-032: the inner ones are preferred by default");
    assert_eq!(outer_two, Some(vec![1, 3]));
    assert_eq!(outer_one, Some(vec![1]));
    assert_eq!(inner_one, Some(vec![5]));
    assert_eq!(many, Some(vec![1, 3, 5]));
    assert_eq!(off, Some(Vec::new()));
}

/// Covers STICKY-031: a number that cannot be is not taken.
#[test]
fn maximum_when_it_is_out_of_range_should_be_the_default() {
    // Arrange
    let fixture = fixture_with_code(true).expect("the fixture can be set up");
    scroll_down(&fixture, 20);

    for wrong in [json!(0), json!(101), json!(-1), json!("two"), json!(2.5)] {
        // Act
        fixture.choose_setting(MAXIMUM, wrong.clone());

        // Assert
        assert_eq!(sticky_numbers(&fixture.state()), Some(vec![1, 3, 5]), "{wrong}");
    }
}

/// Covers STICKY-030 to STICKY-033: the settings are on their page with their labels, defaults and values, and agents may change them.
#[test]
fn options_settings_when_read_should_list_the_three_settings_on_their_page() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);

    // Assert
    let all = settings.as_array().cloned().unwrap_or_default();
    let cases = [
        (STICKY_SCROLL, "Group the current scopes within a scrollable region of the editor window", json!(false), json!("boolean")),
        (MAXIMUM, "Maximum sticky lines:", json!(5), json!("number")),
        (PREFERRED, "When number of scopes exceeds the maximum:", json!("inner"), json!("choice")),
    ];
    for (name, label, default, kind) in cases {
        let setting = all.iter().find(|each| each.get("name") == Some(&json!(name))).unwrap_or(&Value::Null);
        assert_eq!((setting.get("value"), setting.get("default")), (Some(&default), Some(&default)), "{name}");
        assert_eq!(setting.get("label"), Some(&json!(label)), "{name}");
        assert_eq!(setting.get("page"), Some(&json!("text-editor.general")), "{name}");
        assert_eq!(setting.pointer("/allowed/kind"), Some(&kind), "{name}: {setting}");
        assert_eq!(setting.get("isForUserOnly"), Some(&json!(false)), "{name}");
    }
    let choices = all.iter().find(|each| each.get("name") == Some(&json!(PREFERRED))).and_then(|setting| setting.pointer("/allowed/values")).cloned();
    assert_eq!(choices, Some(json!(["outer", "inner"])));
}

/// Covers STICKY-016: the command turns the setting on and off.
#[test]
fn toggle_command_when_run_should_turn_the_setting_on_and_off() {
    // Arrange
    let fixture = fixture_with_code(false).expect("the fixture can be set up");
    scroll_down(&fixture, 20);

    // Act
    let first = fixture.run(TOGGLE, &[]);
    let on = sticky_numbers(&fixture.state());
    let second = fixture.run(TOGGLE, &[]);
    let off = sticky_numbers(&fixture.state());

    // Assert
    assert_eq!([first, second], [const { CommandOutcome::Completed }; 2]);
    assert_eq!((on, off), (Some(vec![1, 3, 5]), Some(Vec::new())));
    let command = fixture.command(TOGGLE).expect("the command is registered");
    assert_eq!((command.label, command.availability), ("Sticky Scroll", CommandAvailability::Available));
    assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(TOGGLE))));
}

/// Covers STICKY-020: a caret that goes behind the sticky lines is shown right below them, one that is in view moves nothing.
#[test]
fn set_selection_when_the_line_is_covered_should_scroll_until_it_is_below_the_sticky_lines() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();
    let before = number_at(&shell.fixture, "/firstVisibleLine");

    // Act
    put_caret_on(&shell.fixture, 70);
    let in_view = caret_and_view(&shell.fixture);
    put_caret_on(&shell.fixture, 62);
    let covered = caret_and_view(&shell.fixture);
    shell.fixture.run("editor.caret-up", &[]);
    let above = caret_and_view(&shell.fixture);

    // Assert
    assert_eq!(before, 64, "lines 61 to 63 are covered");
    assert_eq!((in_view.0, in_view.1), (70, before), "nothing scrolls");
    assert_eq!((covered.0, covered.1), (62, 62), "it scrolls by as little as shows the line");
    assert_eq!((above.0, above.1), (61, 61));
}

/// Covers STICKY-020: going up into the first line of a block shows that line itself, below the lines of the blocks around it.
#[test]
fn set_selection_when_the_line_is_a_sticky_one_should_show_the_line_itself() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();

    // Act
    put_caret_on(&shell.fixture, 5);

    // Assert
    let state = shell.fixture.state();
    assert_eq!((state.pointer("/caret/line"), state.get("firstVisibleLine")), (Some(&json!(5)), Some(&json!(5))));
    assert_eq!(sticky_numbers(&state), Some(vec![1, 3]));
}

/// Covers STICKY-020: Go To Line, which puts a line out of view in the middle, does so for a covered one.
#[test]
fn go_to_line_when_the_line_is_covered_should_bring_it_out() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();

    // Act
    shell.run("edit.go-to-line", &[("line", "62")]);

    // Assert
    let (caret, first, last) = caret_and_view(&shell.fixture);
    assert_eq!(caret, 62);
    assert!(first <= caret && caret <= last, "the line is in view: {first} to {last}");
}

/// Covers STICKY-022: no row is passed that was not in view, down and up, and the caret is in view.
#[test]
fn page_commands_when_lines_are_covered_should_pass_no_row_that_was_not_in_view() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    put_caret_on(&shell.fixture, 40);
    shell.draw();
    let mut views = vec![caret_and_view(&shell.fixture)];

    // Act
    for command in ["editor.caret-page-down", "editor.caret-page-down", "editor.caret-page-down", "editor.caret-page-up", "editor.caret-page-up"] {
        shell.run(command, &[]);
        views.push(caret_and_view(&shell.fixture));
    }

    // Assert
    for pair in views.windows(2) {
        let [(caret_before, first_before, last_before), (caret, first, last)] = pair else { continue };
        assert!(first <= caret && caret <= last, "the caret is in view: {pair:?}");
        assert!(caret_before.abs_diff(*caret) > 1, "a page is more than a row: {pair:?}");
        assert!(*first <= last_before + 1 && last + 1 >= *first_before, "no row is passed: {pair:?}");
    }
}

/// Covers STICKY-022: the top of the view is the first row that is not covered, and its bottom stays where it is.
#[test]
fn view_top_and_view_bottom_when_lines_are_covered_should_go_to_rows_that_are_in_view() {
    // Arrange
    let mut shell = shell_with_code(false).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();
    shell.run("editor.caret-view-bottom", &[]);
    let bottom_without = number_at(&shell.fixture, "/caret/line");
    shell.fixture.choose_setting(STICKY_SCROLL, json!(true));
    shell.draw();

    // Act
    shell.run("editor.caret-view-top", &[]);
    let (top, first, _) = caret_and_view(&shell.fixture);
    shell.run("editor.caret-view-bottom", &[]);
    let (bottom, first_after, _) = caret_and_view(&shell.fixture);

    // Assert
    assert_eq!((top, first), (64, 64));
    assert_eq!((bottom, first_after), (bottom_without, first), "nothing scrolls");
}

/// Covers STICKY-021: sticky lines that come to lie over the caret's line without anybody scrolling uncover it, those that come by scrolling do not.
#[test]
fn sticky_lines_when_they_come_over_the_caret_should_uncover_it_unless_the_text_was_scrolled() {
    // Arrange
    let mut shell = shell_with_code(false).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    shell.draw();
    put_caret_on(&shell.fixture, 62);
    shell.draw();
    let without = caret_and_view(&shell.fixture);

    // Act
    shell.fixture.choose_setting(STICKY_SCROLL, json!(true));
    shell.draw();
    let switched_on = caret_and_view(&shell.fixture);
    scroll_down(&shell.fixture, 2);
    shell.draw();
    shell.draw();
    let scrolled = caret_and_view(&shell.fixture);

    // Assert
    assert_eq!((without.0, without.1), (62, 61));
    assert_eq!((switched_on.0, switched_on.1), (62, 62));
    assert_eq!((scrolled.0, scrolled.1), (62, 64), "scrolling may leave the caret behind them");
}

/// Covers STICKY-024: the first line of a block that is toggled from inside comes to the top, below the lines of the blocks around it.
#[test]
fn toggle_outlining_when_the_first_line_is_above_the_view_should_bring_it_below_the_sticky_lines() {
    // Arrange
    let mut shell = shell_with_code(true).expect("the window can be set up");
    scroll_down(&shell.fixture, 60);
    put_caret_on(&shell.fixture, 80);
    shell.draw();

    // Act
    shell.run("edit.toggle-outlining-expansion", &[]);

    // Assert
    let state = shell.fixture.state();
    assert_eq!(state.get("firstVisibleLine"), Some(&json!(5)));
    assert_eq!(sticky_numbers(&state), Some(vec![1, 3]), "STICKY-002: the collapsed block is none of them");
}

/// Covers STICKY-040: the colors of the sticky lines come before those of the other lines in view.
#[test]
fn classified_lines_when_lines_are_sticky_should_begin_with_them() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = Arc::new(FakeClassifier::default());
    classifier.classify_word("class", Classification::KEYWORD);
    classifier.classify_word("Step", Classification::METHOD);
    fixture.classify_csharp_with(&classifier);
    fixture.register_structure_provider(is_csharp, Arc::new(BraceStructureProvider));
    fixture.choose_setting(STICKY_SCROLL, json!(true));
    fixture.open("Basket.cs", &code()).expect("the file opens");
    fixture.wait_for_classifications();

    // Act
    scroll_down(&fixture, 20);

    // Assert
    let state = fixture.state();
    let lines: Vec<u64> = state.get("classifiedLines").and_then(Value::as_array).into_iter().flatten().filter_map(|line| line.get("line")?.as_u64()).collect();
    assert_eq!(lines.first(), Some(&3), "{lines:?}");
    assert_eq!(lines.get(1), Some(&24), "the covered lines are not listed: {lines:?}");
}
