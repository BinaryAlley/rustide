//! Integration tests for the tab that shows an earlier version of a file beside the file itself (COMPARE-010 to COMPARE-015, COMPARE-030 to COMPARE-050).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Entity, Focusable as _, Modifiers, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{BraceIndentationProvider, IndentationProvider};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_syntax::fixtures::FakeClassifier;
use rustide_text::{ComparedSide, LineEnding, LineIndex, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, MainWindow, SolutionService, StateRegistry, StatusMessage, install_key_bindings};
use rustide_workspace::TextFile;

use crate::editor_fixture::EditorFixture;

/// The earlier text: its third line was removed since, and a word of its fifth line changed.
const EARLIER: &str = "one\ntwo\ngone\nthree\nfour old\nfive\n";

/// The text of the file.
const NOW: &str = "one\ntwo\nthree\nfour new\nfive\n";

/// An earlier text with three differences from [`NOW_WITH_THREE`]: a changed line, a removed one and a changed one.
pub(crate) const EARLIER_WITH_THREE: &str = "one\ntwo old\nthree\ngone\nfour\nfive old\nsix\n";

/// The text that [`EARLIER_WITH_THREE`] is compared with.
pub(crate) const NOW_WITH_THREE: &str = "one\ntwo new\nthree\nfour\nfive new\nsix\n";

/// Returns the comparison of `earlier` with the file at `file`.
fn comparison_of(file: PathBuf, earlier: &str) -> ComparisonWithFile {
    ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    }
}

/// Writes `now` into a file, opens the comparison of `earlier` with it and lets the differences be found. Returns the file and the tab.
///
/// # Errors
///
/// Returns why there is no such tab.
pub(crate) fn compare(fixture: &EditorFixture, earlier: &str, now: &str) -> Result<(PathBuf, Entity<ComparisonDocument>), String> {
    let file = fixture.file("Sample.cs", now)?;
    fixture.context.update(|app| comparison_of(file.clone(), earlier).open(app))?;
    fixture.wait_for_structure();
    Ok((file, active_comparison(fixture)?))
}

/// Returns the entry of the active tab.
///
/// # Errors
///
/// Returns that no tab is open.
fn active_entry(fixture: &EditorFixture) -> Result<DocumentEntry, String> {
    fixture.context.read(|app| fixture.documents.read(app).active().cloned()).ok_or_else(|| "no tab is open".to_owned())
}

/// Returns the comparison in the active tab.
///
/// # Errors
///
/// Returns that the active tab shows something else.
fn active_comparison(fixture: &EditorFixture) -> Result<Entity<ComparisonDocument>, String> {
    active_entry(fixture)?.view().clone().downcast().map_err(|_| "the active tab is no comparison".to_owned())
}

/// Returns the title of the active tab.
///
/// # Errors
///
/// Returns that no tab is open.
fn title(fixture: &EditorFixture) -> Result<String, String> {
    let entry = active_entry(fixture)?;
    Ok(fixture.context.read(|app| entry.title(app).to_string()))
}

/// Returns the text on `side`, the 1-based line of its caret, and how many heights of a row its last line is below its first one.
///
/// # Errors
///
/// Returns that the text is not there.
pub(crate) fn side(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide) -> Result<(String, usize, f32), String> {
    fixture.context.read(|app| {
        let model = comparison.read(app).editor(side).read(app).model().ok_or("the text is not there")?;
        let display = model.outlining().display_map();
        let last_row = display.row_of_line(model.snapshot().last_line());
        Ok((model.snapshot().to_text(), model.caret_line().get().saturating_add(1), display.offset_of_row(last_row, 0.0)))
    })
}

/// Returns which side has the keyboard.
pub(crate) fn keyboard_side(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> ComparedSide {
    fixture.context.read(|app| comparison.read(app).keyboard_side())
}

/// Returns how many differences are shown on `side`.
fn difference_count(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide) -> Option<usize> {
    fixture.context.read(|app| {
        let rows = comparison.read(app).editor(side).read(app).model()?.outlining().display_map().compared_rows()?;
        Some(rows.comparison().difference_count())
    })
}

/// Covers COMPARE-010, COMPARE-011, COMPARE-014 and COMPARE-033: both texts are there and equally high, and the caret is at the first difference, in the
/// left text when nothing was added there.
#[test]
fn open_when_lines_were_only_removed_first_should_put_the_caret_into_the_left_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let (_, comparison) = compare(&fixture, EARLIER, NOW).expect("the comparison opens");

    // Assert
    let (left, left_line, left_height) = side(&fixture, &comparison, ComparedSide::Left).expect("the left text is there");
    let (right, _, right_height) = side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there");
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs");
    assert_eq!((left.as_str(), right.as_str()), (EARLIER, NOW));
    assert!((left_height - right_height).abs() < f32::EPSILON, "{left_height} {right_height}");
    assert_eq!((keyboard_side(&fixture, &comparison), left_line), (ComparedSide::Left, 3));
    assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Left), Some(2));
    assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Right), Some(2));
}

/// Covers COMPARE-014: the caret is in the right text when the first difference has lines there.
#[test]
fn open_when_a_line_changed_first_should_put_the_caret_into_the_right_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let (_, comparison) = compare(&fixture, "one\ntwo old\nthree\n", "one\ntwo new\nthree\n").expect("the comparison opens");

    // Assert
    let (_, line, _) = side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there");
    assert_eq!((keyboard_side(&fixture, &comparison), line), (ComparedSide::Right, 2));
}

