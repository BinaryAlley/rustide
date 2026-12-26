//! Integration tests for [`rustide_output_window::OutputWindow`] as a [`TextSurface`], which Quick Find searches and scrolls (OUTPUT-034, QUICKFIND-036).
//!
//! [`TextSurface`]: rustide_user_interface::TextSurface

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::{AppContext as _, Focusable as _, Modifiers};
use rustide_text::{Bias, ByteOffset};
use rustide_user_interface::{LineFiles, ScrollPlace, TextSurfaceFocus, TextSurfaceHandle, ToolWindowText, TypingReceiver};
use rustide_workspace::{FilePlace, OutputEntry, OutputMessage, Severity};
use serde_json::json;

use crate::{
    output_window_shell::{OutputWindowShell, TEXT_AREA, numbered, plain},
    surface_shell::{BOX, SurfaceShell, line_of, mark_fill, put_box, settle, undrawn_output},
};

/// Covers OUTPUT-034 and QUICKFIND-036: lines that arrive are searched while the text has the focus or the box is there, and not while nobody could search.
#[test]
fn text_snapshot_when_lines_arrive_should_have_them_while_somebody_could_search() {
    for (has_focus, has_box) in [(true, false), (false, true), (true, true), (false, false)] {
        // Arrange
        let (mut shell, output) = SurfaceShell::with_lines([plain("one"), plain("two")]).expect("the shell can be set up");
        if has_box {
            shell.update(put_box);
        }
        if !has_focus {
            shell.blur();
        }

        // Act
        output.append([plain("three")]);
        shell.shell.settle();

        // Assert
        let expected = if has_focus || has_box { "one\ntwo\nthree" } else { "one\ntwo" };
        assert_eq!(shell.text().as_deref(), Some(expected), "focus: {has_focus}, box: {has_box}");
    }
}

/// Covers QUICKFIND-036: the text catches up with what was written while nobody could search it, as soon as the box is there.
#[test]
fn text_snapshot_when_the_box_comes_later_should_catch_up() {
    // Arrange
    let (mut shell, output) = SurfaceShell::with_lines([plain("one")]).expect("the shell can be set up");
    shell.blur();
    output.append([plain("two")]);
    shell.shell.settle();
    let before = (shell.text(), shell.version());

    // Act
    shell.update(put_box);

    // Assert
    assert_eq!(before.0.as_deref(), Some("one"));
    assert_eq!(shell.text().as_deref(), Some("one\ntwo"));
    assert!(shell.version() > before.1);
}

/// Covers QUICKFIND-036: showing another output searches that one, and an output that is emptied has none of its lines left. Versions only rise.
#[test]
fn text_snapshot_when_the_output_is_another_one_should_be_another_text() {
    // Arrange
    let (shell, build) = SurfaceShell::with_lines([plain("built")]).expect("the shell can be set up");
    let tests = shell.shell.register("Tests").expect("the name is new");
    tests.append([plain("tested")]);
    shell.shell.settle();
    let first = (shell.text(), shell.version());

    // Act
    shell.shell.run("output.select-source", &[("name", "Tests")]);
    shell.shell.settle();
    let second = (shell.text(), shell.version());
    shell.shell.run("output.select-source", &[("name", "Build")]);
    drop(build.clear());
    shell.shell.settle();
    let emptied = (shell.text(), shell.version());
    build.append([plain("again")]);
    shell.shell.settle();

    // Assert
    assert_eq!([&first.0, &second.0, &emptied.0].map(Option::as_deref), [Some("built"), Some("tested"), Some("")]);
    assert_eq!(shell.text().as_deref(), Some("again"));
    assert!(first.1 < second.1 && second.1 < emptied.1 && emptied.1 < shell.version());
}

