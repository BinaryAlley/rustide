//! Integration tests for the size of a tool window that is slid into view: the splitter beside it, dragging that, the command, and what limits the size
//! (DOCK-060).

use std::error::Error;

use gpui::{Bounds, Pixels, Point, TestAppContext, point, px, size};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_theme::{Theme, ThemeColor, ThemeMetrics};
use rustide_user_interface::{AUTO_HIDE, CLOSE_TOOL_WINDOW, DOCK, DockSide, FLOAT, RESET_WINDOW_LAYOUT, RESIZE_SLID_OUT_WINDOW, SHOW_TOOL_WINDOW, to_color};
use serde_json::{Value, json};

use crate::auto_hidden_windows::{FIRST, GroupShell, TOOL_WINDOWS};

/// The splitter beside a window that is slid into view.
const SPLITTER: &str = "slid-out-splitter";

/// Where the pointer resizes that window.
const ZONE: &str = "slid-out-splitter-zone";

/// The line that follows the pointer while the splitter is dragged.
const LINE: &str = "slid-out-splitter-line";

/// The least size of a window that is slid into view, from border line to border line, as observed.
const LEAST: f32 = 27.0;

/// How much of what lies behind the window stays visible at least, as observed.
const STILL_VISIBLE: f32 = 14.0;

/// Returns the sizes of the theme.
fn metrics() -> ThemeMetrics {
    Theme::dark().metrics
}

/// Opens a main window in which the first tool window of a group of `count` is auto-hidden at `side` and slid into view.
///
/// # Errors
///
/// Returns why the window could not be set up.
fn slid_into_view(context: &mut TestAppContext, side: DockSide, count: usize) -> Result<GroupShell, Box<dyn Error>> {
    let shell = GroupShell::new(context, side, count)?;
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }
    Ok(shell)
}

/// Returns how long `bounds` is the way a window at `side` grows and shrinks, and how long along that side.
pub(crate) fn lengths(side: DockSide, bounds: Bounds<Pixels>) -> [f32; 2] {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    match side {
        DockSide::Left | DockSide::Right => [width, height],
        DockSide::Top | DockSide::Bottom => [height, width],
    }
}

/// Returns the step of `distance` pixels from a window at `side` toward the documents.
pub(crate) fn toward_documents(side: DockSide, distance: f32) -> Point<Pixels> {
    match side {
        DockSide::Left => point(px(distance), px(0.0)),
        DockSide::Right => point(px(-distance), px(0.0)),
        DockSide::Top => point(px(0.0), px(distance)),
        DockSide::Bottom => point(px(0.0), px(-distance)),
    }
}

/// Returns the edges of `bounds` as a window at `side` has them, each as the way from that edge of the main window's coordinates: the outer one, which is
/// nearer to the edge of the main window, and the inner one. Both grow toward the documents.
pub(crate) fn edges(side: DockSide, bounds: Bounds<Pixels>) -> [f32; 2] {
    match side {
        DockSide::Left => [bounds.left(), bounds.right()],
        DockSide::Right => [-bounds.right(), -bounds.left()],
        DockSide::Top => [bounds.top(), bounds.bottom()],
        DockSide::Bottom => [-bounds.bottom(), -bounds.top()],
    }
    .map(f32::from)
}

/// Returns where the border lines of the one window that is drawn are, by [`edges`]: the outer side of each.
///
/// # Errors
///
/// Returns that not one window is drawn.
fn borders(shell: &mut GroupShell, side: DockSide) -> Result<[f32; 2], String> {
    let contents = shell.contents();
    let [(_, content)] = contents.as_slice() else { return Err(format!("not one window is drawn: {contents:?}")) };
    let ([outer, inner], sizes) = (edges(side, *content), metrics());
    let (border, title) = (sizes.pane_border_width.get(), sizes.tool_window_title_height.get());
    // The title bar is above the content, so it is the outer end of a window at the top and the inner end of one at the bottom.
    let [outer_title, inner_title] = match side {
        DockSide::Left | DockSide::Right => [0.0, 0.0],
        DockSide::Top => [title, 0.0],
        DockSide::Bottom => [0.0, title],
    };
    Ok([outer - outer_title - border, inner + inner_title + border])
}

