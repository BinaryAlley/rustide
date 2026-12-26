//! Integration tests for the summary of a comparison, which shows only what differs (COMPARE-055, COMPARE-056, COMPARE-101).

use gpui::{Entity, Modifiers, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor::DisplayRow;
use rustide_editor_view::ComparisonDocument;
use rustide_text::{ByteOffset, ComparedSide, LineIndex};
use rustide_user_interface::{CommandDispatcher, StateRegistry, TextSurface as _};
use serde_json::Value;

use crate::{
    comparison_document::{compare, keyboard_side, open_main_window, place},
    editor_fixture::EditorFixture,
};

/// Both sides, the left one first.
const SIDES: [ComparedSide; 2] = [ComparedSide::Left, ComparedSide::Right];

/// Returns 40 numbered lines, those with the numbers in `changed` with another text.
fn numbered(changed: &[usize]) -> String {
    let lines: Vec<String> = (1..=40).map(|line| if changed.contains(&line) { format!("changed {line}") } else { format!("line {line}") }).collect();
    lines.join("\n")
}

/// Compares 40 lines with those of which the 11th and the 31st are changed, and shows the summary: 7 folded lines, 3 equal ones, the change, 3 equal ones, 13
/// folded lines, 3 equal ones, the change, 3 equal ones and 6 folded lines.
fn summarize(fixture: &EditorFixture) -> Result<Entity<ComparisonDocument>, String> {
    let (_, comparison) = compare(fixture, &numbered(&[]), &numbered(&[11, 31]))?;
    let outcome = fixture.run("comparison.toggle-summary", &[]);
    if outcome == CommandOutcome::Completed { Ok(comparison) } else { Err(format!("{outcome:?}")) }
}

/// Returns the 1-based numbers of the lines that the rows of both texts show, the left ones first.
fn shown(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> [Vec<usize>; 2] {
    fixture.context.read(|app| {
        SIDES.map(|side| {
            let editor = comparison.read(app).editor(side).read(app);
            let display = editor.model().map(|model| model.outlining().display_map());
            display.map_or_default(|display| (0..display.row_count()).map(|row| display.line_of_row(DisplayRow::new(row)).get() + 1).collect())
        })
    })
}

/// Returns the lines that the summary shows of the texts of [`summarize`] while nothing is opened, with those of `opened` too.
fn summary_with(opened: &[usize]) -> Vec<usize> {
    let mut lines: Vec<usize> = [1].into_iter().chain(8..=15).chain(28..=35).chain(opened.iter().copied()).collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// Returns the text at the right.
fn right_text(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> String {
    fixture.context.read(|app| comparison.read(app).document().read(app).model().map(|model| model.snapshot().to_text())).unwrap_or_default()
}

/// Returns whether the state of the active comparison says that it is a summary.
fn is_summary(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).and_then(|state| state.get("isSummary").cloned()).unwrap_or_default()
}

/// Puts the caret of `side` in its 1-based line `line` without opening anything, and gives it the keyboard.
fn put_caret(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide, line: usize) {
    if keyboard_side(fixture, comparison) != side {
        assert_eq!(fixture.run("comparison.switch-side", &[]), CommandOutcome::Completed);
    }
    let place = fixture.context.read(|app| {
        let model = comparison.read(app).editor(side).read(app).model();
        model.and_then(|model| model.snapshot().line_start(LineIndex::new(line - 1))).unwrap_or_default().get().to_string()
    });
    assert_eq!(fixture.run("editor.set-selection", &[("anchor", &place), ("head", &place)]), CommandOutcome::Completed);
}

/// Covers COMPARE-055 and COMPARE-101: the summary works in every mode, and the state says so.
#[test]
fn toggle_summary_when_run_in_any_mode_should_show_only_what_differs() {
    for mode in ["sideBySide", "inline", "leftOnly", "rightOnly"] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (_, comparison) = compare(&fixture, &numbered(&[]), &numbered(&[11, 31])).expect("the comparison opens");
        fixture.run("comparison.set-view-mode", &[("mode", mode)]);
        let before = is_summary(&fixture);

        // Act
        let outcome = fixture.run("comparison.toggle-summary", &[]);

        // Assert
        assert_eq!((outcome, before, is_summary(&fixture)), (CommandOutcome::Completed, false.into(), true.into()), "{mode}");
        assert_eq!(shown(&fixture, &comparison), [summary_with(&[]), summary_with(&[])], "{mode}");
        fixture.run("comparison.toggle-summary", &[]);
        assert_eq!(shown(&fixture, &comparison), [(); 2].map(|()| (1..=40).collect::<Vec<_>>()), "{mode}");
    }
}

/// Covers COMPARE-055: it belongs to the tab and is off at first.
#[test]
fn open_when_another_comparison_is_a_summary_should_show_all_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    summarize(&fixture).expect("the summary is shown");

    // Act
    let later = fixture.file("Other.cs", numbered(&[11])).and_then(|file| {
        let left = fixture.file("Left.cs", numbered(&[]))?;
        let paths = [left, file].map(|path| path.to_string_lossy().into_owned());
        Ok(fixture.run("comparison.compare-files", &[("leftPath", &paths[0]), ("rightPath", &paths[1])]))
    });
    fixture.wait_for_structure();

    // Assert
    assert_eq!(later, Ok(CommandOutcome::Completed));
    assert_eq!(is_summary(&fixture), false);
}

/// Covers COMPARE-055: Enter in the row shows its lines in both texts and changes nothing.
#[test]
fn new_line_when_the_caret_is_in_a_row_of_folded_lines_should_open_it_on_both_sides() {
    for side in SIDES {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let comparison = summarize(&fixture).expect("the summary is shown");
        put_caret(&fixture, &comparison, side, 15);

        // Act
        let outcome = fixture.run("editor.new-line", &[]);

        // Assert
        let opened: Vec<usize> = (15..=27).collect();
        assert_eq!(outcome, CommandOutcome::Completed, "{side:?}");
        assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)], "{side:?}");
        assert_eq!((right_text(&fixture, &comparison), place(&fixture, &comparison)), (numbered(&[11, 31]), (side, 15)), "{side:?}");
    }
}