/// Covers QUICKFIND-036: what was emptied, or is not shown any more, cannot be searched while nobody follows the output, and is a later text afterwards.
#[test]
fn text_snapshot_when_the_text_is_gone_and_nobody_follows_should_be_none() {
    for (name, is_emptied) in [("emptied", true), ("another output", false)] {
        // Arrange
        let (mut shell, build) = SurfaceShell::with_lines([plain("built")]).expect("the shell can be set up");
        let tests = shell.shell.register("Tests").expect("the name is new");
        tests.append([plain("tested")]);
        shell.shell.settle();
        let before = shell.version();
        shell.blur();

        // Act
        if is_emptied {
            drop(build.clear());
        } else {
            shell.shell.run("output.select-source", &[("name", "Tests")]);
        }
        shell.shell.settle();
        let gone = (shell.text(), shell.read(TextSurfaceHandle::selected_range), shell.read(TextSurfaceHandle::visible_range));
        shell.update(put_box);

        // Assert
        assert_eq!(gone, (None, None, None), "{name}");
        assert!(shell.text().is_some() && shell.version() > before, "{name}: {:?}", shell.text());
    }
}

/// Covers QUICKFIND-036: while no output is chosen there is nothing to search.
#[test]
fn text_snapshot_when_no_output_is_chosen_should_be_none() {
    // Arrange
    let shell = SurfaceShell::new(OutputWindowShell::new().expect("the shell can be set up"));

    // Act
    let text = shell.text();

    // Assert
    assert_eq!(text, None);
    assert_eq!((shell.read(TextSurfaceHandle::caret), shell.read(TextSurfaceHandle::selected_range)), (None, None));
}

/// Covers QUICKFIND-036 and AGENTS.md rule 25: an offset of an earlier version is where its text is now, and one of a version that is not there yet is refused.
#[test]
fn map_offset_when_lines_have_arrived_should_go_with_the_text() {
    // Arrange
    let (shell, output) = SurfaceShell::with_lines(numbered(5)).expect("the shell can be set up");
    let (version, place, end) = (shell.version(), shell.line(3), shell.line(4).end);

    // Act
    output.append(numbered(5));
    shell.shell.settle();
    let map = |offset, from, bias| shell.read(|surface, app| surface.map_offset(offset, from, bias, app));
    let mapped = map(place.start, version, Bias::Right);

    // Assert
    assert!(shell.version() > version);
    assert_eq!(mapped, Some(shell.line(3).start));
    assert_eq!(map(end, version, Bias::Left), Some(shell.line(4).end), "text behind the place does not belong to it");
    assert_eq!(map(end, version, Bias::Right), Some(shell.line(9).end), "the place goes behind what was put in there");
    assert_eq!(map(place.start, shell.version().next(), Bias::Left), None);
}

/// Covers QUICKFIND-036 and AGENTS.md rule 25: an offset in a text that was emptied since is never a place outside the text that is there now.
#[test]
fn map_offset_when_the_output_was_emptied_should_stay_inside_the_text() {
    // Arrange
    let (shell, output) = SurfaceShell::with_lines(numbered(50)).expect("the shell can be set up");
    let (version, place) = (shell.version(), shell.line(40).start);
    drop(output.clear());
    shell.shell.settle();
    output.append([plain("new")]);
    shell.shell.settle();

    // Act
    let mapped = shell.read(|surface, app| surface.map_offset(place, version, Bias::Left, app));

    // Assert
    assert!(mapped.is_none_or(|offset| offset <= shell.line(0).end), "the offset is now {mapped:?}");
}

/// Covers QUICKFIND-036 and AGENTS.md rule 25: a text that begins anew, after the one before went away while nobody followed it, does not know the versions of
/// that one.
#[test]
fn map_offset_when_the_text_began_anew_should_refuse_the_versions_before() {
    // Arrange
    let (mut shell, output) = SurfaceShell::with_lines(numbered(50)).expect("the shell can be set up");
    let (version, place) = (shell.version(), shell.line(40).start);
    shell.blur();
    drop(output.clear());
    shell.shell.settle();
    output.append([plain("new")]);
    shell.update(put_box);

    // Act
    let mapped = shell.read(|surface, app| surface.map_offset(place, version, Bias::Left, app));

    // Assert
    assert_eq!(shell.text().as_deref(), Some("new"));
    assert_eq!(mapped, None);
}

