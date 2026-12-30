//! Integration tests for what features put on the text editor as a text surface: marks behind the text and in the scroll bar, and a box over the corner
//! (QUICKFIND-001, QUICKFIND-007, QUICKFIND-008, QUICKFIND-014, QUICKFIND-018). Sizes and colors are only compared with each other.

use std::{cell::Cell, ops::Range, rc::Rc, slice, time::Duration};

use gpui::{Bounds, Modifiers, Quad, ScaledPixels};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{CommandDispatcher, LineTooltip, MarkWords, TextSurfaceFocus, install_key_bindings};

use crate::text_surface_shell::{
    BOX, ColorOf, LOWER, SurfaceShell, TEXT_ONLY, UPPER, WITH_BAR, WITH_ICON, line_range, lower_fill, lower_scroll_bar, numbered_lines, offsets, upper_fill,
    upper_scroll_bar,
};

/// The bounds of each of `quads`.
fn bounds_of(quads: &[Quad]) -> Vec<Bounds<ScaledPixels>> {
    quads.iter().map(|quad| quad.bounds).collect()
}

/// Covers QUICKFIND-014: each mark is as wide as its text and stands where it is, and goes away when the feature takes the marks back.
#[test]
fn set_marks_when_places_are_in_view_should_paint_one_behind_each() {
    // Arrange
    let mut shell = SurfaceShell::new("Marks.txt", "cart cart\n\ncartcart\n").expect("the document opens");
    let before = shell.painted(lower_fill).len();

    // Act
    shell.mark(&LOWER, &[0..4, 5..9, 11..19]);

    // Assert
    let painted = bounds_of(&shell.painted(lower_fill));
    assert_eq!((before, painted.len()), (0, 3), "{painted:?}");
    let [first, second, long] = [painted[0], painted[1], painted[2]];
    assert!(first.right() < second.left() && first.top() == second.top(), "{painted:?}");
    assert!(long.left() == first.left() && long.top() > first.bottom(), "{painted:?}");
    assert!(first.size.width == second.size.width && long.size.width > first.size.width, "{painted:?}");
    shell.update(|surface, app| surface.set_marks(&LOWER, None, app));
    assert!(shell.painted(lower_fill).is_empty() && shell.painted(lower_scroll_bar).is_empty());
}

/// Covers the edge cases of specs/search/quick-find.md: an empty mark is a thin line, and one over several lines is on each of them.
#[test]
fn set_marks_when_one_is_empty_or_goes_over_lines_should_paint_it_all_the_same() {
    // Arrange
    let mut shell = SurfaceShell::new("Marks.txt", "cart\none\ntwo\nthree\n").expect("the document opens");

    // Act
    shell.mark(&LOWER, &[0..1, 2..2]);
    let with_an_empty_one = bounds_of(&shell.painted(lower_fill));
    shell.mark(&LOWER, slice::from_ref(&(7..15)));
    let over_lines = bounds_of(&shell.painted(lower_fill));

    // Assert
    assert_eq!(with_an_empty_one.len(), 2, "{with_an_empty_one:?}");
    let [letter, line] = [with_an_empty_one[0], with_an_empty_one[1]];
    assert!(line.size.width.as_f32() > 0.0 && line.size.width < letter.size.width, "{with_an_empty_one:?}");
    let mut tops: Vec<f32> = over_lines.iter().map(|bounds| bounds.top().as_f32()).collect();
    tops.dedup();
    assert_eq!(tops.len(), 3, "{over_lines:?}");
}

/// Covers QUICKFIND-018 and AGENTS.md rule 25: after an edit the marks are where their text is, without the feature doing anything.
#[test]
fn set_marks_when_the_text_is_edited_should_move_them_with_it() {
    // Arrange
    let mut shell = SurfaceShell::new("Marks.txt", "cart cart\n").expect("the document opens");
    shell.mark(&LOWER, &[0..4, 5..9]);
    let before = bounds_of(&shell.painted(lower_fill));

    // Act
    shell.run("editor.set-selection", &[("anchor", "4")]);
    shell.run("editor.insert-text", &[("text", "---")]);
    let moved = bounds_of(&shell.painted(lower_fill));
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "4")]);
    shell.run("edit.delete", &[]);
    let after_deleting = bounds_of(&shell.painted(lower_fill));

    // Assert
    assert_eq!((before.len(), moved.len(), after_deleting.len()), (2, 2, 1));
    assert_eq!(moved[0], before[0], "text put in right behind a mark is outside it");
    assert!(moved[1].left() > before[1].left() && moved[1].size == before[1].size, "{before:?}, {moved:?}");
}