/// Covers COMPARE-070: the same comparison is opened once.
#[test]
fn open_when_the_comparison_is_open_should_show_its_tab() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, EARLIER, NOW).expect("the comparison opens");
    fixture.open("Other.txt", "other").expect("the file opens");

    // Act
    let opened = fixture.context.update(|app| comparison_of(file, EARLIER).open(app));

    // Assert
    fixture.settle();
    assert_eq!(opened, Ok(()));
    assert_eq!(active_comparison(&fixture), Ok(comparison));
    assert_eq!(fixture.context.read(|app| fixture.documents.read(app).documents().len()), 2);
}

/// Covers COMPARE-013 and DOCWELL-051: a comparison is a preview, also when it is opened again, until the text at its right is changed.
#[test]
fn open_when_called_should_show_a_preview_that_editing_keeps() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.open("Sample.cs", "one\ntwo new\n").expect("the file opens");
    let is_preview = || {
        fixture.context.read(|app| {
            let well = fixture.documents.read(app);
            well.active().map(|entry| well.is_preview(entry.path()))
        })
    };

    // Act
    let mut seen = Vec::new();
    for _ in 0..2 {
        let opened = fixture.context.update(|app| comparison_of(file.clone(), "one\ntwo old\n").open(app));
        fixture.wait_for_structure();
        seen.push((opened, is_preview()));
    }
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_structure();

    // Assert
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs*");
    assert_eq!(seen, [(Ok(()), Some(true)), (Ok(()), Some(true))]);
    assert_eq!(is_preview(), Some(false));
    assert!(active_comparison(&fixture).is_ok(), "the comparison stays the active tab");
}

/// Covers COMPARE-049: an open document is what is compared, with the text that is not saved yet.
#[test]
fn open_when_the_document_has_unsaved_text_should_compare_that() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.open("Sample.cs", NOW).expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "zero ")]);

    // Act
    let opened = fixture.context.update(|app| comparison_of(file, NOW).open(app));

    // Assert
    fixture.wait_for_structure();
    let comparison = active_comparison(&fixture).expect("the comparison is active");
    assert_eq!(opened, Ok(()));
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there").0, format!("zero {NOW}"));
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs*");
}

/// Covers COMPARE-048 to COMPARE-050 and COMPARE-011: what is typed at the right goes into the document, whose differences are found anew, and the tab has a
/// star. The changed document gets no tab of its own, but it is found as open, so that nothing of it is lost, and the comparison stays the active one.
#[test]
fn typing_when_the_right_text_has_the_keyboard_should_change_the_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, "one\ntwo old\nthree\n", "one\ntwo new\nthree\n").expect("the comparison opens");

    // Act
    fixture.run("editor.caret-document-start", &[]);
    fixture.type_text("ab");
    fixture.wait_for_structure();

    // Assert
    let (text, line, _) = side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there");
    let document = fixture.context.read(|app| fixture.documents.read(app).find(&file).cloned()).expect("the document is open");
    assert!(!fixture.context.read(|app| fixture.documents.read(app).has_tab(&file)));
    assert_eq!((text.as_str(), line), ("abone\ntwo new\nthree\n", 1));
    assert_eq!(fixture.context.read(|app| document.text_snapshot(app).map(|snapshot| snapshot.to_text())), Some(text));
    assert!(fixture.context.read(|app| document.is_dirty(app)));
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs*");
    assert_eq!(active_comparison(&fixture), Ok(comparison.clone()));
    assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Left), Some(1));
}

/// Covers COMPARE-049: Undo in the comparison takes back what was typed there, one run of typing at once, in the document's own history.
#[test]
fn undo_when_text_was_typed_at_the_right_should_take_it_back() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    fixture.type_text("ab");

    // Act
    let outcome = fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there").0, "one\ntwo new\n");
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs");
}

/// Covers COMPARE-049: Save in the comparison writes the document.
#[test]
fn save_when_text_was_typed_at_the_right_should_write_the_file() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, _) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    fixture.type_text("ab");

    // Act
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fs::read_to_string(file).expect("the file can be read"), "one\nabtwo new\n");
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs");
}

/// Covers COMPARE-050 and COMPARE-033: a line put in at the right gets room beside it at the left.
#[test]
fn typing_when_a_line_is_added_at_the_right_should_make_room_for_it_at_the_left() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\ntwo old\nthree\n", "one\ntwo new\nthree\n").expect("the comparison opens");
    let before = side(&fixture, &comparison, ComparedSide::Left).expect("the left text is there").2;

    // Act
    fixture.run("editor.caret-document-end", &[]);
    fixture.run("editor.insert-text", &[("text", "\n\n")]);
    fixture.run("editor.caret-document-start", &[]);
    fixture.run("editor.insert-text", &[("text", "zero\n")]);
    fixture.wait_for_structure();

    // Assert
    let left = side(&fixture, &comparison, ComparedSide::Left).expect("the left text is there").2;
    assert!(left > before, "{left} {before}");
}

/// Covers COMPARE-049: when the document closes and its changes are given up, the comparison goes on with the text of the file.
#[test]
fn close_when_the_changes_of_the_document_are_given_up_should_show_the_file_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    fixture.type_text("ab");

    // Act
    let closed = fixture.context.update(|app| fixture.documents.update(app, |documents, context| documents.close(&file, context)));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(closed, Ok(()));
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there").0, "one\ntwo new\n");
    assert_eq!(title(&fixture).expect("a tab is open"), "Diff - Sample.cs");
    assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Left), Some(1));
}