/// Returns the size of the one window that is drawn, from border line to border line.
///
/// # Errors
///
/// Returns that not one window is drawn.
pub(crate) fn window_size(shell: &mut GroupShell, side: DockSide) -> Result<f32, String> {
    borders(shell, side).map(|[outer, inner]| inner - outer)
}

/// Returns where `part` is drawn, such as a part of the splitter.
pub(crate) fn drawn(shell: &mut GroupShell, part: &'static str) -> Option<Bounds<Pixels>> {
    shell.window.debug_bounds(part)
}

/// Returns where the splitter is drawn.
///
/// # Errors
///
/// Returns that there is none.
fn splitter(shell: &mut GroupShell) -> Result<Bounds<Pixels>, String> {
    drawn(shell, SPLITTER).ok_or_else(|| "no splitter is drawn".to_owned())
}

/// Returns whether something is painted in `color` with the bounds `bounds`.
pub(crate) fn is_painted(shell: &mut GroupShell, color: ThemeColor, bounds: Bounds<Pixels>) -> bool {
    shell.window.update(|window, _| {
        let scale_factor = window.scale_factor();
        window.painted_quads().iter().any(|quad| {
            let origin = point(px(quad.bounds.origin.x.0 / scale_factor), px(quad.bounds.origin.y.0 / scale_factor));
            let is_there = near(f32::from(origin.x), f32::from(bounds.left())) && near(f32::from(origin.y), f32::from(bounds.top()));
            is_there && quad.background.as_solid() == Some(to_color(color)) && near(quad.bounds.size.width.0 / scale_factor, f32::from(bounds.size.width))
        })
    })
}

/// Returns whether two lengths are the same but for rounding to whole pixels.
pub(crate) fn near(one: f32, other: f32) -> bool {
    (one - other).abs() <= 1.0
}

/// Returns the size that the user has given to the window that is slid into view, as agents read it.
fn own_size(shell: &GroupShell) -> Value {
    shell.docking_state().pointer("/slidOutSize").cloned().unwrap_or_default()
}

/// Gives the window that is slid into view `size` pixels, with the command as agents write it.
fn resize(shell: &mut GroupShell, size: &str) -> CommandOutcome {
    shell.run_with(RESIZE_SLID_OUT_WINDOW, &CommandArguments::default().with("size", size))
}

/// Covers DOCK-060: the outer border line of the window lies beside the names of the hidden windows, a margin outside the border of the documents, and along
/// its edge the window is as long as the area of the panes.
#[test]
fn render_when_a_window_is_slid_into_view_should_stand_beside_the_names_on_the_edge() {
    for side in DockSide::ALL {
        // Arrange
        let mut context = TestAppContext::single();

        // Act
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");

        // Assert
        let area = drawn(&mut shell, "document-area").expect("the documents are drawn");
        let [outer, _] = borders(&mut shell, side).expect("the window is drawn");
        let [area_outer, _] = edges(side, area);
        let ([_, along], [_, area_along]) = (lengths(side, splitter(&mut shell).expect("the splitter is drawn")), lengths(side, area));
        assert!(near(area_outer - outer, metrics().frame_margin.get()), "{side:?}: the window begins at {outer}, the area at {area_outer}");
        assert!(near(along, area_along), "{side:?}: {along} along an edge of {area_along}");
    }
}

