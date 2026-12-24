//! Integration tests for the splitters between docked panes: the look of a pressed one, the line that follows the pointer, and what limits the size of the
//! panes (DOCK-019).

use gpui::{Pixels, Point, TestAppContext, px, size};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{CLOSE_TOOL_WINDOW, DOCK_TOOL_WINDOW, DockSide, RESIZE_PANE};

use crate::{
    auto_hidden_windows::{FIRST, GroupShell, TOOL_WINDOWS},
    slid_out_size::{drawn, edges, is_painted, lengths, near, toward_documents, window_size},
};

/// The splitter between the documents and the one pane beside them.
const SPLITTER: &str = "splitter-[]-0";

/// The line that follows the pointer while a splitter is dragged.
const LINE: &str = "splitter-line";

/// The pane of the documents.
const DOCUMENTS: &str = "document-area";

/// The least size of a pane, from border line to border line, as observed.
const LEAST: f32 = 30.0;

/// Returns how large the pane of the documents is the way a pane at `side` grows and shrinks.
fn documents_size(shell: &mut GroupShell, side: DockSide) -> Option<f32> {
    let [across, _] = lengths(side, drawn(shell, DOCUMENTS)?);
    Some(across)
}

/// Drags from `from` to `to` in two steps, without letting go.
fn drag_without_release(shell: &mut GroupShell, from: Point<Pixels>, to: Point<Pixels>) {
    shell.press(from);
    shell.drag_to(from + (to - from) / 2.0);
    shell.drag_to(to);
}

/// Covers DOCK-019: the splitter is as wide as the theme says and darker while the button is held on it, and a press without a move changes nothing.
#[test]
fn render_when_a_splitter_between_panes_is_pressed_without_a_move_should_only_darken_it() {
    for side in DockSide::ALL {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the window can be docked");
        let strip = drawn(&mut shell, SPLITTER).expect("the splitter is drawn");
        let pressed_color = Theme::dark().colors.splitter_pressed;
        let before = (shell.docking_state(), shell.contents(), is_painted(&mut shell, pressed_color, strip));

        // Act
        shell.press(strip.center());
        let while_pressed = (is_painted(&mut shell, pressed_color, strip), drawn(&mut shell, LINE));
        shell.release(strip.center());

        // Assert
        let after = (shell.docking_state(), shell.contents(), is_painted(&mut shell, pressed_color, strip));
        assert!(near(lengths(side, strip)[0], Theme::dark().metrics.splitter_width.get()), "{side:?}: {strip:?}");
        assert_eq!(while_pressed, (true, None), "{side:?}");
        assert_eq!((after, before.2), (before, false), "{side:?}");
    }
}