/// Covers QUICKFIND-036: going to a match selects it, brings it into view and ends following the last line, so that lines that arrive move nothing.
#[test]
fn select_range_when_the_output_follows_its_end_should_show_the_range_and_stop_following() {
    for line in [0, 250, 499] {
        // Arrange
        let (mut shell, output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
        let was_following = shell.shell.field("isFollowing");
        let range = shell.part_of_line(line, 0..4);

        // Act
        shell.update(|surface, app| surface.select_range(range.clone(), app));
        let first = shell.shell.number("firstVisibleLine");
        output.append(numbered(100));
        shell.shell.settle();

        // Assert
        assert_eq!((was_following, shell.shell.field("isFollowing")), (json!(true), json!(false)), "line {line}");
        assert_eq!(shell.read(TextSurfaceHandle::selected_range), Some(range.clone()), "line {line}");
        assert_eq!(shell.read(TextSurfaceHandle::caret), Some(range.end), "line {line}");
        assert_eq!(shell.shell.number("firstVisibleLine"), first, "line {line}: the view moved");
        assert!(shell.shell.wholly_visible_lines().contains(&line), "line {line} is not in view");
        assert_eq!(shell.shell.copy(), "line", "line {line}");
    }
}

/// Covers QUICKFIND-036: showing a match ends the following too, and leaves the caret where it is.
#[test]
fn show_range_when_the_range_is_out_of_view_should_scroll_and_leave_the_caret() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
    let (range, caret) = (shell.line(20), shell.read(TextSurfaceHandle::caret));

    // Act
    shell.update(|surface, app| surface.show_range(range, app));

    // Assert
    assert_eq!(shell.shell.field("isFollowing"), json!(false));
    assert!(shell.shell.wholly_visible_lines().contains(&20), "the line is not in view");
    assert_eq!(shell.read(TextSurfaceHandle::caret), caret);
    assert_eq!(caret, Some(shell.line(499).end), "the caret is at the end while the output follows it");
}

/// Covers QUICKFIND-007 and QUICKFIND-036: what is in view already does not scroll.
#[test]
fn show_range_when_the_range_is_in_view_should_not_scroll() {
    // Arrange
    let (shell, _output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
    shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(100.0, 0.0), app));
    let (range, before) = (shell.line(102), shell.read(TextSurfaceHandle::scroll_place));

    // Act
    shell.update(|surface, app| surface.show_range(range, app));

    // Assert
    assert_eq!(shell.read(TextSurfaceHandle::scroll_place), before);
}

/// Covers QUICKFIND-036: without a match the view goes back to the caret, which is at the end while the output follows it, and the following goes on.
#[test]
fn show_range_when_the_range_is_the_end_should_go_on_following() {
    // Arrange
    let (mut shell, output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
    let end = shell.line(499).end;

    // Act
    shell.update(|surface, app| surface.show_range(end..end, app));
    output.append(numbered(100));
    shell.shell.settle();

    // Assert
    assert_eq!(shell.shell.field("isFollowing"), json!(true));
    assert_eq!(shell.shell.wholly_visible_lines().last(), Some(&599));
}

/// Covers QUICKFIND-036: a match far along a line is scrolled into view sideways too.
#[test]
fn show_range_when_the_range_is_far_along_a_line_should_scroll_along_it() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines([plain(&"x".repeat(5_000)), plain("short")]).expect("the shell can be set up");
    let area = shell.shell.bounds(TEXT_AREA);

    for columns in [3_000..3_010, 10..12, 4_990..5_000] {
        // Act
        let range = shell.part_of_line(0, columns.clone());
        shell.update(|surface, app| surface.show_range(range.clone(), app));

        // Assert
        shell.mark([range]);
        let painted = shell.painted(mark_fill);
        let shown = painted.first().expect("the range is painted");
        assert!(shown.is_contained_within(&area), "columns {columns:?} are at {shown:?} in {area:?}");
        shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(0.0, 1_000.0), app));
    }
}