/// Covers COMPARE-055: typing there shows the lines, and they stay when the texts are compared again.
#[test]
fn type_text_when_the_caret_is_in_a_row_of_folded_lines_should_open_it_and_keep_it_open() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    put_caret(&fixture, &comparison, ComparedSide::Right, 15);

    // Act
    fixture.type_text("x");

    // Assert
    let opened: Vec<usize> = (15..=27).collect();
    assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)]);
    fixture.wait_for_structure();
    assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)], "after both were compared again");
    assert!(right_text(&fixture, &comparison).contains("\nxline 15\n"));
}

/// Covers COMPARE-055: what puts the caret in a hidden line opens what hides it.
#[test]
fn go_to_line_when_the_line_is_folded_should_open_what_hides_it() {
    for side in SIDES {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let comparison = summarize(&fixture).expect("the summary is shown");
        put_caret(&fixture, &comparison, side, 11);

        // Act
        let outcome = fixture.run("edit.go-to-line", &[("line", "20")]);

        // Assert
        let opened: Vec<usize> = (15..=27).collect();
        assert_eq!((outcome, place(&fixture, &comparison)), (CommandOutcome::Completed, (side, 20)));
        assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)], "{side:?}");
    }
}

/// Covers COMPARE-055 and COMPARE-040: F8 goes on from difference to difference, and opens nothing.
#[test]
fn next_difference_when_equal_lines_are_folded_should_go_to_the_next_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    put_caret(&fixture, &comparison, ComparedSide::Right, 11);

    // Act
    let outcome = fixture.run("comparison.next-difference", &[]);

    // Assert
    assert_eq!((outcome, place(&fixture, &comparison)), (CommandOutcome::Completed, (ComparedSide::Right, 31)));
    assert_eq!(shown(&fixture, &comparison), [summary_with(&[]), summary_with(&[])]);
}

/// Covers COMPARE-053 and COMPARE-055: with both texts in one editor the caret goes through the rows that are seen.
#[test]
fn caret_down_when_both_texts_are_in_one_editor_should_go_through_the_rows_that_are_shown() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    fixture.run("comparison.set-view-mode", &[("mode", "inline")]);
    put_caret(&fixture, &comparison, ComparedSide::Right, 1);

    // Act
    let places: Vec<(ComparedSide, usize)> = (0..10)
        .map(|_| {
            fixture.run("editor.caret-down", &[]);
            place(&fixture, &comparison)
        })
        .collect();

    // Assert
    let expected = [(8, true), (9, true), (10, true), (11, false), (11, true), (12, true), (13, true), (14, true), (15, true), (28, true)];
    assert_eq!(places, expected.map(|(line, is_right)| (if is_right { ComparedSide::Right } else { ComparedSide::Left }, line)));
}