/// Covers DOCK-019: while the splitter is dragged only a line follows the pointer, and the panes, the documents among them, have their new sizes when the
/// button is released.
#[test]
fn render_when_a_splitter_between_panes_is_dragged_should_resize_them_on_release() {
    for (side, distance) in DockSide::ALL.into_iter().flat_map(|side| [(side, 60.0_f32), (side, -40.0_f32)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the window can be docked");
        let strip = drawn(&mut shell, SPLITTER).expect("the splitter is drawn");
        let sizes_before = (window_size(&mut shell, side).expect("the window is drawn"), documents_size(&mut shell, side).expect("the documents are drawn"));
        let before = (shell.docking_state(), shell.contents(), drawn(&mut shell, DOCUMENTS), Some(strip));
        let to = strip.center() + toward_documents(side, distance);
        drag_without_release(&mut shell, strip.center(), to);
        let during = (shell.docking_state(), shell.contents(), drawn(&mut shell, DOCUMENTS), drawn(&mut shell, SPLITTER));
        let line = drawn(&mut shell, LINE).expect("a line follows the pointer");
        let is_shaded = is_painted(&mut shell, Theme::dark().colors.splitter_line, line);

        // Act
        shell.release(to);

        // Assert
        let case = format!("{side:?} by {distance}");
        let moved = drawn(&mut shell, SPLITTER).expect("the splitter is drawn");
        let sizes = (window_size(&mut shell, side).expect("the window is drawn"), documents_size(&mut shell, side).expect("the documents are drawn"));
        assert_eq!(during, before, "{case}: nothing is resized before the release");
        let off = line.center() - to;
        assert!(near(f32::from(off.x), 0.0) && near(f32::from(off.y), 0.0), "{case}: the line is at {line:?}, the pointer at {to:?}");
        assert_eq!((line.size, is_shaded), (strip.size, true), "{case}: the line is as large as the splitter");
        assert!(near(sizes.0 - sizes_before.0, distance) && near(sizes_before.1 - sizes.1, distance), "{case}: {sizes:?} after {sizes_before:?}");
        assert!(edges(side, moved).iter().zip(edges(side, line)).all(|(one, other)| near(*one, other)), "{case}: {moved:?} is where the line was, {line:?}");
        assert_eq!(drawn(&mut shell, LINE), None, "{case}: nothing is dragged any more");
    }
}

/// Covers DOCK-019: the line stops where the pane or the documents have the least size, and they get that size.
#[test]
fn render_when_a_splitter_between_panes_is_dragged_beyond_a_limit_should_stop_there() {
    for (side, distance) in DockSide::ALL.into_iter().flat_map(|side| [(side, 9_000.0_f32), (side, -9_000.0_f32)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the window can be docked");
        let from = drawn(&mut shell, SPLITTER).expect("the splitter is drawn").center();
        let to = from + toward_documents(side, distance);
        drag_without_release(&mut shell, from, to);
        let line = drawn(&mut shell, LINE).expect("a line follows the pointer");

        // Act
        shell.release(to);

        // Assert
        let case = format!("{side:?} by {distance}");
        let strip = drawn(&mut shell, SPLITTER).expect("the splitter is drawn");
        let least = if distance > 0.0 { documents_size(&mut shell, side) } else { window_size(&mut shell, side).ok() };
        assert!(least.is_some_and(|least| (least - LEAST).abs() < 0.1), "{case}: {least:?}");
        assert!(near(edges(side, line)[1], edges(side, strip)[1]), "{case}: the line {line:?} stopped where the splitter is, {strip:?}");
    }
}

/// Covers DOCK-019: when the layout changes while a splitter is dragged, such as by an agent that closes the pane beside it, the drag ends, so that letting go
/// resizes no other panes.
#[test]
fn render_when_the_layout_changes_while_a_splitter_is_dragged_should_end_the_drag() {
    // Arrange: three windows side by side at the right of the documents.
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Right, TOOL_WINDOWS.len()).expect("the windows can be docked");
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    for id in [second, third] {
        let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("target", "edge:right");
        assert_eq!(shell.run_with(DOCK_TOOL_WINDOW, &arguments), CommandOutcome::Completed, "{id:?}");
    }
    let from = drawn(&mut shell, SPLITTER).expect("the splitter is drawn").center();
    let to = from + toward_documents(DockSide::Right, 40.0);
    drag_without_release(&mut shell, from, to);
    let line = drawn(&mut shell, LINE);

    // Act
    let closing = shell.run_with(CLOSE_TOOL_WINDOW, &CommandArguments::default().with("toolWindow", first.as_str()));
    let (line_afterwards, before_release) = (drawn(&mut shell, LINE), (shell.docking_state(), drawn(&mut shell, DOCUMENTS)));
    shell.release(to);

    // Assert
    assert!(line.is_some(), "the splitter was not dragged");
    assert_eq!((closing, line_afterwards), (CommandOutcome::Completed, None), "the line is gone with the layout that it belonged to");
    assert_eq!((shell.docking_state(), drawn(&mut shell, DOCUMENTS)), before_release, "letting go resizes nothing");
}

/// Covers DOCK-019: where a neighbor of the splitter is itself split, each pane in it keeps the least size.
#[test]
fn render_when_the_neighbor_of_a_dragged_splitter_is_split_should_leave_each_pane_in_it_the_least_size() {
    // Arrange: the documents and the first window side by side, the second one below both, and the third one at the right of all.
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Right, TOOL_WINDOWS.len()).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    for (id, target) in [(second, "edge:bottom"), (third, "edge:right")] {
        let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("target", target);
        assert_eq!(shell.run_with(DOCK_TOOL_WINDOW, &arguments), CommandOutcome::Completed, "{target}");
    }
    let from = drawn(&mut shell, SPLITTER).expect("the splitter is drawn").center();
    let to = from + toward_documents(DockSide::Right, 9_000.0);
    drag_without_release(&mut shell, from, to);

    // Act
    shell.release(to);

    // Assert
    let borders = 2.0 * Theme::dark().metrics.pane_border_width.get();
    let documents = documents_size(&mut shell, DockSide::Right).expect("the documents are drawn");
    let first = drawn(&mut shell, FIRST.as_str()).map(|content| f32::from(content.size.width) + borders).expect("the first window is drawn");
    let below = drawn(&mut shell, second.as_str()).map(|content| f32::from(content.size.width) + borders).expect("the second window is drawn");
    assert!((documents - LEAST).abs() < 0.1 && (first - LEAST).abs() < 0.1, "documents {documents}, window {first}");
    assert!((below - 2.0 * LEAST - Theme::dark().metrics.splitter_width.get()).abs() < 0.1, "the one below both: {below}");
}

/// Covers DOCK-019: whatever share an agent chose, and also when the main window gets smaller, no pane is drawn smaller than the least size.
#[test]
fn resize_pane_when_a_share_is_too_small_for_a_pane_should_draw_it_with_the_least_size() {
    for side in DockSide::ALL {
        for (share, is_least) in [("0", true), ("0.001", true), ("0.03", false), ("0.97", false), ("1", true)] {
            // Arrange
            let mut context = TestAppContext::single();
            let mut shell = GroupShell::new(&mut context, side, 1).expect("the window can be docked");
            let arguments = CommandArguments::default().with("split", "").with("index", "0").with("share", share);

            // Act
            let outcome = shell.run_with(RESIZE_PANE, &arguments);
            let smaller_of =
                |shown: &mut GroupShell| window_size(shown, side).ok().zip(documents_size(shown, side)).map(|(pane, documents)| pane.min(documents));
            let in_large_window = smaller_of(&mut shell);
            shell.window.simulate_resize(size(px(300.0), px(300.0)));
            shell.window.run_until_parked();
            let in_small_window = smaller_of(&mut shell);

            // Assert
            let case = format!("{side:?}, {share}");
            assert_eq!(outcome, CommandOutcome::Completed, "{case}");
            assert!(in_large_window.is_some_and(|size| if is_least { (size - LEAST).abs() < 0.1 } else { size >= LEAST - 0.1 }), "{case}: {in_large_window:?}");
            assert!(in_small_window.is_some_and(|size| (size - LEAST).abs() < 0.1), "{case}: {in_small_window:?} in a small main window");
        }
    }
}