/// Covers AGENTS.md rule 25: marks of a version that the text does not know are not drawn anywhere.
#[test]
fn set_marks_when_the_text_does_not_know_their_version_should_paint_none() {
    // Arrange
    let mut other = SurfaceShell::new("Other.txt", "cart").expect("the document opens");
    for _ in 0..3 {
        other.run("editor.insert-text", &[("text", "x")]);
    }
    let marks = other.marks(slice::from_ref(&(0..4)));
    let mut shell = SurfaceShell::new("Marks.txt", "cart cart\n").expect("the document opens");

    // Act
    shell.update(|surface, app| surface.set_marks(&LOWER, Some(marks), app));

    // Assert
    assert!(shell.painted(lower_fill).is_empty() && shell.painted(lower_scroll_bar).is_empty());
}

/// Covers QUICKFIND-014: those of a higher order lie over the others, whichever came first, and all of them over the fill of the selection.
#[test]
fn set_marks_when_kinds_cover_each_other_should_paint_them_in_their_order() {
    for is_upper_first in [true, false] {
        // Arrange
        let mut shell = SurfaceShell::new("Marks.txt", "cart cart\n").expect("the document opens");
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", "4")]);

        // Act
        for kind in if is_upper_first { [&UPPER, &LOWER] } else { [&LOWER, &UPPER] } {
            shell.mark(kind, slice::from_ref(&(0..4)));
        }

        // Assert
        let order: [ColorOf; 5] = [|colors| colors.selection_fill, lower_fill, upper_fill, lower_scroll_bar, upper_scroll_bar];
        let places = order.map(|color| shell.place_in_painting(color));
        assert!(places.iter().all(Option::is_some), "the upper one was first: {is_upper_first}: {places:?}");
        let [selection, lower, upper, lower_in_bar, upper_in_bar] = places;
        assert!(selection < lower && lower < upper && lower_in_bar < upper_in_bar, "the upper one was first: {is_upper_first}: {places:?}");
    }
}

/// Covers QUICKFIND-014: the scroll bar has marks for the whole text, those far out of view too, at places in their order. A kind without a color there has
/// none.
#[test]
fn set_marks_when_places_are_out_of_view_should_show_them_in_the_scroll_bar() {
    // Arrange
    let text = numbered_lines(1_000);
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    let places = [1, 500, 1_000].map(|line| line_range(&text, line));

    // Act
    shell.mark(&LOWER, &places);
    shell.mark(&TEXT_ONLY, &places);

    // Assert
    let (in_text, in_bar) = (bounds_of(&shell.painted(lower_fill)), bounds_of(&shell.painted(lower_scroll_bar)));
    assert_eq!((in_text.len(), in_bar.len()), (1, 3), "{in_text:?}, {in_bar:?}");
    assert!(in_bar.windows(2).all(|pair| pair[0].bottom() < pair[1].top()), "{in_bar:?}");
    let gaps = [in_bar[1].top() - in_bar[0].top(), in_bar[2].top() - in_bar[1].top()].map(ScaledPixels::as_f32);
    assert!((gaps[0] - gaps[1]).abs() < gaps[0] / 10.0, "the middle one is not in the middle: {in_bar:?}");
    assert!(in_text.iter().all(|bounds| bounds.right() < in_bar[0].left()), "the bar is at the right of the text");
    assert!(shell.painted(upper_scroll_bar).is_empty());
}

