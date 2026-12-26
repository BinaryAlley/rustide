//! Integration tests for the tab that shows an earlier version of a file beside the file itself (COMPARE-010 to COMPARE-015, COMPARE-030 to COMPARE-050).

use std::{fs, path::PathBuf};

use gpui::Entity;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry};
use rustide_workspace::TextFile;

use crate::editor_fixture::EditorFixture;

/// The earlier text: its third line was removed since, and a word of its fifth line changed.
const EARLIER: &str = "one\ntwo\ngone\nthree\nfour old\nfive\n";

/// The text of the file.
const NOW: &str = "one\ntwo\nthree\nfour new\nfive\n";

/// Returns the comparison of `earlier` with the file at `file`.
fn comparison_of(file: PathBuf, earlier: &str) -> ComparisonWithFile {
    ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None },
        version: "Working tree".into(),
    }
}

/// Writes `now` into a file, opens the comparison of `earlier` with it and lets the differences be found. Returns the file and the tab.
///
/// # Errors
///
/// Returns why there is no such tab.
fn compare(fixture: &EditorFixture, earlier: &str, now: &str) -> Result<(PathBuf, Entity<ComparisonDocument>), String> {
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
fn side(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide) -> Result<(String, usize, f32), String> {
    fixture.context.read(|app| {
        let model = comparison.read(app).editor(side).read(app).model().ok_or("the text is not there")?;
        let display = model.outlining().display_map();
        let last_row = display.row_of_line(model.snapshot().last_line());
        Ok((model.snapshot().to_text(), model.caret_line().get().saturating_add(1), display.offset_of_row(last_row, 0.0)))
    })
}

/// Returns which side has the keyboard.
fn keyboard_side(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> ComparedSide {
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
/// star. The changed document has a tab of its own, so that nothing of it is lost, and the comparison stays the active one.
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
    let document = fixture.context.read(|app| fixture.documents.read(app).find(&file).cloned()).expect("the document has a tab");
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

/// Covers COMPARE-049: when the document's own tab closes and its changes are given up, the comparison goes on with the text of the file.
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

/// Covers COMPARE-070 for agents: until reading comparisons is made safe for them, an agent opens none, does nothing in one and reads no text of it.
#[test]
fn open_when_an_agent_asks_should_refuse() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", NOW).expect("the file can be written");

    // Act
    let refused =
        fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| comparison_of(file, EARLIER).open(agent_app)));

    // Assert
    assert!(refused.expect_err("an agent opens none").contains("not available to agents yet"));
    assert_eq!(fixture.context.read(|app| fixture.documents.read(app).documents().len()), 0);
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