/// Covers COMPARE-049: a file that a comparison has open is not opened a second time.
#[test]
fn open_when_a_comparison_has_the_document_should_show_the_same_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, EARLIER, NOW).expect("the comparison opens");

    // Act
    fixture.run("file.open-file", &[("path", &file.to_string_lossy())]);

    // Assert
    let shown = active_entry(&fixture).expect("a tab is open").view().entity_id();
    assert_eq!(shown, fixture.context.read(|app| comparison.read(app).document().entity_id()));
}

/// Covers COMPARE-048: the earlier text cannot be changed, and it is said why.
#[test]
fn typing_when_the_left_text_has_the_keyboard_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, EARLIER, NOW).expect("the comparison opens");

    // Act
    let outcome = fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("typing went on: {outcome:?}") };
    assert!(message.contains("Sample.cs"), "{message}");
    assert_eq!(side(&fixture, &comparison, ComparedSide::Left).expect("the left text is there").0, EARLIER);
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).expect("the right text is there").0, NOW);
}

/// Covers COMPARE-042 and COMPARE-044: scrolling and zooming one text does the same with the other.
#[test]
fn scrolling_when_one_text_moves_should_move_the_other() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let now = (0..200).map(|number| format!("line {number}")).collect::<Vec<_>>().join("\n");
    let (_, comparison) = compare(&fixture, &now.replace("line 1\n", "line one\n"), &now).expect("the comparison opens");
    let before = fixture.context.read(|app| comparison.read(app).scrolled(app));

    // Act
    for _ in 0..3 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.run("editor.set-zoom", &[("percent", "150")]);

    // Assert
    let [left, right] = fixture.context.read(|app| comparison.read(app).scrolled(app));
    assert_eq!(left, right);
    assert_ne!([left, right], before);
}

/// Covers COMPARE-044: the command moves the line between the texts, and refuses what is no share.
#[test]
fn move_comparison_divider_when_given_a_share_should_take_only_one_between_0_and_1() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, EARLIER, NOW).expect("the comparison opens");
    let share = || fixture.context.read(|app| comparison.read(app).left_share());
    let before = share();

    // Act
    let moved = fixture.run("window.move-comparison-divider", &[("share", "0.75")]);
    let refused = fixture.run("window.move-comparison-divider", &[("share", "1.5")]);

    // Assert
    assert_eq!(moved, CommandOutcome::Completed);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert!(share() > before);
}

/// Covers COMPARE-012 and COMPARE-044: in a window both texts are equally wide below their names, which are over them.
#[test]
fn open_when_there_is_a_window_should_draw_both_texts_equally_wide() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let mut window = fixture.open_window();

    // Act
    compare(&fixture, EARLIER, NOW).expect("the comparison opens");
    window.run_until_parked();

    // Assert
    let mut bounds = |selector| window.debug_bounds(selector).expect("it is drawn");
    let (left, right) = (bounds("comparison-text-left"), bounds("comparison-text-right"));
    let (left_name, right_name) = (bounds("comparison-name-left"), bounds("comparison-name-right"));
    assert!((f32::from(left.size.width) - f32::from(right.size.width)).abs() < 1.0, "{left:?} {right:?}");
    assert!(left.right() < right.left());
    assert!(left_name.bottom() <= left.top() && right_name.bottom() <= right.top());
    assert_eq!((left_name.left(), right_name.left()), (left.left(), right.left()));
}

/// Covers COMPARE-012: each name has the icon of its file, and one editor for both texts has both names above it.
#[test]
fn names_when_drawn_should_have_an_icon_for_each_version_that_is_shown() {
    for (mode, expected) in [("sideBySide", [true, true]), ("inline", [true, true]), ("leftOnly", [true, false]), ("rightOnly", [false, true])] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let mut window = fixture.open_window();
        compare(&fixture, EARLIER, NOW).expect("the comparison opens");

        // Act
        let outcome = fixture.run("comparison.set-view-mode", &[("mode", mode)]);
        window.run_until_parked();

        // Assert
        let drawn = ["comparison-name-icon-left", "comparison-name-icon-right"].map(|icon| window.debug_bounds(icon).is_some());
        assert_eq!((outcome, drawn), (CommandOutcome::Completed, expected), "mode: {mode}");
    }
}

/// Covers COMPARE-020: the numbers of removed and of added lines are both shown, also when one is zero.
#[test]
fn upper_line_when_no_line_was_removed_or_added_should_show_both_numbers() {
    for (case, earlier, now) in [("only added", "one\n", "one\ntwo\n"), ("only removed", "one\ntwo\n", "one\n"), ("equal", "one\n", "one\n")] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let mut window = fixture.open_window();

        // Act
        compare(&fixture, earlier, now).expect("the comparison opens");
        window.run_until_parked();

        // Assert
        let drawn = ["comparison-removed-lines", "comparison-added-lines"].map(|part| window.debug_bounds(part).is_some());
        assert_eq!(drawn, [true, true], "case: {case}");
    }
}
/// Covers COMPARE-070 for agents: the state of the tab has nothing of the texts.
#[test]
fn state_when_a_comparison_is_open_should_have_no_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, EARLIER, NOW).expect("the comparison opens");
    let entry = active_entry(&fixture).expect("a tab is open");

    // Act
    let (state, text) = fixture.context.read(|app| (entry.state(app).to_string(), entry.text_snapshot(app)));

    // Assert
    assert!(!state.contains("gone") && !state.contains("three"), "{state}");
    assert!(text.is_none());
}