/// Covers AGENTS.md rule 46 for QUICKFIND-014: what is drawn grows with the height of the window and not with the number of marks.
#[test]
fn set_marks_when_there_are_very_many_should_paint_no_more_than_the_window_is_high() {
    // Arrange
    let text = "a\n".repeat(100_000);
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    let places: Vec<Range<usize>> = (0..100_000).map(|line| line * 2..line * 2 + 1).collect();

    // Act
    shell.mark(&LOWER, &places);

    // Assert
    let height = shell.window.update(|window, _| window.viewport_size().height.scale(window.scale_factor()));
    let (in_text, in_bar) = (shell.painted(lower_fill).len(), shell.painted(lower_scroll_bar).len());
    let (first, last) = shell.lines_in_view();
    assert!(in_text > 0 && u64::try_from(in_text).is_ok_and(|count| count <= last - first + 3), "{in_text} marks in the lines {first} to {last}");
    let is_within_height = u16::try_from(in_bar).is_ok_and(|count| f32::from(count) <= height.as_f32());
    assert!(in_bar > 0 && is_within_height, "{in_bar} marks in the scroll bar of a window {height:?} high");
}

/// Covers QUICKFIND-001 and QUICKFIND-050: the box is in the upper right corner, left of the scroll bar, and the text does not move.
#[test]
fn set_corner_box_when_one_is_put_should_show_it_in_the_corner_and_leave_the_text_in_place() {
    // Arrange
    let mut shell = SurfaceShell::new("Long.txt", &numbered_lines(500)).expect("the document opens");
    shell.mark(&LOWER, slice::from_ref(&(0..4)));
    let (lines, mark) = (shell.lines_in_view(), bounds_of(&shell.painted(lower_fill)));

    // Act
    shell.put_box();

    // Assert
    let shown = shell.window.debug_bounds(BOX).expect("the box is drawn");
    let (scale_factor, middle) = shell.window.update(|window, _| (window.scale_factor(), window.viewport_size().width / 2.0));
    let in_bar = shell.painted(lower_scroll_bar)[0].bounds;
    assert!(shown.left() > middle && shown.right().scale(scale_factor) <= in_bar.left(), "{shown:?}, the mark in the scroll bar: {in_bar:?}");
    assert!(shown.top().scale(scale_factor) <= mark[0].bottom(), "{shown:?} is below the first line {mark:?}");
    assert_eq!((shell.lines_in_view(), bounds_of(&shell.painted(lower_fill))), (lines, mark));
    shell.update(|surface, app| surface.set_corner_box(None, app));
    assert_eq!(shell.window.debug_bounds(BOX), None);
}

/// Covers QUICKFIND-007: what is shown does not lie under the box.
#[test]
fn show_range_when_the_place_is_under_the_box_should_scroll_it_out_from_there() {
    // Arrange
    let text = format!("{}\n", "x".repeat(400)).repeat(300);
    let mut shell = SurfaceShell::new("Wide.txt", &text).expect("the document opens");
    shell.update(|surface, app| surface.show_range(offsets(line_range(&text, 150).start..line_range(&text, 150).start + 1), app));
    shell.put_box();
    let scale_factor = shell.window.update(|window, _| window.scale_factor());
    let mut covered_count = 0;

    for column in (0..400).step_by(10) {
        // The second line in view is at the height of the box, and some of these columns are under it.
        let line = usize::try_from(shell.lines_in_view().0).expect("the text has few lines") + 1;
        let start = line_range(&text, line).start + column;
        shell.mark(&LOWER, slice::from_ref(&(start..start + 1)));
        let covered = shell.window.debug_bounds(BOX).expect("the box is drawn").scale(scale_factor);
        covered_count += shell.painted(lower_fill).iter().filter(|quad| quad.bounds.intersects(&covered)).count();

        // Act
        shell.update(|surface, app| surface.show_range(offsets(start..start + 1), app));

        // Assert
        let painted = bounds_of(&shell.painted(lower_fill));
        assert_eq!(painted.len(), 1, "column {column} is not in view");
        assert!(!painted[0].intersects(&covered), "column {column} at {:?} is under the box at {covered:?}", painted[0]);
    }
    assert!(covered_count > 0, "no column was ever under the box, so nothing was tested");
}

