//! Integration tests for the overview margin of a comparison (COMPARE-092, COMPARE-093, COMPARE-101, OPTEDITOR-002).

use std::{fs, ops::Range};

use gpui::{Bounds, Entity, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{StateRegistry, to_color};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare, compare_three, open_main_window, place},
    editor_fixture::EditorFixture,
};

/// The setting of the margin.
const SHOW_OVERVIEW_MARGIN: &str = "comparison.show-overview-margin";

/// Returns what the state of the active comparison says of the margin.
fn told(fixture: &EditorFixture) -> Value {
    let state = fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default();
    state.get("showsOverviewMargin").cloned().unwrap_or_default()
}

/// Returns where the margin is drawn, if it is.
fn margin(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    window.run_until_parked();
    window.debug_bounds("comparison-overview")
}

/// Returns what is painted in the margin in `color`, from the top to the bottom, in pixels of the window.
fn painted(window: &mut VisualTestContext, color: fn(&ThemeColors) -> ThemeColor) -> Vec<Range<f32>> {
    let Some(margin) = margin(window) else { return Vec::new() };
    let wanted = to_color(color(&Theme::dark().colors));
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let area = margin.scale(scale_factor);
    let of_color = quads.iter().filter(|quad| quad.background.as_solid() == Some(wanted) && area.contains(&quad.bounds.center()));
    let mut places: Vec<_> = of_color.map(|quad| quad.bounds.top().as_f32() / scale_factor..quad.bounds.bottom().as_f32() / scale_factor).collect();
    places.sort_by(|first, second| first.start.total_cmp(&second.start));
    places
}

/// Returns how many marks the left and the right column have.
fn mark_counts(window: &mut VisualTestContext) -> [usize; 2] {
    [painted(window, |colors| colors.comparison_overview_removed_mark).len(), painted(window, |colors| colors.comparison_overview_added_mark).len()]
}

/// Returns the place in the column of `side` that is `share` of its height down, if the margin is drawn.
fn place_in(window: &mut VisualTestContext, side: ComparedSide, share: f32) -> Option<Point<Pixels>> {
    let margin = margin(window)?;
    let column = painted(window, |colors| colors.comparison_overview_column).into_iter().next()?;
    let x = match side {
        ComparedSide::Left => 0.25,
        ComparedSide::Right => 0.75,
    };
    Some(point(margin.left() + margin.size.width * x, px((column.end - column.start).mul_add(share, column.start))))
}

/// Returns how far down each text is scrolled, the left one first, in rows.
fn scrolled(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> [f32; 2] {
    fixture.context.read(|app| comparison.read(app).scrolled(app)).map(|(top, ..)| top)
}

/// Returns the 0-based lines on `side` around which the frame is, which are none while the texts are not open.
fn framed(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide) -> Range<usize> {
    let lines = fixture.context.read(|app| comparison.read(app).overview_lines_in_view(side, app));
    lines.map_or(0..0, |shown| shown.start.get()..shown.end.get())
}

/// Moves the pointer to `to` with the button `held`.
fn move_to(window: &mut VisualTestContext, to: Point<Pixels>, held: Option<MouseButton>) {
    window.simulate_mouse_move(to, held, Modifiers::none());
    window.run_until_parked();
}

/// Returns `count` lines that all differ from each other.
fn numbered(count: usize) -> String {
    (0..count).map(|number| format!("line {number}\n")).collect::<Vec<_>>().concat()
}

/// Returns a text of 400 lines and an earlier one in which line 200 was another and 20 more lines stood above it.
fn long_texts() -> (String, String) {
    let now = numbered(400);
    let earlier = now.replace("line 199\n", "line old\n").replace("line 100\n", &format!("line 100\n{}", "gone\n".repeat(20)));
    (earlier, now)
}

/// Opens the comparison of [`long_texts`] in a window.
fn open_long(fixture: &mut EditorFixture) -> Result<(Entity<ComparisonDocument>, VisualTestContext), String> {
    let (earlier, now) = long_texts();
    let comparison = compare(fixture, &earlier, &now)?.1;
    let window = open_main_window(fixture, &comparison)?;
    Ok((comparison, window))
}

/// Covers COMPARE-092, COMPARE-093, COMPARE-101 and OPTEDITOR-002: the margin is there at first, right of the right text, and goes and comes at once with the
/// setting.
#[test]
fn show_overview_margin_when_changed_should_be_followed_by_the_open_comparison() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let first = margin(&mut window).expect("the margin is there at first");
    let text = |shown: &mut VisualTestContext| shown.debug_bounds("comparison-text-right").expect("the right text is drawn");
    let (beside, told_first, marks) = (text(&mut window), told(&fixture), mark_counts(&mut window));

    // Act
    fixture.choose_setting(SHOW_OVERVIEW_MARGIN, json!(false));
    let without = (margin(&mut window), told(&fixture));
    let alone = text(&mut window);
    fixture.choose_setting(SHOW_OVERVIEW_MARGIN, json!(true));

    // Assert
    assert!(fixture.setting_names().contains(&SHOW_OVERVIEW_MARGIN));
    assert!(first.left() >= beside.right() && first.top() <= beside.top(), "{first:?} {beside:?}");
    assert_eq!((told_first, without), (json!(true), (None, json!(false))));
    assert!(alone.right() > beside.right(), "the text has the room");
    assert_eq!((margin(&mut window), mark_counts(&mut window)), (Some(first), marks));
}