/// Returns the comparison that [`EARLIER_WITH_THREE`] and [`NOW_WITH_THREE`] have, open in `fixture`.
///
/// # Errors
///
/// Returns why there is none.
pub(crate) fn compare_three(fixture: &EditorFixture) -> Result<Entity<ComparisonDocument>, String> {
    compare(fixture, EARLIER_WITH_THREE, NOW_WITH_THREE).map(|(_, comparison)| comparison)
}

/// Returns the side with the keyboard and the 1-based line of its caret.
pub(crate) fn place(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> (ComparedSide, usize) {
    let with_keyboard = keyboard_side(fixture, comparison);
    (with_keyboard, side(fixture, comparison, with_keyboard).map_or(0, |(_, line, _)| line))
}

/// Returns the text in the status bar.
pub(crate) fn status(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).to_string())
}

/// Opens the main window with the keys of all commands and the focus in `comparison`.
///
/// # Errors
///
/// Returns that there is no solution service.
pub(crate) fn open_main_window(fixture: &mut EditorFixture, comparison: &Entity<ComparisonDocument>) -> Result<VisualTestContext, String> {
    let (docking, documents) = (fixture.docking.clone(), fixture.documents.clone());
    let solution = fixture.context.read(SolutionService::main).ok_or("the shell has no solution service")?;
    fixture.context.update(install_key_bindings);
    let (_, window) = fixture.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
    window.update(|activated, app| {
        activated.activate_window();
        activated.focus(&comparison.focus_handle(app), app);
    });
    window.run_until_parked();
    Ok(window.clone())
}

/// Covers COMPARE-040: one after the other is gone to, on the side that has lines there, and at the last one nothing moves and the status bar says so.
#[test]
fn next_difference_when_run_should_go_through_all_and_stop_at_the_last() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let first = place(&fixture, &comparison);

    // Act
    let places = [(); 3].map(|()| {
        let outcome = fixture.run("comparison.next-difference", &[]);
        (outcome, place(&fixture, &comparison), status(&fixture))
    });

    // Assert
    let [second, third, after_the_last] = places;
    assert_eq!(first, (ComparedSide::Right, 2));
    assert_eq!((second.0, second.1), (CommandOutcome::Completed, (ComparedSide::Left, 4)), "it was only removed");
    assert_eq!((third.0, third.1), (CommandOutcome::Completed, (ComparedSide::Left, 6)), "the keyboard stays where the difference has lines");
    assert_eq!(after_the_last, (CommandOutcome::Completed, (ComparedSide::Left, 6), "There are no more differences.".to_owned()));
}

/// Covers COMPARE-040: within a difference its start is the previous one, and before the first one nothing moves.
#[test]
fn previous_difference_when_run_should_go_to_the_nearest_start_above() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\nfour\n", "one\ntwo\nthree\nfour\n").expect("the comparison opens");
    fixture.run("editor.caret-down", &[]);
    let within = place(&fixture, &comparison);

    // Act
    let outcome = fixture.run("comparison.previous-difference", &[]);

    // Assert
    let start = place(&fixture, &comparison);
    fixture.run("comparison.previous-difference", &[]);
    assert_eq!((within, outcome, start), ((ComparedSide::Right, 3), CommandOutcome::Completed, (ComparedSide::Right, 2)));
    assert_eq!((place(&fixture, &comparison), status(&fixture)), (start, "There are no more differences.".to_owned()));
}

/// Covers COMPARE-100: a difference is gone to by its number, and a number that none has is refused.
#[test]
fn go_to_difference_when_given_a_number_should_take_only_one_that_there_is() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");

    // Act
    let outcome = fixture.run("comparison.go-to-difference", &[("index", "2")]);

    // Assert
    assert_eq!((outcome, place(&fixture, &comparison)), (CommandOutcome::Completed, (ComparedSide::Right, 5)));
    for refused in ["3", "-1", "two"] {
        let answer = fixture.run("comparison.go-to-difference", &[("index", refused)]);
        assert!(matches!(answer, CommandOutcome::Failed { .. }), "case: {refused}: {answer:?}");
    }
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Right, 5));
}

/// Covers COMPARE-040, COMPARE-060 and COMPARE-100: without a difference, and without a comparison, the commands are disabled.
#[test]
fn next_difference_when_the_texts_are_equal_should_be_disabled() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, NOW, NOW).expect("the comparison opens");
    let ids = ["comparison.next-difference", "comparison.previous-difference", "comparison.switch-side"].map(CommandId::new);
    let enabled = |app: &App| ids.map(|id| CommandDispatcher::is_enabled(app, id));

    // Act
    let in_comparison = fixture.context.read(enabled);

    // Assert
    let said = fixture.context.read(|app| comparison.read(app).counts_text(app));
    fixture.open("Other.txt", "other").expect("the file opens");
    assert_eq!(in_comparison, [false, false, true]);
    assert_eq!(said, "No changes");
    assert_eq!(fixture.context.read(enabled), [false; 3]);
}