/// Covers DOCK-060: outside the inner border line lies a splitter along the whole edge, drawn in the frame background, 3 px wide and 6 px at the left. The
/// pointer resizes over it, and at the bottom and the right over the border line, too. A window that is hidden has none.
#[test]
fn render_when_a_window_is_slid_into_view_should_have_a_splitter_outside_its_inner_border() {
    let narrow = metrics().slid_out_splitter_width.get();
    let border = metrics().pane_border_width.get();
    let wide = metrics().slid_out_left_splitter_width.get();
    let cases = [(DockSide::Bottom, narrow, border), (DockSide::Right, narrow, border), (DockSide::Top, narrow, 0.0), (DockSide::Left, wide, 0.0)];
    for (side, width, over_border) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the windows can be docked");
        shell.run(AUTO_HIDE, FIRST);
        let while_hidden = [SPLITTER, ZONE].map(|part| drawn(&mut shell, part));

        // Act
        shell.run(SHOW_TOOL_WINDOW, FIRST);

        // Assert
        let strip = splitter(&mut shell).expect("the splitter is drawn");
        let zone = drawn(&mut shell, ZONE).expect("the pointer has a zone");
        let [_, inner] = borders(&mut shell, side).expect("the window is drawn");
        assert_eq!(while_hidden, [None, None], "{side:?}: a hidden window has no splitter");
        assert!(edges(side, strip).iter().zip([inner, inner + width]).all(|(edge, expected)| (edge - expected).abs() < 0.1), "{side:?}: {strip:?}, {inner}");
        let reached = [inner - over_border, inner + width];
        assert!(edges(side, zone).iter().zip(reached).all(|(edge, expected)| (edge - expected).abs() < 0.1), "{side:?}: {zone:?}, {reached:?}");
        assert!(is_painted(&mut shell, Theme::dark().colors.frame_background, strip), "{side:?}: nothing shows through it");
        assert_eq!(drawn(&mut shell, LINE), None, "{side:?}: nothing is dragged");
    }
}

/// Covers DOCK-060: the splitter is darker while the button is held on it, and a press without a move changes nothing. The window stays in view and keeps the
/// focus.
#[test]
fn render_when_the_splitter_is_pressed_without_a_move_should_only_darken_it() {
    for side in DockSide::ALL {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");
        let strip = splitter(&mut shell).expect("the splitter is drawn");
        let pressed_color = Theme::dark().colors.splitter_pressed;
        let before = (shell.docking_state(), shell.contents(), is_painted(&mut shell, pressed_color, strip));

        // Act
        shell.press(strip.center());
        let is_dark_while_pressed = is_painted(&mut shell, pressed_color, strip);
        let line = drawn(&mut shell, LINE);
        shell.release(strip.center());

        // Assert
        let after = (shell.docking_state(), shell.contents(), is_painted(&mut shell, pressed_color, strip));
        assert_eq!((is_dark_while_pressed, line), (true, None), "{side:?}");
        assert_eq!(before.0["slidOutSize"], Value::Null, "{side:?}: nobody has resized it");
        assert_eq!((after, before.2), (before, false), "{side:?}");
        assert_eq!((shell.slid_out(), shell.has_focus(FIRST)), (Some(FIRST), true), "{side:?}");
    }
}