/// Covers QUICKFIND-007 and QUICKFIND-036: the box never lies over what is shown, whether it was drawn before or comes at the same moment, and also in the
/// first line, above which there is nothing to scroll to.
#[test]
fn show_range_when_a_box_is_in_the_corner_should_show_the_range_beside_it() {
    for (line, is_drawn) in [(50, true), (50, false), (0, true), (0, false)] {
        // Arrange
        let long_lines = (0..200).map(|_| plain(&"x".repeat(400)));
        let (mut shell, _output) = SurfaceShell::with_lines(long_lines).expect("the shell can be set up");
        let area = shell.shell.bounds(TEXT_AREA);
        let top = if line == 0 { 0.0 } else { 50.0 };
        let mut covered_count = 0;

        for column in (0..272).step_by(16) {
            let range = shell.part_of_line(line, column..column + 2);
            shell.mark([range.clone()]);
            shell.update(|surface, app| {
                put_box(surface, app);
                surface.scroll_to_place(ScrollPlace::new(top, 0.0), app);
            });
            let covering = shell.shell.bounds(BOX);
            covered_count += usize::from(shell.painted(mark_fill).iter().any(|shown| shown.intersects(&covering)));

            // Act
            shell.update(|surface, app| {
                if !is_drawn {
                    put_box(surface, app);
                }
                surface.show_range(range, app);
            });

            // Assert
            let painted = shell.painted(mark_fill);
            let shown = painted.first().expect("the range is painted");
            let case = format!("line {line}, column {column}, box drawn before: {is_drawn}");
            assert!(shown.is_contained_within(&area), "{case}: {shown:?} is not in {area:?}");
            assert!(!shown.intersects(&covering), "{case}: {shown:?} is below the box at {covering:?}");
        }
        assert!(covered_count > 0, "line {line}: the box would have covered nothing");
    }
}

/// Covers QUICKFIND-036: a range that is shown before the window was ever drawn is in view with the first drawing, although lines arrived meanwhile.
#[test]
fn select_range_when_nothing_was_drawn_yet_should_show_the_range_with_the_first_drawing() {
    // Arrange
    let mut visible_before = None;

    // Act
    let shell = OutputWindowShell::after_preparing(|context, view| {
        let (output, surface) = undrawn_output(context, view)?;
        let range = line_of(&surface, 20, context);
        context.update(|app| surface.select_range(range, app));
        output.append(numbered(100));
        settle(context);
        visible_before = Some(context.read(|app| surface.visible_range(app)));
        Ok(())
    });

    // Assert
    let mut shell = SurfaceShell::new(shell.expect("the shell can be set up"));
    assert_eq!(visible_before, Some(None), "the window was drawn already");
    assert!(shell.shell.wholly_visible_lines().contains(&20), "the line is not in view");
    assert_eq!(shell.shell.field("isFollowing"), json!(false));
    assert_eq!(shell.read(TextSurfaceHandle::selected_range), Some(shell.line(20)));
}

/// Covers QUICKFIND-036: closing the box can bring the view back to where it was.
#[test]
fn scroll_to_place_when_given_the_place_from_before_should_return_there() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines((0..500).map(|_| plain(&"x".repeat(1_000)))).expect("the shell can be set up");
    shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(120.5, 30.0), app));
    let place = shell.read(TextSurfaceHandle::scroll_place).expect("the window is there");
    let drawn = shell.shell.drawn_lines();
    let far_away = shell.part_of_line(400, 900..910);
    shell.update(|surface, app| surface.show_range(far_away, app));
    let away = shell.read(TextSurfaceHandle::scroll_place).expect("the window is there");

    // Act
    shell.update(|surface, app| surface.scroll_to_place(place, app));

    // Assert
    assert_eq!((place.rows(), place.columns()), (120.5, 30.0));
    assert!(away.rows() > place.rows() && away.columns() > place.columns(), "the view was not away: {away:?}");
    assert_eq!(shell.read(TextSurfaceHandle::scroll_place), Some(place));
    assert_eq!(shell.shell.drawn_lines(), drawn);
}

/// Covers QUICKFIND-036: the focus goes to the box and back to the text when a feature asks for it.
#[test]
fn focus_when_asked_for_should_arrive_with_the_next_drawing() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(3)).expect("the shell can be set up");
    let text = shell.shell.context.read(|app| shell.shell.view.read(app).focus_handle(app));
    let in_box = shell.update(put_box);
    let before = [shell.is_focused(&text), shell.is_focused(&in_box)];

    // Act
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::CornerBox, app));
    let in_the_box = [shell.is_focused(&text), shell.is_focused(&in_box)];
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::Text, app));

    // Assert
    assert_eq!((before, in_the_box), ([true, false], [false, true]));
    assert_eq!([shell.is_focused(&text), shell.is_focused(&in_box)], [true, false]);
}