/// Covers COMPARE-040: the difference is at a third of the view, or at its top when it is higher than the view.
#[test]
fn next_difference_when_it_is_out_of_view_should_scroll_it_to_a_third() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let equal = "equal\n".repeat(300);
    let (_, comparison) = compare(&fixture, &format!("a\n{equal}{equal}"), &format!("b\n{equal}new\n{equal}{}", "high\n".repeat(200))).expect("it opens");
    let window = fixture.open_window();
    let scrolled = |of: &EditorFixture| of.context.read(|app| comparison.read(app).scrolled(app));

    // Act
    fixture.run("comparison.next-difference", &[]);
    window.run_until_parked();

    // Assert
    let [left, right] = scrolled(&fixture);
    fixture.run("comparison.next-difference", &[]);
    window.run_until_parked();
    let [_, at_the_high_one] = scrolled(&fixture);
    assert!(right.0 > 280.0 && right.0 < 298.0, "row 301 is below the top: {right:?}");
    assert!((left.0 - right.0).abs() < f32::EPSILON, "{left:?} {right:?}");
    assert!((at_the_high_one.0 - 602.0).abs() < f32::EPSILON, "{at_the_high_one:?}");
}

/// Covers COMPARE-045: the keyboard goes to the same row, or to the line above the rows that the side lacks, and the column stays where the line reaches.
#[test]
fn switch_side_when_run_should_go_to_the_same_row() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    fixture.run("comparison.next-difference", &[]);
    let removed = place(&fixture, &comparison);

    // Act
    let outcome = fixture.run("comparison.switch-side", &[]);

    // Assert
    let above = place(&fixture, &comparison);
    fixture.run("comparison.switch-side", &[]);
    assert_eq!((removed, outcome, above), ((ComparedSide::Left, 4), CommandOutcome::Completed, (ComparedSide::Right, 3)));
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Left, 3), "the same row, and not the one from before");
}

/// Covers COMPARE-024, COMPARE-040 and COMPARE-045: the keys work in the text, and a press on an arrow leaves the keyboard there.
#[test]
fn keys_when_pressed_in_a_comparison_should_move_in_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    window.simulate_keystrokes("f8");
    let after_next = place(&fixture, &comparison);
    window.simulate_keystrokes("shift-f8");
    let after_previous = place(&fixture, &comparison);
    window.simulate_keystrokes("ctrl-\\ ctrl-tab");
    let after_switch = place(&fixture, &comparison);

    // Act
    let button = window.debug_bounds("comparison.next-difference-button").expect("the arrow is drawn");
    window.simulate_click(button.center(), Modifiers::none());

    // Assert
    let after_click = place(&fixture, &comparison);
    window.simulate_keystrokes("f8");
    assert_eq!((after_next, after_previous, after_switch), ((ComparedSide::Left, 4), (ComparedSide::Left, 2), (ComparedSide::Right, 2)));
    assert_eq!(after_click, (ComparedSide::Left, 4));
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Left, 6), "the key still reaches the text");
}

/// Covers COMPARE-020 and COMPARE-022: the counts are those of the differences and lines, and those of the lines go when the tab is narrow.
#[test]
fn upper_line_when_drawn_should_show_the_counts_that_there_is_room_for() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = fixture.open_window();
    let parts = [
        "comparison.previous-difference-button",
        "comparison.next-difference-button",
        "comparison-changes",
        "comparison-removed-lines",
        "comparison-added-lines",
    ];
    let in_order = |of: &mut VisualTestContext| parts.map(|part| of.debug_bounds(part).map(|bounds| bounds.origin.x));

    // Act
    let wide = in_order(&mut window);

    // Assert
    window.simulate_resize(size(px(300.0), px(500.0)));
    window.refresh().expect("the window is open");
    window.run_until_parked();
    let narrow = in_order(&mut window);
    assert!(wide.iter().all(Option::is_some) && wide.is_sorted_by(|first, second| first < second), "{wide:?}");
    assert_eq!(narrow.map(|part| part.is_some()), [true, true, true, false, false]);
    assert_eq!(fixture.context.read(|app| comparison.read(app).counts_text(app)), "3 changes");
}

/// Covers COMPARE-020 and AGENTS.md rule 16: the arrows point up and down, and each of these parts has an icon of its own that was drawn.
#[test]
fn command_when_it_is_in_the_upper_line_should_have_its_drawn_icon() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let expected = [
        ("comparison.previous-difference", "previous-difference"),
        ("comparison.next-difference", "next-difference"),
        ("comparison.toggle-staging-controls", "staging-controls"),
        ("comparison.toggle-summary", "comparison-summary"),
    ];

    for (id, icon) in expected {
        // Act
        let command = fixture.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.and_then(|found| found.icon), Some(icon), "{id}");
        assert!(sources.join(format!("{icon}.pcraft")).is_file(), "{icon} was not drawn");
    }
}

/// Covers COMPARE-104 until agents may move in a comparison: nothing moves for them.
#[test]
fn next_difference_when_an_agent_asks_should_move_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let before = place(&fixture, &comparison);

    // Act
    let outcomes = ["comparison.next-difference", "comparison.previous-difference", "comparison.switch-side"].map(|id| {
        fixture.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), agent_app)
            })
        })
    });

    // Assert
    assert!(outcomes.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{outcomes:?}");
    assert_eq!(place(&fixture, &comparison), before);
}

