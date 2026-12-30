//! Behavior tests for what is drawn over the colored lines of a comparison (COMPARE-034).

use std::ops::Range;

use rustide_editor::TextMarks;
use rustide_editor_view::ComparisonWithFile;
use rustide_text::{ByteOffset, TextEncoding};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{TextMarkKind, TextSurfaceHandle, active_document, to_color};
use rustide_workspace::TextFile;

use crate::text_surface_shell::SurfaceShell;

/// The text of the file, whose second line is added.
const NOW: &str = "one\nadded word\nthree\n";

/// Where "word" is in it.
const WORD: Range<usize> = 10..14;

/// A mark over the text, as the results of a search have one.
static MARK: TextMarkKind =
    TextMarkKind { id: "test.found", order: 11, fill: found_fill, border: None, scroll_bar: None, text: None, margin_icon: None, line_bar: None };

/// Returns the color of [`MARK`].
fn found_fill(_: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x12, 0x34, 0x56)
}

/// Returns the fill of an added line.
fn added_fill(colors: &ThemeColors) -> ThemeColor {
    colors.comparison_added_line
}

/// Returns the fill of a selection.
fn selection_fill(colors: &ThemeColors) -> ThemeColor {
    colors.selection_fill
}

/// Shows the comparison of [`NOW`] with a version without the added line, with the caret in that line.
///
/// # Errors
///
/// Returns why there is none.
fn compared() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Sample.txt", NOW)?;
    let file = shell.fixture.context.read(|app| active_document(app).map(|entry| entry.path().to_path_buf())).ok_or("no file is open")?;
    let comparison = ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: "one\nthree\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    shell.fixture.context.update(|app| comparison.open(app))?;
    shell.fixture.wait_for_structure();
    shell.run("comparison.go-to-difference", &[("index", "0")]);
    shell.surface = right_text(&shell).ok_or("the comparison has no text at the right")?;
    Ok(shell)
}

/// Returns the text at the right of the active comparison.
fn right_text(shell: &SurfaceShell) -> Option<TextSurfaceHandle> {
    shell.fixture.context.read(|app| Some(active_document(app)?.text_parts(app).into_iter().find(|part| part.name == "right")?.surface))
}

/// Returns how many boxes with the border of the caret's line are drawn.
fn caret_frames(shell: &mut SurfaceShell) -> usize {
    let wanted = to_color(Theme::dark().colors.caret_line_border);
    let quads = shell.window.update(|drawn, _| drawn.painted_quads());
    quads.iter().filter(|quad| quad.border_color == wanted || quad.background.as_solid() == Some(wanted)).count()
}

/// Covers COMPARE-034: the caret's line has its frame and keeps the fill of the difference, over which the results of a search are drawn.
#[test]
fn draw_when_the_caret_is_in_an_added_line_should_keep_its_fill_below_the_frame_and_the_marks() {
    // Arrange
    let mut shell = compared().expect("the comparison opens");
    let fill_without = shell.painted(added_fill).len();

    // Act
    shell.update(|surface, app| {
        let version = surface.text_snapshot(app).expect("the text is there").version();
        let place = ByteOffset::new(WORD.start)..ByteOffset::new(WORD.end);
        surface.set_marks(&MARK, Some(TextMarks::new([place].into(), version).expect("one place is in order")), app);
    });

    // Assert
    let (fill, mark) = (shell.place_in_painting(added_fill), shell.place_in_painting(found_fill));
    assert!(fill_without > 0, "the added line is filled while the caret is in it");
    assert_eq!(shell.painted(added_fill).len(), fill_without);
    assert!(fill.is_some() && fill < mark, "the fill is at {fill:?} and the mark at {mark:?}");
    assert!(caret_frames(&mut shell) > 0, "the caret's line has its frame");
}

/// Covers COMPARE-034: a selection is drawn over the fill of a difference.
#[test]
fn draw_when_text_of_an_added_line_is_selected_should_have_the_selection_over_the_fill() {
    // Arrange
    let mut shell = compared().expect("the comparison opens");
    let without = shell.place_in_painting(selection_fill);

    // Act
    shell.run("edit.select-all", &[]);

    // Assert
    let (fill, selection) = (shell.place_in_painting(added_fill), shell.place_in_painting(selection_fill));
    assert_eq!(without, None);
    assert!(fill.is_some() && fill < selection, "the fill is at {fill:?} and the selection at {selection:?}");
}