/// Covers COMPARE-056: the caret stays in its line, hidden or not, through changes of the mode too.
#[test]
fn toggle_summary_when_the_caret_is_in_an_equal_line_should_keep_its_place() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, &numbered(&[]), &numbered(&[11, 31])).expect("the comparison opens");
    put_caret(&fixture, &comparison, ComparedSide::Right, 20);

    // Act
    fixture.run("comparison.toggle-summary", &[]);
    fixture.run("comparison.set-view-mode", &[("mode", "rightOnly")]);

    // Assert
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Right, 20));
    assert_eq!(shown(&fixture, &comparison), [summary_with(&[]), summary_with(&[])]);
}

/// Covers COMPARE-055: a line that is seen and has the caret is not hidden when it differs no more.
#[test]
fn undo_when_the_last_change_of_a_line_goes_should_keep_the_line_of_the_caret_shown() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    put_caret(&fixture, &comparison, ComparedSide::Right, 31);
    fixture.run("editor.select-line-end", &[]);

    // Act
    fixture.type_text("line 31");
    fixture.wait_for_structure();

    // Assert
    let [left, right] = shown(&fixture, &comparison);
    assert_eq!(right_text(&fixture, &comparison), numbered(&[11]));
    assert!(right.contains(&31) && right.contains(&40), "{right:?}");
    assert_eq!(left, right);
}

/// Covers COMPARE-055: a click on the row shows its lines.
#[test]
fn pointer_down_when_a_row_of_folded_lines_is_pressed_should_open_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    fixture.run("comparison.set-view-mode", &[("mode", "inline")]);
    window.run_until_parked();
    let removed = window.debug_bounds("comparison-removed-row-11").expect("the removed line is drawn");

    // Act
    let four_rows_above = removed.top() - removed.size.height * 3.5;
    window.simulate_click(point(removed.left() + px(200.0), four_rows_above), Modifiers::none());
    window.run_until_parked();

    // Assert
    let opened: Vec<usize> = (1..=7).collect();
    assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)]);
    assert_eq!(right_text(&fixture, &comparison), numbered(&[11, 31]));
}

/// Covers COMPARE-020: Summary is no placeholder any more, and has its key.
#[test]
fn keys_when_pressed_should_toggle_the_summary() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, &numbered(&[]), &numbered(&[11])).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    // Act
    window.simulate_keystrokes("ctrl-\\ ctrl-5");
    window.run_until_parked();

    // Assert
    assert_eq!(is_summary(&fixture), true);
    assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("comparison.toggle-summary"))));
}

/// Covers COMPARE-055: a search selects what it found through this, which opens what hides it.
#[test]
fn select_range_when_the_text_is_folded_should_open_what_hides_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = summarize(&fixture).expect("the summary is shown");
    let start = right_text(&fixture, &comparison).find("line 20").map(ByteOffset::new).expect("the line is in the text");
    let editor = fixture.context.read(|app| comparison.read(app).editor(ComparedSide::Right).clone());

    // Act
    fixture.context.update(|app| editor.update(app, |view, context| view.select_range(start..ByteOffset::new(start.get() + 7), context)));

    // Assert
    let opened: Vec<usize> = (15..=27).collect();
    assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)]);
}

/// Covers COMPARE-055: undoing goes to what it changed, and that is still seen when it differs no more.
#[test]
fn undo_when_the_changed_line_becomes_equal_should_go_there_and_keep_it_shown() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, &numbered(&[]), &numbered(&[11, 31])).expect("the comparison opens");
    put_caret(&fixture, &comparison, ComparedSide::Right, 20);
    fixture.type_text("x");
    fixture.wait_for_structure();
    put_caret(&fixture, &comparison, ComparedSide::Right, 11);
    fixture.run("comparison.toggle-summary", &[]);

    // Act
    let outcome = fixture.run("edit.undo", &[]);
    fixture.wait_for_structure();

    // Assert
    let opened: Vec<usize> = (15..=27).collect();
    assert_eq!((outcome, place(&fixture, &comparison)), (CommandOutcome::Completed, (ComparedSide::Right, 20)));
    assert_eq!(right_text(&fixture, &comparison), numbered(&[11, 31]));
    assert_eq!(shown(&fixture, &comparison), [summary_with(&opened), summary_with(&opened)]);
}