/// Covers COMPARE-061: texts that are equal but for their line endings say so, and those that are equal in that too say nothing.
#[test]
fn message_when_only_the_line_endings_differ_should_name_them() {
    for (earlier, expected) in
        [("one\r\ntwo\r\n", Some("The texts are the same. Only the line endings differ: CRLF and LF.")), ("one\ntwo\n", None), ("one\r\nother\r\n", None)]
    {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let (_, comparison) = compare(&fixture, earlier, "one\ntwo\n").expect("the comparison opens");

        // Act
        let message = fixture.context.read(|app| comparison.read(app).message(app));

        // Assert
        let mut window = fixture.open_window();
        assert_eq!(message.as_deref(), expected, "case: {earlier:?}");
        assert_eq!(window.debug_bounds("comparison-message").is_some(), expected.is_some(), "case: {earlier:?}");
    }
}

/// Covers COMPARE-064: a file that is new has an empty text at its left, and all its lines are added.
#[test]
fn open_when_there_is_no_earlier_version_should_show_all_lines_as_added() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let (_, comparison) = compare(&fixture, "", "one\n\ntwo\n").expect("the comparison opens");

    // Assert
    let counts = fixture.context.read(|app| {
        let compared = comparison.read(app).editor(ComparedSide::Right).read(app).model()?.outlining().display_map().compared_rows()?.comparison().clone();
        Some((compared.changed_line_count(ComparedSide::Left), compared.changed_line_count(ComparedSide::Right)))
    });
    assert_eq!(counts, Some((0, 3)), "no removed line, and every line of the file added");
}

/// Covers COMPARE-064: a deleted file has an empty text at the right that cannot be edited, and no file is written or opened for it.
#[test]
fn open_deleted_when_the_file_is_gone_should_show_all_lines_as_removed() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Gone.cs", "").expect("the file can be written");
    fs::remove_file(&file).expect("the file is there");

    // Act
    let opened = fixture.context.update(|app| comparison_of(file.clone(), "one\ntwo\n").open_deleted("the last commit", app).map(drop));

    // Assert
    fixture.wait_for_structure();
    let comparison = active_comparison(&fixture).expect("the comparison is active");
    fixture.context.update(|app| comparison.update(app, |view, context| view.editor(ComparedSide::Right).focus_handle(context)));
    fixture.run("comparison.switch-side", &[]);
    let typed = fixture.run("editor.insert-text", &[("text", "new")]);
    assert_eq!(opened, Ok(()));
    assert_eq!(keyboard_side(&fixture, &comparison), ComparedSide::Right);
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(text, ..)| text), Ok(String::new()));
    assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Left), Some(1));
    assert!(matches!(typed, CommandOutcome::Failed { .. }), "{typed:?}");
    assert!(!file.exists() && title(&fixture) == Ok("Diff - Sample.cs".replace("Sample", "Gone")));
}

/// Covers COMPARE-051: another earlier version takes the place of the one at the left, with its name, and what is in view stays.
#[test]
fn open_kept_as_when_the_tab_is_there_should_take_the_new_earlier_version() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", NOW).expect("the file can be written");
    let open = |earlier: &str, version: &'static str| {
        let comparison = ComparisonWithFile { earlier_version: version.into(), ..comparison_of(file.clone(), earlier) };
        let opened = fixture.context.update(|app| comparison.open_kept_as("the last commit", app).map(drop));
        fixture.wait_for_structure();
        opened
    };
    open(EARLIER, "a1b2c3d4").expect("the comparison opens");
    let comparison = active_comparison(&fixture).expect("the comparison is active");
    fixture.run("comparison.go-to-difference", &[("index", "1")]);
    let before = place(&fixture, &comparison);

    // Act
    let outcome = open("one\ntwo\nthree\nfour old\nfive\n", "e5f6a7b8");

    // Assert
    assert_eq!((outcome, active_comparison(&fixture)), (Ok(()), Ok(comparison.clone())));
    assert_eq!(side(&fixture, &comparison, ComparedSide::Left).map(|(text, ..)| text), Ok("one\ntwo\nthree\nfour old\nfive\n".to_owned()));
    assert_eq!([ComparedSide::Left, ComparedSide::Right].map(|each| difference_count(&fixture, &comparison, each)), [Some(1); 2]);
    assert_eq!(fixture.context.read(|app| comparison.read(app).name(ComparedSide::Left)), "Sample.cs (e5f6a7b8)");
    assert_eq!(before, (ComparedSide::Left, 5));
    assert_eq!(fixture.context.read(|app| fixture.documents.read(app).documents().len()), 1);
}