/// Covers QUICKFIND-001 and QUICKFIND-008: a click on the box and keys pressed in it do not reach the text.
#[test]
fn focus_when_the_box_has_it_should_keep_the_mouse_and_the_keys_from_the_text() {
    // Arrange
    let text = numbered_lines(50);
    let mut shell = SurfaceShell::new("Short.txt", &text).expect("the document opens");
    let box_focus = shell.put_box();
    let middle = shell.window.debug_bounds(BOX).expect("the box is drawn").center();

    // Act
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::CornerBox, app));
    let is_box_focused = shell.window.update(|window, _| box_focus.is_focused(window));
    shell.window.simulate_click(middle, Modifiers::none());
    shell.window.simulate_keystrokes("right down delete");
    shell.window.simulate_input("typed");
    shell.draw();
    let in_the_box = (shell.fixture.text(), shell.fixture.selection());
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::Text, app));
    shell.window.simulate_input("typed");
    shell.draw();

    // Assert
    assert!(is_box_focused);
    assert_eq!(in_the_box, (text.clone(), (0, 0)));
    assert_eq!(shell.fixture.text(), format!("typed{text}"));
    assert!(!shell.window.update(|window, _| box_focus.is_focused(window)));
}

/// Covers QUICKFIND-004: while the box is there, a key pressed in the text can mean something for the feature, before it means what it does otherwise.
#[test]
fn set_corner_box_when_it_is_there_should_add_its_word_to_the_key_context_of_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("Short.txt", "one two").expect("the document opens");
    let count = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&count);
    let registered = shell.fixture.context.update(|app| {
        let command = Command::new(CommandId::new("test.close-box"), "Close Box").with_shortcut("Esc").with_shortcut_context("Editor && StandInBox");
        let handler = Rc::new(move |_: &_, _: &mut _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, command, Some(handler)).map(|()| install_key_bindings(app))
    });
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "3")]);
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::Text, app));
    shell.put_box();

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    let with_the_box = (count.get(), shell.fixture.selection());
    shell.update(|surface, app| surface.set_corner_box(None, app));
    shell.window.simulate_keystrokes("escape");
    shell.draw();

    // Assert
    assert!(registered.is_ok(), "{registered:?}");
    assert_eq!(with_the_box, (1, (0, 3)), "the key belongs to the feature");
    assert_eq!(count.get(), 1, "the box is gone, and its key with it");
    assert_eq!(shell.fixture.selection(), (3, 3), "the key clears the selection again");
}

/// Covers QUICKFIND-006: there is one place for a box, and it goes away with the document.
#[test]
fn set_corner_box_when_there_is_one_already_should_replace_it() {
    // Arrange
    let mut shell = SurfaceShell::new("Short.txt", "one two").expect("the document opens");
    let first = shell.put_box();
    let second = shell.put_box();

    // Act
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::CornerBox, app));

    // Assert
    let focused = shell.window.update(|window, _| [&first, &second].map(|handle| handle.is_focused(window)));
    assert_eq!(focused, [false, true]);
    shell.run("window.close-document", &[]);
    assert_eq!(shell.window.debug_bounds(BOX), None);
}

/// Covers QUICKFIND-038 and AGENTS.md rule 25: the area that a search is limited to has a rectangle in each line, below every mark, moves with its text, and
/// goes away when the feature takes it back.
#[test]
fn set_searched_area_when_lines_are_searched_should_paint_one_rectangle_in_each_below_the_marks() {
    // Arrange
    let mut shell = SurfaceShell::new("Marks.txt", "one\n\ncart two\n").expect("the document opens");
    let area = shell.marks(slice::from_ref(&(0..9)));
    let fill: ColorOf = |colors| colors.searched_area;

    // Act
    shell.update(|surface, app| surface.set_searched_area(Some(area), app));
    shell.mark(&LOWER, slice::from_ref(&(5..9)));

    // Assert
    let painted = bounds_of(&shell.painted(fill));
    assert_eq!(painted.len(), 3, "{painted:?}");
    assert!(shell.place_in_painting(fill) < shell.place_in_painting(lower_fill));
    shell.run("editor.set-selection", &[("anchor", "0")]);
    shell.run("editor.insert-text", &[("text", "\n")]);
    let moved = bounds_of(&shell.painted(fill));
    assert!(moved.len() == 3 && moved[0].top() > painted[0].top(), "{painted:?}, {moved:?}");
    shell.update(|surface, app| surface.set_searched_area(None, app));
    assert!(shell.painted(fill).is_empty());
}