/// Covers DOCK-060: while the splitter is dragged only a line follows the pointer, and the window has its new size when the button is released. Agents read
/// that size.
#[test]
fn render_when_the_splitter_is_dragged_should_resize_the_window_on_release() {
    let colors = Theme::dark().colors;
    for (side, distance) in DockSide::ALL.into_iter().flat_map(|side| [(side, 60.0_f32), (side, -30.0_f32)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");
        let strip = splitter(&mut shell).expect("the splitter is drawn");
        let size_before = window_size(&mut shell, side).expect("the window is drawn");
        let before = (shell.docking_state(), shell.contents(), Some(strip));
        let to = strip.center() + toward_documents(side, distance);
        shell.press(strip.center());
        shell.drag_to(strip.center() + toward_documents(side, distance / 2.0));
        shell.drag_to(to);
        let during = (shell.docking_state(), shell.contents(), drawn(&mut shell, SPLITTER));
        let line = drawn(&mut shell, LINE).expect("a line follows the pointer");
        let line_color = if side == DockSide::Left { colors.slid_out_left_splitter_line } else { colors.splitter_line };
        let is_shaded = is_painted(&mut shell, line_color, line);

        // Act
        shell.release(to);

        // Assert
        let case = format!("{side:?} by {distance}");
        let moved = splitter(&mut shell).expect("the splitter is drawn");
        let size_after = window_size(&mut shell, side).expect("the window is drawn");
        assert_eq!(during, before, "{case}: nothing is resized before the release");
        let off = line.center() - to;
        assert!(near(f32::from(off.x), 0.0) && near(f32::from(off.y), 0.0), "{case}: the line is at {line:?}, the pointer at {to:?}");
        assert_eq!((line.size, is_shaded), (strip.size, true), "{case}: the line is as large as the splitter");
        assert!(near(size_after - size_before, distance), "{case}: {size_after} after {size_before}");
        assert!(edges(side, moved).iter().zip(edges(side, line)).all(|(one, other)| near(*one, other)), "{case}: {moved:?} is where the line was, {line:?}");
        assert!(own_size(&shell).as_f64().is_some_and(|own| (own - f64::from(size_after)).abs() < 0.1), "{case}: {} is {size_after}", own_size(&shell));
        assert_eq!((shell.slid_out(), shell.has_focus(FIRST), drawn(&mut shell, LINE)), (Some(FIRST), true, None), "{case}");
    }
}

/// Covers DOCK-060: the line stops at the least size, the title bar with next to no content, and at the greatest one, which leaves some of what lies behind
/// visible. The window gets that size.
#[test]
fn render_when_the_splitter_is_dragged_beyond_a_limit_should_stop_there() {
    for (side, distance) in DockSide::ALL.into_iter().flat_map(|side| [(side, 9_000.0_f32), (side, -9_000.0_f32)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");
        let from = splitter(&mut shell).expect("the splitter is drawn").center();
        let to = from + toward_documents(side, distance);
        shell.press(from);
        shell.drag_to(to);
        let line = drawn(&mut shell, LINE).expect("a line follows the pointer");

        // Act
        shell.release(to);

        // Assert
        let case = format!("{side:?} by {distance}");
        let area = drawn(&mut shell, "document-area").expect("the documents are drawn");
        let strip = splitter(&mut shell).expect("the splitter is drawn");
        let ([_, reached], [_, end]) = (edges(side, strip), edges(side, area));
        assert!(near(edges(side, line)[1], reached), "{case}: the line {line:?} stopped where the splitter is, {strip:?}");
        if distance > 0.0 {
            assert!(near(end - reached, STILL_VISIBLE), "{case}: {} stays visible", end - reached);
        } else {
            let least = window_size(&mut shell, side).expect("the window is drawn");
            assert!((least - LEAST).abs() < 0.1, "{case}: {least}");
        }
        assert_eq!((shell.slid_out(), shell.has_focus(FIRST)), (Some(FIRST), true), "{case}");
    }
}

/// Covers DOCK-060 with DOCK-059: Esc during the drag ends it, and the window is as large as before, wherever the pointer goes afterwards.
#[test]
fn render_when_escape_is_pressed_while_the_splitter_is_dragged_should_leave_the_window_as_large_as_it_is() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Bottom, 1).expect("the window can be hidden and shown");
    let from = splitter(&mut shell).expect("the splitter is drawn").center();
    let before = (shell.docking_state(), shell.contents());
    shell.press(from);
    shell.drag_to(from + toward_documents(DockSide::Bottom, 40.0));
    let line = drawn(&mut shell, LINE);

    // Act
    shell.window.simulate_keystrokes("escape");
    let line_afterwards = drawn(&mut shell, LINE);
    shell.drag_to(from + toward_documents(DockSide::Bottom, 90.0));
    shell.release(from + toward_documents(DockSide::Bottom, 90.0));

    // Assert
    assert!(line.is_some(), "it was dragged");
    assert_eq!(line_afterwards, None, "the line is gone");
    assert_eq!((shell.docking_state(), shell.contents()), before);
    assert_eq!(shell.slid_out(), Some(FIRST), "it stays in view");
}

