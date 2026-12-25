//! Integration tests for what features put on the text of [`rustide_output_window::OutputWindow`]: marks, and the area that a search is limited to
//! (QUICKFIND-014, QUICKFIND-036, QUICKFIND-038).

use gpui::px;
use rustide_user_interface::ScrollPlace;

use crate::{
    output_window_shell::{SCROLL_BAR, TEXT_AREA, numbered, plain},
    surface_shell::{MARK, SurfaceShell, mark_fill, mark_scroll_bar},
};

/// Covers QUICKFIND-036: a mark lies behind exactly its letters, an empty one is a thin line, and marks that are taken away are not drawn any more.
#[test]
fn set_marks_when_given_ranges_should_draw_them_behind_their_letters() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines([plain("alpha beta"), plain("gamma")]).expect("the shell can be set up");
    let (beta, empty) = (shell.part_of_line(0, 6..10), shell.part_of_line(1, 2..2));
    let (start, end, row) = (shell.shell.point_in((0, 6)), shell.shell.point_in((0, 10)), shell.shell.row(1).expect("the line is drawn"));

    // Act
    shell.mark([beta, empty]);
    let painted = shell.painted(mark_fill);
    shell.update(|surface, app| surface.set_marks(&MARK, None, app));

    // Assert
    let [word, line] = painted.as_slice() else { panic!("not two marks are painted: {painted:?}") };
    assert!(word.contains(&start) && !word.contains(&end), "{word:?} is not from {start:?} to {end:?}");
    assert!(line.size.width > px(0.0) && line.size.width < word.size.width / 4.0, "the empty mark is {line:?}");
    assert!(line.center().y > row.top() && line.center().y < row.bottom(), "the empty mark is in another line: {line:?}");
    assert_eq!((shell.painted(mark_fill), shell.painted(mark_scroll_bar)), (vec![], vec![]));
}

/// Covers QUICKFIND-036: marks stay with their lines while others arrive, also in the scroll bar, where all have their place and not only those in view.
#[test]
fn set_marks_when_lines_arrive_should_keep_them_at_their_lines() {
    // Arrange
    let (mut shell, output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
    let bar = shell.shell.bounds(SCROLL_BAR);
    shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(100.0, 0.0), app));
    shell.mark([shell.line(102), shell.line(400)]);
    let (behind_text, in_bar) = (shell.painted(mark_fill), shell.painted(mark_scroll_bar));

    // Act
    output.append(numbered(500));
    shell.shell.settle();

    // Assert
    let row = shell.shell.row(102).expect("the line is in view");
    assert!(behind_text.len() == 1 && behind_text.iter().all(|mark| row.contains(&mark.center())), "{behind_text:?} is not in {row:?}");
    assert_eq!(shell.painted(mark_fill), behind_text);
    let in_bar_now = shell.painted(mark_scroll_bar);
    assert!(in_bar.len() == 2 && in_bar.iter().all(|mark| bar.contains(&mark.center())), "{in_bar:?} are not in {bar:?}");
    assert!(in_bar_now.len() == 2 && in_bar_now.iter().zip(&in_bar).all(|(now, before)| now.top() < before.top()), "{in_bar:?} became {in_bar_now:?}");
}

/// Covers QUICKFIND-034, QUICKFIND-036 and QUICKFIND-038: the area that a search is limited to has a piece in each of its lines, from its first letter to its
/// last, and its left border is out of view when it goes on there.
#[test]
fn set_searched_area_when_given_a_range_should_draw_a_piece_in_each_line() {
    for (column, is_cut) in [(0.0, false), (20.0, true)] {
        // Arrange
        let (mut shell, _output) = SurfaceShell::with_lines((0..4).map(|_| plain(&"x".repeat(1_000)))).expect("the shell can be set up");
        shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(0.0, column), app));
        let (start, end) = (shell.part_of_line(1, 10..10).start, shell.part_of_line(2, 30..30).start);
        let area = SurfaceShell::marks([start..end], shell.version());

        // Act
        shell.update(|surface, app| surface.set_searched_area(Some(area), app));
        let painted = shell.painted(|colors| colors.searched_area);
        shell.update(|surface, app| surface.set_searched_area(None, app));

        // Assert
        let rows = [1, 2].map(|line| shell.shell.row(line).expect("the line is drawn"));
        // What is cut off at the right edge ends at a whole pixel of the screen.
        let text = shell.shell.bounds(TEXT_AREA).dilate(px(1.0));
        let [first, second] = painted.as_slice() else { panic!("not two pieces are painted: {painted:?}") };
        assert!(rows[0].contains(&first.center()) && rows[1].contains(&second.center()), "{painted:?} are not in {rows:?}");
        assert!(first.right() > second.right(), "the area ends in its last line: {painted:?}");
        assert!(first.is_contained_within(&text) && second.is_contained_within(&text), "{painted:?} are not in {text:?}");
        assert_eq!(first.left() > second.left(), !is_cut, "column {column}: {painted:?}");
        assert_eq!(shell.painted(|colors| colors.searched_area), vec![]);
    }
}