/// Covers COMPARE-092 and COMPARE-004: a changed line has a mark in both columns, a removed one at the left only, and a line whose ends alone differ has none.
#[test]
fn open_when_lines_differ_should_mark_them_in_the_columns_of_their_texts() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare(&fixture, "one\ntwo old\nthree\ngone\nfour\n  five\n", "one\ntwo new\nthree\nfour\nfive\n").expect("the comparison opens").1;

    // Act
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    // Assert
    assert_eq!(mark_counts(&mut window), [2, 1]);
    let columns = painted(&mut window, |colors| colors.comparison_overview_column);
    assert_eq!(columns.len(), 2);
    let column = columns.first().expect("there are two").clone();
    let left = painted(&mut window, |colors| colors.comparison_overview_removed_mark);
    assert!(left.iter().all(|mark| mark.start >= column.start && mark.end <= column.end), "{left:?} in {column:?}");
    fixture.choose_setting("comparison.ignore-trim-whitespace", json!(false));
    fixture.wait_for_structure();
    assert_eq!(mark_counts(&mut window), [3, 2]);
}

/// Covers COMPARE-092: the margin has both columns in every mode, right of the text that is shown.
#[test]
fn set_view_mode_when_given_a_mode_should_keep_both_columns() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let beside = (margin(&mut window), mark_counts(&mut window));

    for (mode, selector) in [("inline", "comparison-text-right"), ("leftOnly", "comparison-text-left"), ("rightOnly", "comparison-text-right")] {
        // Act
        let outcome = fixture.run("comparison.set-view-mode", &[("mode", mode)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!((margin(&mut window), mark_counts(&mut window)), beside, "{mode}");
        let text = window.debug_bounds(selector).expect("the text is drawn");
        assert!(beside.0.is_some_and(|drawn| drawn.left() >= text.right()), "{mode}");
        let whole = [ComparedSide::Left, ComparedSide::Right].map(|side| framed(&fixture, &comparison, side));
        assert_eq!(whole, [0..8, 0..7], "both texts are in view as a whole in {mode}");
    }
    assert_eq!(beside.1, [3, 2]);
}

/// Covers COMPARE-092 and COMPARE-050: what is typed gets its mark when the differences were found anew.
#[test]
fn typing_when_an_equal_line_is_changed_should_mark_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let earlier = numbered(20);
    let comparison = compare(&fixture, &earlier, &earlier.replace("line 3\n", "line new\n")).expect("the comparison opens").1;
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let before = mark_counts(&mut window);
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "15")]), CommandOutcome::Completed);

    // Act
    let outcome = fixture.run("editor.insert-text", &[("text", "typed ")]);

    // Assert
    fixture.wait_for_structure();
    assert_eq!((outcome, before, mark_counts(&mut window)), (CommandOutcome::Completed, [1, 1], [2, 2]));
}