/// Covers QUICKFIND-036: a box that is gone gets no focus, and the text keeps it.
#[test]
fn focus_when_there_is_no_box_should_leave_the_focus_in_the_text() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(3)).expect("the shell can be set up");
    let text = shell.shell.context.read(|app| shell.shell.view.read(app).focus_handle(app));
    shell.update(put_box);
    shell.update(|surface, app| surface.set_corner_box(None, app));

    // Act
    shell.update(|surface, app| surface.focus(TextSurfaceFocus::CornerBox, app));

    // Assert
    assert!(shell.is_focused(&text));
    assert!(shell.shell.window.debug_bounds(BOX).is_none(), "the box is still drawn");
}

/// Covers QUICKFIND-037: an incremental search gets what is typed in the output while it runs, and the output stays as it is.
#[test]
fn set_typing_receiver_when_the_text_has_the_focus_should_give_it_what_is_typed() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(3)).expect("the shell can be set up");
    let typed = Rc::new(RefCell::new(String::new()));
    let log = Rc::clone(&typed);
    let before = shell.text();

    // Act
    shell.update(|surface, app| {
        let receiver = app.new(|_| TypingReceiver::new(move |text, _| log.borrow_mut().push_str(text)));
        surface.set_typing_receiver(Some(receiver), app);
    });
    shell.shell.window.simulate_input("ab");
    shell.update(|surface, app| surface.set_typing_receiver(None, app));
    shell.shell.window.simulate_input("c");

    // Assert
    assert_eq!(typed.borrow().as_str(), "ab");
    assert_eq!(shell.text(), before);
}

/// Covers QUICKFIND-034 and QUICKFIND-036: a click into the text can be told from a movement of the caret with the keys.
#[test]
fn click_count_when_the_text_is_clicked_should_rise_and_not_with_keys() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(3)).expect("the shell can be set up");
    let before = shell.read(TextSurfaceHandle::click_count);

    // Act
    shell.shell.press("ctrl-home down");
    let after_keys = shell.read(TextSurfaceHandle::click_count);
    shell.shell.click_text((1, 2), Modifiers::none());

    // Assert
    assert_eq!(after_keys, before);
    assert!(shell.read(TextSurfaceHandle::click_count) > after_keys);
    assert_eq!(shell.read(TextSurfaceHandle::caret), Some(ByteOffset::new(shell.line(1).start.get() + 2)));
}

/// Covers QUICKFIND-036: what is in view goes from the start of the first line that is drawn to the end of the last one.
#[test]
fn visible_range_when_scrolled_should_be_that_of_the_lines_drawn() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(500)).expect("the shell can be set up");
    shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(100.0, 0.0), app));

    // Act
    let visible = shell.read(TextSurfaceHandle::visible_range);

    // Assert
    let drawn = shell.shell.drawn_lines();
    let (first, last) = (drawn.first().copied().unwrap_or_default(), drawn.last().copied().unwrap_or_default());
    assert!(first == 100 && last > first, "drawn: {drawn:?}");
    assert_eq!(visible, Some(shell.line(first).start..shell.line(last).end));
}

/// Covers OUTPUT-063: the window says which files the messages in the lines of the searched text are about, for that text also when more is written later. A
/// line without a place, and one that is not there, are about none.
#[test]
fn files_when_lines_are_messages_should_name_the_files_of_the_text_at_that_moment() {
    // Arrange
    let message = |name: &str| {
        let place = FilePlace { path: PathBuf::from(name), line: 1, column: None };
        OutputEntry { message: Some(OutputMessage { severity: Severity::Error, place: Some(place) }), ..plain(name) }
    };
    let (shell, output) = SurfaceShell::with_lines([plain("begun"), message("a.cs")]).expect("the shell can be set up");
    let files_now = || shell.read(|_, app| ToolWindowText::all(app).find_map(|(_, text)| text.files(app)));

    // Act
    let before = files_now().expect("the lines have files");
    output.append([message("b.cs")]);
    shell.shell.settle();
    let after = files_now().expect("the lines have files");

    // Assert
    let named = |files: &LineFiles| [0, 1, 2, 3].map(|index| files.file_of(index));
    let [first, second] = ["a.cs", "b.cs"].map(|name| Some(PathBuf::from(name)));
    assert_eq!(named(&before), [None, first.clone(), None, None]);
    assert_eq!(named(&after), [None, first, second, None]);
}