/// Covers COMPARE-051: when a new left text has the difference that was left, the caret goes on to the next one, also from a removed line, and to the last one
/// when none comes after. A caret that was moved in the meantime stays.
#[test]
fn leave_difference_when_a_new_left_text_comes_should_go_on_to_the_next_difference() {
    let without = |from: &str, to: &str| EARLIER_WITH_THREE.replace(from, to);
    let cases = [
        ("a removed line", "1", 3, without("gone\n", ""), false, (ComparedSide::Left, 5)),
        ("the last one", "2", 4, without("five old", "five new"), false, (ComparedSide::Left, 4)),
        ("the caret was moved", "0", 1, without("two old", "two new"), true, (ComparedSide::Right, 5)),
    ];
    for (case, index, line, earlier, is_moved, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (file, comparison) = compare(&fixture, EARLIER_WITH_THREE, NOW_WITH_THREE).expect("the comparison opens");
        fixture.run("comparison.go-to-difference", &[("index", index)]);

        // Act
        fixture.context.update(|app| comparison.update(app, |view, context| view.leave_difference(LineIndex::new(line), context)));
        if is_moved {
            fixture.run("comparison.go-to-difference", &[("index", "2")]);
        }
        fixture.context.update(|app| comparison.update(app, |view, context| view.take_earlier_version(comparison_of(file, &earlier), context)));
        fixture.wait_for_structure();

        // Assert
        assert_eq!(difference_count(&fixture, &comparison, ComparedSide::Right), Some(2), "{case}");
        assert_eq!(place(&fixture, &comparison), expected, "{case}");
    }
}
/// Covers COMPARE-063: a text that cannot be read says why, the other one stays readable, and reading it again shows it once it can be read.
#[test]
fn read_again_when_the_right_text_can_be_read_now_should_compare_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "").expect("the file can be written");
    fs::remove_file(&file).expect("the file is there");
    fixture.context.update(|app| comparison_of(file.clone(), EARLIER).open(app)).expect("the comparison opens");
    fixture.wait_for_structure();
    let comparison = active_comparison(&fixture).expect("the comparison is active");
    let mut window = fixture.open_window();
    let said = |of: &EditorFixture| of.context.read(|app| (comparison.read(app).failure(app), comparison.read(app).counts_text(app)));
    let failed = said(&fixture);
    let is_link_drawn = window.debug_bounds("comparison.read-again-button").is_some();
    fs::write(&file, NOW).expect("the file can be written");

    // Act
    let outcome = fixture.run("comparison.read-again", &[]);

    // Assert
    fixture.wait_for_structure();
    assert!(failed.0.is_some_and(|reason| reason.contains("Sample.cs")) && failed.1 == "Not compared" && is_link_drawn);
    assert_eq!(side(&fixture, &comparison, ComparedSide::Left).map(|(text, ..)| text), Ok(EARLIER.to_owned()));
    assert_eq!((outcome, said(&fixture)), (CommandOutcome::Completed, (None, "2 changes".into())));
    assert!(!fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("comparison.read-again"))));
}

/// Covers COMPARE-063: the side whose text cannot be read keeps the keyboard, so that the main window does not look for a place for it again and again.
#[test]
fn open_when_the_right_text_cannot_be_read_should_keep_the_keyboard() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "").expect("the file can be written");
    fs::remove_file(&file).expect("the file is there");
    fixture.context.update(|app| comparison_of(file, EARLIER).open(app)).expect("the comparison opens");
    fixture.wait_for_structure();
    let comparison = active_comparison(&fixture).expect("the comparison is active");

    // Act
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    // Assert
    let right = fixture.context.read(|app| comparison.read(app).editor(ComparedSide::Right).focus_handle(app));
    assert!(window.debug_bounds("comparison.read-again-button").is_some(), "the way to read it again is drawn");
    assert!(window.update(|shown, _| right.is_focused(shown)), "the side has the keyboard");
}

/// Covers COMPARE-063: a text that was read is not read again, so that what was typed in it stays.
#[test]
fn read_again_when_the_text_was_read_should_keep_unsaved_changes() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    let typed = fixture.run("editor.insert-text", &[("text", "typed ")]);
    assert_eq!((typed, keyboard_side(&fixture, &comparison)), (CommandOutcome::Completed, ComparedSide::Right));
    let before = side(&fixture, &comparison, ComparedSide::Right).map(|(text, ..)| text);

    // Act
    let outcome = fixture.run("comparison.read-again", &[]);

    // Assert
    fixture.wait_for_structure();
    assert_ne!(outcome, CommandOutcome::Completed);
    assert!(before.as_ref().is_ok_and(|text| text.contains("typed ")), "{before:?}");
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(text, ..)| text), before);
}

/// Covers COMPARE-082 and COMPARE-086: with the last difference that is undone the file is written like the version at the left, before that only a character
/// outside of ASCII brings its encoding along, and Undo takes that back too.
#[test]
fn take_left_lines_when_the_versions_are_written_otherwise_should_take_over_how_the_left_one_is_written() {
    let left_encoding = TextEncoding::of_code_page(1252);
    let own = (TextEncoding::Utf8, LineEnding::CarriageReturnLineFeed);
    let cases = [
        ("the last difference", "one\ntwo\n", "one\r\nTWO\r\n", "one\ntwo\n", (left_encoding, LineEnding::LineFeed)),
        (
            "another one is left",
            "one\ncaf\u{e9}\nx\nend\n",
            "one\r\nTWO\r\nx\r\nEND\r\n",
            "one\r\ncaf\u{e9}\r\nx\r\nEND\r\n",
            (left_encoding, LineEnding::CarriageReturnLineFeed),
        ),
        ("the document has such characters", "one\ntwo\nx\nend\n", "one\r\nTWO\r\nx\r\n\u{e9}\r\n", "one\r\ntwo\r\nx\r\n\u{e9}\r\n", own),
    ];
    for (case, left, right, expected, written_as) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let (file, comparison) = compare(&fixture, right, right).expect("the comparison opens");
        let earlier_text = TextFile { text: left.to_owned(), encoding: left_encoding, line_ending: Some(LineEnding::LineFeed) }.into();
        let version = ComparisonWithFile { earlier_text, ..comparison_of(file, left) };
        fixture.context.update(|app| comparison.update(app, |view, context| view.take_earlier_version(version, context)));
        fixture.wait_for_structure();
        let told = || {
            let state = fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
            let of_document = |name: &str| state["right"][name].as_str().unwrap_or_default().to_owned();
            (of_document("encoding"), of_document("lineEnding"))
        };
        let names = |(encoding, line_ending): (TextEncoding, LineEnding)| (encoding.name().to_owned(), line_ending.name().to_owned());
        let before = told();
        let first = CommandArguments::default();
        fixture.run("edit.go-to-line", &[("line", "2")]);

        // Act
        let undone = fixture.context.update(|app| {
            comparison.update(app, |view, context| {
                let difference = view.chosen_difference(&first, "undone", context)?;
                view.take_left_lines(&difference, "Undo Change", context)
            })
        });

        // Assert
        assert_eq!(undone, Ok(()), "case: {case}");
        assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(shown, _, _)| shown).as_deref(), Ok(expected), "case: {case}");
        assert_eq!((before.clone(), told()), (names(own), names(written_as)), "case: {case}");

        // Act
        fixture.run("edit.undo", &[]);

        // Assert
        assert_eq!(told(), before, "case: {case}");
    }
}