/// Covers COMPARE-092: a click brings the line there to a quarter of the view on both sides, and leaves the caret.
#[test]
fn press_when_a_place_in_a_column_is_clicked_should_scroll_both_texts_to_its_line() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");
    let caret = place(&fixture, &comparison);

    for (side, line_count) in [(ComparedSide::Left, 421), (ComparedSide::Right, 401)] {
        // Act
        let pressed = place_in(&mut window, side, 0.5).expect("the margin is drawn");
        window.simulate_click(pressed, Modifiers::none());
        window.run_until_parked();

        // Assert
        let [left, right] = scrolled(&fixture, &comparison);
        assert!((left - right).abs() < f32::EPSILON, "both are at the same rows: {left}, {right}");
        let lines = framed(&fixture, &comparison, side);
        let (clicked, height) = (line_count / 2, lines.len());
        assert!(lines.contains(&clicked), "{side:?}: {lines:?}");
        assert!((height / 8..height / 2).contains(&(clicked - lines.start)), "{side:?}: line {clicked} is a quarter down in {lines:?}");
    }
    assert_eq!(place(&fixture, &comparison), caret);
}

/// Covers COMPARE-092: a drag goes on outside the margin and the window, up to the first and the last line, and ends with the button.
#[test]
fn drag_when_the_pointer_leaves_the_window_should_stop_at_the_ends_of_the_text() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");
    let middle = place_in(&mut window, ComparedSide::Right, 0.5).expect("the margin is drawn");
    let held = Some(MouseButton::Left);
    let before = framed(&fixture, &comparison, ComparedSide::Right);

    // Act
    window.simulate_mouse_down(middle, MouseButton::Left, Modifiers::none());
    let below = {
        move_to(&mut window, point(px(-300.0), px(5_000.0)), held);
        framed(&fixture, &comparison, ComparedSide::Right)
    };
    let above = {
        move_to(&mut window, point(px(9_000.0), px(-200.0)), held);
        framed(&fixture, &comparison, ComparedSide::Right)
    };
    window.simulate_mouse_up(point(px(9_000.0), px(-200.0)), MouseButton::Left, Modifiers::none());
    move_to(&mut window, middle, None);
    let released = framed(&fixture, &comparison, ComparedSide::Right);

    // Assert
    assert!(below.end == 401 && below.start > before.start, "{before:?} {below:?}");
    assert_eq!((above.start, &released), (0, &above));
}

/// Covers COMPARE-092: when the button was released where the window did not hear of it, the next move ends the drag.
#[test]
fn drag_when_the_button_is_not_held_any_more_should_end() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");
    let (middle, low) = (
        place_in(&mut window, ComparedSide::Right, 0.5).expect("the margin is drawn"),
        place_in(&mut window, ComparedSide::Right, 0.9).expect("the margin is drawn"),
    );
    window.simulate_mouse_down(middle, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let pressed = scrolled(&fixture, &comparison);

    // Act
    window.simulate_mouse_move(low, None, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(low, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(scrolled(&fixture, &comparison), pressed);
}

/// Covers COMPARE-092 and COMPARE-043: while each side scrolls by itself, a click scrolls the text in whose column it is.
#[test]
fn press_when_each_side_scrolls_by_itself_should_scroll_the_text_of_the_column() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");
    assert_eq!(fixture.run("comparison.toggle-synchronized-views", &[]), CommandOutcome::Completed);
    let [left_before, right_before] = scrolled(&fixture, &comparison);
    let pressed = place_in(&mut window, ComparedSide::Left, 0.8).expect("the margin is drawn");

    // Act
    window.simulate_click(pressed, Modifiers::none());
    window.run_until_parked();

    // Assert
    let [left, right] = scrolled(&fixture, &comparison);
    assert!(left > left_before && (right - right_before).abs() < f32::EPSILON, "{left_before}, {right_before} to {left}, {right}");
    assert!(framed(&fixture, &comparison, ComparedSide::Left).start > framed(&fixture, &comparison, ComparedSide::Right).end);
}

/// Covers COMPARE-092: with one text alone, a click in the column of the other one goes to the line beside, and inline each column brings its line.
#[test]
fn press_when_one_editor_is_shown_should_go_to_the_line_beside() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");

    for mode in ["rightOnly", "leftOnly", "inline"] {
        assert_eq!(fixture.run("comparison.set-view-mode", &[("mode", mode)]), CommandOutcome::Completed);
        for (side, line_count) in [(ComparedSide::Left, 421), (ComparedSide::Right, 401)] {
            // Act
            let pressed = place_in(&mut window, side, 0.75).expect("the margin is drawn");
            window.simulate_click(pressed, Modifiers::none());
            window.run_until_parked();

            // Assert
            let lines = framed(&fixture, &comparison, side);
            assert!(lines.contains(&(line_count * 3 / 4)), "{mode}, {side:?}: {lines:?}");
        }
    }
}