/// Covers DOCK-060 and AGENTS.md rule 22: the command gives the window slid into view a size in pixels, and agents read it. Below the least size it gives the
/// least one; more than there is room for is kept, and the window shows as large as it can be.
#[test]
fn resize_slid_out_window_when_run_should_give_the_window_that_size() {
    let cases = [("300", 300.0_f32), ("240.4", 240.0), ("27", 27.0), ("26", 27.0), ("0", 27.0), ("-3", 27.0), ("20000", 20_000.0), ("1e30", 65_535.0)];
    for side in DockSide::ALL {
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");
        let area = drawn(&mut shell, "document-area").expect("the documents are drawn");
        let at_first = own_size(&shell);
        for (written, kept) in cases {
            // Act
            let outcome = resize(&mut shell, written);

            // Assert
            let case = format!("{side:?}, {written}");
            assert_eq!((outcome, &at_first), (CommandOutcome::Completed, &Value::Null), "{case}");
            assert_eq!(own_size(&shell).as_f64(), Some(f64::from(kept)), "{case}");
            let shown = window_size(&mut shell, side).expect("the window is drawn");
            let [_, reached] = edges(side, splitter(&mut shell).expect("the splitter is drawn"));
            if kept > 1_000.0 {
                assert!(near(edges(side, area)[1] - reached, STILL_VISIBLE), "{case}: as large as there is room");
            } else {
                assert!((shown - kept).abs() < 0.1, "{case}: it is {shown} pixels large");
            }
        }
    }
}

/// Covers DOCK-060 and AGENTS.md rule 30: without a window slid into view, or with a size that is no number, the command refuses and nothing changes.
#[test]
fn resize_slid_out_window_when_it_cannot_run_should_refuse_and_change_nothing() {
    let cases = [
        ("no window is slid into view", false, Some("300")),
        ("no size", true, None),
        ("a word", true, Some("wide")),
        ("not a number", true, Some("NaN")),
        ("without end", true, Some("inf")),
    ];
    for (case, is_in_view, size) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, DockSide::Bottom, 1).expect("the windows can be docked");
        shell.run(AUTO_HIDE, FIRST);
        if is_in_view {
            shell.run(SHOW_TOOL_WINDOW, FIRST);
        }
        let before = (shell.docking_state(), shell.contents());
        let arguments = size.map_or_else(CommandArguments::default, |written| CommandArguments::default().with("size", written));

        // Act
        let outcome = shell.run_with(RESIZE_SLID_OUT_WINDOW, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{case}: {outcome:?}");
        assert_eq!((shell.docking_state(), shell.contents()), before, "{case}");
    }
}

/// Covers DOCK-060 with DOCK-048: each window of a hidden group has a size of its own, which it still has after it was slid back, docked, floated or closed.
/// The docked group is as large as before.
#[test]
fn resize_slid_out_window_when_the_hidden_group_has_several_windows_should_resize_only_the_one_in_view() {
    for side in [DockSide::Bottom, DockSide::Right] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, TOOL_WINDOWS.len()).expect("the windows can be docked");
        let docked = shell.contents();
        let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
        shell.run(AUTO_HIDE, first);
        shell.run(SHOW_TOOL_WINDOW, first);
        let at_first = window_size(&mut shell, side).expect("the window is drawn");

        // Act
        let outcomes = [(first, "300"), (second, "210")].map(|(id, size)| {
            shell.run(SHOW_TOOL_WINDOW, id);
            resize(&mut shell, size)
        });

        // Assert
        let sizes = |shown: &mut GroupShell| {
            [first, second, third].map(|id| {
                shown.run(SHOW_TOOL_WINDOW, id);
                window_size(shown, side).map(|size| if near(size, at_first) { 0.0 } else { size })
            })
        };
        let expected = [Ok(300.0), Ok(210.0), Ok(0.0)];
        assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
        assert_eq!(sizes(&mut shell), expected, "{side:?}: slid back and into view again");
        shell.run(AUTO_HIDE, first);
        shell.run(SHOW_TOOL_WINDOW, first);
        assert_eq!(shell.contents(), docked, "{side:?}: the docked group is as large as before");
        shell.run(AUTO_HIDE, first);
        assert_eq!(sizes(&mut shell), expected, "{side:?}: docked and hidden again");
        for command in [CLOSE_TOOL_WINDOW, SHOW_TOOL_WINDOW, FLOAT, DOCK] {
            assert_eq!(shell.run(command, second), CommandOutcome::Completed, "{side:?}: {command}");
        }
        assert_eq!(sizes(&mut shell), expected, "{side:?}: closed, floated and docked back");
    }
}