/// Covers COMPARE-086, COMPARE-101 and COMPARE-103: while the texts are compared again no version is told, and a difference is not taken by its number, but the
/// one with the caret is.
#[test]
fn chosen_difference_when_the_texts_are_being_compared_again_should_take_none_by_its_number() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "one\ntwo old\n", "one\ntwo new\n").expect("the comparison opens");
    let versions = || {
        let state = fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
        ["left", "right"].map(|side| state[side]["snapshotVersion"].as_u64())
    };
    fixture.run("edit.go-to-line", &[("line", "2")]);
    let typing = CommandArguments::default().with("text", "x");
    fixture.context.update(|app| CommandDispatcher::run(CommandId::new("editor.insert-text"), &typing, app));
    let told = versions();
    let right_version = side_version(&fixture, &comparison);
    let named = CommandArguments::default().with("index", "0").with("rightVersion", right_version);

    // Act
    let outcomes = [&named, &CommandArguments::default()]
        .map(|arguments| fixture.context.read(|app| comparison.read(app).chosen_difference(arguments, "undone", app)).map(|chosen| chosen.index));

    // Assert
    let refusal = "The texts are being compared again. Nothing was undone. Read the differences once that is done.";
    assert_eq!(told, [None; 2]);
    assert_eq!(outcomes, [Err(refusal.to_owned()), Ok(0)]);
    fixture.wait_for_structure();
    assert!(versions().iter().all(Option::is_some), "the versions are told again");
}

/// Returns the version of the text at the right of `comparison`, as an argument.
fn side_version(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> String {
    fixture.context.read(|app| {
        let model = comparison.read(app).editor(ComparedSide::Right).read(app).model();
        model.map_or_else(String::new, |text| text.version().get().to_string())
    })
}

/// Covers COMPARE-111: what a comparison knows of its texts grows with them, and freeing it is not waited for when the next one takes its preview tab.
#[test]
fn open_when_it_takes_the_tab_of_another_comparison_should_free_that_in_the_background() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = Arc::new(FakeClassifier::default());
    fixture.classify_csharp_with(&classifier);
    // The text of each editor holds the provider, which tells whether the text is still there.
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    fixture.register_editing(|path| path.extension().is_some_and(|extension| extension == "cs"), Some(Arc::clone(&provider)), None);
    let file = fixture.open("Sample.cs", NOW).expect("the file opens");
    fixture.context.update(|app| comparison_of(file.clone(), EARLIER).open(app)).expect("the comparison opens");
    fixture.wait_for_structure();
    let (classifiers, holders) = (classifier.kept_document_count(), Arc::strong_count(&provider));
    let next = ComparisonWithFile { earlier_version: "b2c3d4e5".into(), ..comparison_of(file, EARLIER) };

    // Act
    fixture.context.update(|app| next.open(app)).expect("the next comparison opens");

    // Assert
    let (classifiers_at_once, holders_at_once) = (classifier.kept_document_count(), Arc::strong_count(&provider));
    fixture.wait_for_structure();
    assert_eq!((classifier.kept_document_count(), Arc::strong_count(&provider)), (classifiers, holders), "the first comparison is not freed");
    assert!(classifiers_at_once > classifiers, "the syntax of the first comparison was freed before the next one was drawn");
    assert!(holders_at_once > holders, "the texts of the first comparison were freed before the next one was drawn");
}

/// Covers COMPARE-111 for a document by itself, which is freed as the texts of a comparison are.
#[test]
fn open_when_the_document_is_closed_should_free_it_in_the_background() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = Arc::new(FakeClassifier::default());
    fixture.classify_csharp_with(&classifier);
    let path = fixture.open("Sample.cs", NOW).expect("the file opens").to_string_lossy().into_owned();
    let arguments = CommandArguments::default().with("path", path);

    // Act
    let outcome = fixture.context.update(|app| CommandDispatcher::run(CommandId::new("window.close-document"), &arguments, app));

    // Assert
    let at_once = classifier.kept_document_count();
    fixture.context.run_until_parked();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((at_once, classifier.kept_document_count()), (1, 0));
}