/// Covers DEBUGRUN-042: the words of a mark stand in the row of the line in which the mark ends, right of all of its text and not only of the mark. They
/// change nothing about the text and how far it can be scrolled, follow an edit of their line, and go with the marks.
#[test]
fn set_mark_words_when_a_mark_ends_in_view_should_draw_them_behind_the_text_of_its_line() {
    // Arrange
    let mut shell = SurfaceShell::new("Statement.txt", "one\ntwo(\n  three); // four\nfive\n").expect("the document opens");
    let scale = shell.window.update(|window, _| window.scale_factor());
    shell.mark(&LOWER, slice::from_ref(&(11..26)));
    let whole_line = bounds_of(&shell.painted(lower_fill)).first().copied().expect("the mark is painted");
    let look = |shown: &SurfaceShell| {
        shown.read(|surface, app| {
            (surface.scroll_place(app).map(|place| (place.rows(), place.columns())), surface.text_snapshot(app).map(|text| text.version()))
        })
    };
    let before = look(&shell);

    // Act
    shell.mark(&WITH_ICON, slice::from_ref(&(4..18)));
    shell.update(|surface, app| {
        surface.set_mark_words(&WITH_ICON, Some(MarkWords { after_line: Some("late".into()), icon_tooltip: None, bar_tooltip: None }), app);
    });
    let after = look(&shell);
    let selectors = ["editor-line-note-1", "editor-line-note-2", "editor-line-note-3", "editor-line-note-4"];
    let [first, second, third, fourth] = selectors.map(|selector| shell.window.debug_bounds(selector).map(|bounds| bounds.scale(scale)));
    shell.run("editor.set-selection", &[("anchor", "26")]);
    shell.run("editor.insert-text", &[("text", " and more")]);
    shell.draw();
    let moved = shell.window.debug_bounds("editor-line-note-3").map(|bounds| bounds.scale(scale));
    shell.update(|surface, app| surface.set_marks(&WITH_ICON, None, app));
    let is_left_behind = shell.window.debug_bounds("editor-line-note-3").is_some();

    // Assert
    assert!(first.is_none() && second.is_none() && fourth.is_none(), "the words are in one row only: {first:?}, {second:?}, {fourth:?}");
    let note = third.expect("the words are in the row of the line in which the mark ends");
    assert!(note.left() > whole_line.right(), "the words are right of the text: {note:?}, {whole_line:?}");
    assert!(note.top() >= whole_line.top() && note.bottom() <= whole_line.bottom(), "the words are in the row: {note:?}, {whole_line:?}");
    assert!(moved.is_some_and(|place| place.left() > note.left()), "the words follow the end of the line: {note:?}, {moved:?}");
    assert_eq!(after, before, "the words change neither the text nor the scrolling");
    assert!(!is_left_behind);
}

/// Covers DEBUGRUN-047: the pointer over the icon of a mark shows the words that the feature gave for it, and nothing while it gave none.
#[test]
fn set_mark_words_when_the_pointer_rests_on_the_icon_should_show_the_tooltip() {
    for (case, icon_tooltip, expected) in [("with words", Some("runs next".into()), true), ("without words", None, false)] {
        // Arrange
        let mut shell = SurfaceShell::new("Statement.txt", "one\ntwo\n").expect("the document opens");
        shell.mark(&WITH_ICON, slice::from_ref(&(4..7)));
        shell.update(|surface, app| surface.set_mark_words(&WITH_ICON, Some(MarkWords { after_line: None, icon_tooltip, bar_tooltip: None }), app));
        let icon = shell.window.debug_bounds("editor-mark-icon-2").expect("the icon is drawn");

        // Act
        shell.window.simulate_mouse_move(icon.center(), None, Modifiers::default());
        shell.window.executor().advance_clock(Duration::from_secs(2));
        shell.window.run_until_parked();
        let is_shown = shell.window.debug_bounds("tooltip").is_some();

        // Assert
        assert_eq!(is_shown, expected, "case: {case}");
    }
}