/// Covers DOCK-060: a width is no height. A window that was resized at the bottom slides into view at the right as if nobody had resized it, and has its
/// height again at the bottom.
#[test]
fn resize_slid_out_window_when_the_window_goes_to_another_edge_should_keep_width_and_height_apart() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Bottom, 1).expect("the window can be hidden and shown");
    let move_to = |shown: &mut GroupShell, target: &str| {
        let arguments = CommandArguments::default().with("toolWindow", FIRST.as_str()).with("target", target);
        assert_eq!(shown.run_with(rustide_user_interface::DOCK_TOOL_WINDOW, &arguments), CommandOutcome::Completed, "{target}");
        for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
            shown.run(command, FIRST);
        }
        own_size(shown)
    };

    // Act
    resize(&mut shell, "310");
    let at_the_right = move_to(&mut shell, "edge:right");
    resize(&mut shell, "420");
    let sizes = [move_to(&mut shell, "edge:bottom"), move_to(&mut shell, "edge:left"), move_to(&mut shell, "edge:top")];

    // Assert
    assert_eq!(at_the_right, Value::Null);
    assert_eq!(sizes.map(|size| size.as_f64()), [Some(310.0), Some(420.0), Some(310.0)]);
}

/// Covers DOCK-060: in a main window that is too small for it the window shows as large as there is room, and never smaller than the least size. Its own size
/// is back with the room.
#[test]
fn render_when_the_main_window_gets_smaller_should_show_the_window_as_large_as_there_is_room() {
    for side in [DockSide::Bottom, DockSide::Right] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side, 1).expect("the window can be hidden and shown");
        let large = shell.window.update(|window, _| window.viewport_size());
        resize(&mut shell, "500");
        let shown_in = |shown: &mut GroupShell, room: gpui::Size<Pixels>| {
            shown.window.simulate_resize(room);
            // The area that limits the window is measured while a frame is drawn, and counts in the next one.
            for _ in 0..2 {
                shown.window.update(|window, _| window.refresh());
                shown.window.run_until_parked();
            }
            let area = drawn(shown, "document-area").map(|area| edges(side, area)[1]);
            let reached = drawn(shown, SPLITTER).map(|strip| edges(side, strip)[1]);
            (window_size(shown, side), area.zip(reached).map(|(area, reached)| area - reached))
        };

        // Act
        let (small, visible) = shown_in(&mut shell, size(px(400.0), px(400.0)));
        let (tiny, _) = shown_in(&mut shell, size(px(70.0), px(70.0)));
        let (back, _) = shown_in(&mut shell, large);

        // Assert
        assert!(small.as_ref().is_ok_and(|size| *size < 400.0), "{side:?}: {small:?}");
        assert!(visible.is_some_and(|visible| near(visible, STILL_VISIBLE)), "{side:?}: {visible:?} stays visible");
        assert!(tiny.as_ref().is_ok_and(|size| near(*size, LEAST)), "{side:?}: {tiny:?}");
        assert!(back.as_ref().is_ok_and(|size| near(*size, 500.0)), "{side:?}: {back:?}");
        assert_eq!((own_size(&shell).as_f64(), shell.slid_out()), (Some(500.0), Some(FIRST)), "{side:?}");
    }
}

/// Covers DOCK-060 with DOCK-036: Reset Window Layout forgets the size that the window slid into view was given.
#[test]
fn reset_window_layout_when_a_window_slid_into_view_was_resized_should_forget_its_size() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Right, 1).expect("the window can be hidden and shown");
    let at_first = shell.contents();
    let resized = resize(&mut shell, "333");
    let (larger, size) = (shell.contents(), own_size(&shell));

    // Act
    let reset = shell.run_with(RESET_WINDOW_LAYOUT, &CommandArguments::default());
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }

    // Assert
    assert_eq!((resized, reset, size), (CommandOutcome::Completed, CommandOutcome::Completed, json!(333.0)));
    assert_ne!(larger, at_first, "the command had resized it");
    assert_eq!((shell.contents(), own_size(&shell)), (at_first, Value::Null), "it is as large as at first again");
}