/// Covers COMPARE-092: scrolling moves only the frame, which follows the lines in view of each text.
#[test]
fn scrolling_when_a_text_moves_should_move_the_frame_and_no_mark() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (comparison, mut window) = open_long(&mut fixture).expect("the comparison opens");
    let frames = |of: &EditorFixture| [ComparedSide::Left, ComparedSide::Right].map(|side| framed(of, &comparison, side));
    let marks = |shown: &mut VisualTestContext| {
        (painted(shown, |colors| colors.comparison_overview_removed_mark), painted(shown, |colors| colors.comparison_overview_added_mark))
    };
    let pressed = place_in(&mut window, ComparedSide::Right, 0.6).expect("the margin is drawn");
    let (before, marks_before) = (frames(&fixture), marks(&mut window));

    // Act
    window.simulate_click(pressed, Modifiers::none());
    window.run_until_parked();

    // Assert
    let [left, right] = frames(&fixture);
    assert_ne!([left.clone(), right.clone()], before);
    assert_eq!(left.start, right.start + 20, "below the 20 removed lines");
    assert_eq!(marks(&mut window), marks_before);
}

/// Covers COMPARE-092 and COMPARE-064: a side without a line, and texts that are shorter than the view, have the frame around the whole column.
#[test]
fn open_when_the_earlier_text_is_empty_should_mark_all_of_the_other_one() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare(&fixture, "", "one\ntwo\nthree").expect("the comparison opens").1;

    // Act
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    // Assert
    let column = painted(&mut window, |colors| colors.comparison_overview_column).into_iter().next().expect("the columns are drawn");
    let added = painted(&mut window, |colors| colors.comparison_overview_added_mark);
    assert_eq!(added, [column], "every line was added");
    assert_eq!([ComparedSide::Left, ComparedSide::Right].map(|side| framed(&fixture, &comparison, side)), [0..1, 0..3]);
}

/// Covers COMPARE-092: when the window gets lower, the columns and the marks do too.
#[test]
fn resize_when_the_window_gets_lower_should_place_the_marks_anew() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, mut window) = open_long(&mut fixture).expect("the comparison opens");
    let last_mark = |shown: &mut VisualTestContext| {
        let column = painted(shown, |colors| colors.comparison_overview_column).into_iter().next().expect("the columns are drawn");
        let mark = painted(shown, |colors| colors.comparison_overview_removed_mark).pop().expect("the changed line is marked");
        (column.end - column.start, (mark.start - column.start) / (column.end - column.start))
    };
    let (height, share) = last_mark(&mut window);

    // Act
    window.simulate_resize(size(px(1_000.0), px(400.0)));

    // Assert
    let (lower, share_then) = last_mark(&mut window);
    assert!(lower < height);
    assert!((share - share_then).abs() < 0.02, "{share} and {share_then}");
}

/// Covers COMPARE-092 and COMPARE-063: while a side has no text to show, there is no margin.
#[test]
fn open_when_a_text_cannot_be_read_should_have_no_margin() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Gone.cs", "").expect("the file can be written");
    fs::remove_file(&file).expect("the file is there");
    let comparison = ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: "one".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    let mut window = fixture.open_window();

    // Act
    let opened = fixture.context.update(|app| comparison.open(app));

    // Assert
    fixture.wait_for_structure();
    assert_eq!((opened, margin(&mut window), told(&fixture)), (Ok(()), None, json!(false)));
    assert!(window.debug_bounds("comparison-text-left").is_some(), "the comparison is shown");
}