/// Covers DEBUGRUN-040: a kind with an icon has it in the margin left of the line numbers, beside the line in which its mark begins and beside no other,
/// and the icon goes with the marks.
#[test]
fn set_marks_when_the_kind_has_a_margin_icon_should_draw_it_beside_the_line_in_which_the_mark_begins() {
    // Arrange
    let text = "one\ntwo(\n  three);\nfour\n";
    let mut shell = SurfaceShell::new("Statement.txt", text).expect("the document opens");
    shell.mark(&LOWER, slice::from_ref(&(4..7)));
    let fill = bounds_of(&shell.painted(lower_fill)).first().copied().expect("the mark is painted");
    let scale = shell.window.update(|window, _| window.scale_factor());

    // Act
    shell.mark(&WITH_ICON, slice::from_ref(&(4..18)));
    let selectors = ["editor-mark-icon-1", "editor-mark-icon-2", "editor-mark-icon-3", "editor-mark-icon-4"];
    let [first, second, third, fourth] = selectors.map(|selector| shell.window.debug_bounds(selector).map(|bounds| bounds.scale(scale)));
    shell.update(|surface, app| surface.set_marks(&WITH_ICON, None, app));
    let is_left_behind = shell.window.debug_bounds("editor-mark-icon-2").is_some();

    // Assert
    assert!(first.is_none() && third.is_none() && fourth.is_none(), "the icon is beside the second line only: {first:?}, {third:?}, {fourth:?}");
    let icon = second.expect("the icon is beside the line in which the mark begins");
    assert!(icon.right() < fill.left(), "the icon is left of the text: {icon:?}, {fill:?}");
    assert!(icon.top() >= fill.top() && icon.bottom() <= fill.bottom(), "the icon is in the row of its line: {icon:?}, {fill:?}");
    assert!(!is_left_behind);
}

/// Covers COVERAGE-020 and COVERAGE-021: a kind with a bar has one in the margin beside each line in which a mark begins, as high as the line, so that those of
/// lines that follow each other touch, and a small mark in the scroll bar. Behind the text it has nothing.
#[test]
fn set_marks_when_the_kind_has_a_bar_should_draw_it_beside_each_line_and_in_the_scroll_bar() {
    // Arrange
    let mut shell = SurfaceShell::new("Covered.txt", "one\ntwo\n\nfour\n").expect("the document opens");

    // Act
    shell.mark(&WITH_BAR, &[0..3, 4..7, 9..13]);

    // Assert
    let bars = bounds_of(&shell.painted(lower_fill));
    let [first, second, fourth] = bars[..] else { panic!("three lines have a bar: {bars:?}") };
    assert_eq!(first.bottom(), second.top(), "{bars:?}");
    assert!(fourth.top() > second.bottom() && first.size.width < first.size.height, "{bars:?}");
    assert!(!shell.painted(lower_scroll_bar).is_empty());
    assert!(shell.painted(upper_fill).is_empty(), "nothing is behind the text");
    shell.update(|surface, app| surface.set_marks(&WITH_BAR, None, app));
    assert!(shell.painted(lower_fill).is_empty() && shell.painted(lower_scroll_bar).is_empty());
}

/// Covers COVERAGE-022: the pointer over a bar shows the words that the feature has for that line, and there is nothing to show for a line without any.
#[test]
fn set_mark_words_when_the_pointer_rests_on_a_bar_should_show_the_tooltip_of_its_line() {
    // Arrange
    let mut shell = SurfaceShell::new("Covered.txt", "one\ntwo\n").expect("the document opens");
    shell.mark(&WITH_BAR, &[0..3, 4..7]);
    let tooltip = LineTooltip::new(|index, _| (index.get() == 1).then(|| "ran twice".into()));
    shell.update(|surface, app| surface.set_mark_words(&WITH_BAR, Some(MarkWords { bar_tooltip: Some(tooltip), ..MarkWords::default() }), app));
    let first = shell.window.debug_bounds("editor-line-bar-1");
    let second = shell.window.debug_bounds("editor-line-bar-2").expect("the second line has words");

    // Act
    shell.window.simulate_mouse_move(second.center(), None, Modifiers::default());
    shell.window.executor().advance_clock(Duration::from_secs(2));
    shell.window.run_until_parked();

    // Assert
    assert!(first.is_none(), "{first:?}");
    assert!(shell.window.debug_bounds("tooltip").is_some());
}
