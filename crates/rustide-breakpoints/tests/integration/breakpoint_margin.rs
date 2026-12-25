//! Integration tests for breakpoints as the editor shows them: the margin, the marks, the bar and the menu of the dot (BREAKPOINT-001, BREAKPOINT-010,
//! BREAKPOINT-011, BREAKPOINT-014, BREAKPOINT-015, BREAKPOINT-020, BREAKPOINT-057).

use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext};
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, draw, painted_count};

/// Longer than the pointer has to rest until the bar opens.
const BAR_WAIT: Duration = Duration::from_secs(2);

/// Returns the middle of the margin beside line 5, on which `count();` stands.
fn margin(window: &mut VisualTestContext) -> Point<Pixels> {
    window.debug_bounds("editor-indicator-margin-5").map_or_default(|bounds| bounds.center())
}

/// Presses `button` at `position` and lets go of it.
fn press(window: &mut VisualTestContext, position: Point<Pixels>, button: MouseButton) {
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button, click_count: 1, first_mouse: false });
    window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button, click_count: 1 });
    draw(window);
}

/// Returns whether the dot beside line 5 is drawn, how many statements have the fill, and how many have the fill of the caret's line.
fn look(window: &mut VisualTestContext) -> (bool, usize, usize) {
    draw(window);
    let has_dot = window.debug_bounds("editor-mark-icon-5").is_some();
    (has_dot, painted_count(window, |colors| colors.breakpoint_fill), painted_count(window, |colors| colors.breakpoint_caret_fill))
}

/// Covers BREAKPOINT-001, BREAKPOINT-010 and BREAKPOINT-014: a click in the margin sets a breakpoint with its dot, its fill and its mark in the scroll bar, and
/// one on the dot removes it.
#[test]
fn margin_when_it_is_clicked_should_set_the_breakpoint_and_remove_it() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = look(&mut window);

    // Act
    let position = margin(&mut window);
    press(&mut window, position, MouseButton::Left);
    let set = (shell.lines(), look(&mut window), painted_count(&mut window, |colors| colors.breakpoint_scroll_bar));
    press(&mut window, position, MouseButton::Left);
    let removed = (shell.lines(), look(&mut window), painted_count(&mut window, |colors| colors.breakpoint_scroll_bar));

    // Assert
    assert_eq!(before, (false, 0, 0));
    assert_eq!(set, (vec![(5, true)], (true, 1, 0), 1));
    assert_eq!(removed, (Vec::new(), (false, 0, 0), 0));
}

/// Covers BREAKPOINT-010, BREAKPOINT-011 and BREAKPOINT-057: the fill is another one in the line of the caret, and gone when the breakpoint is disabled or the
/// statements are not highlighted, while the dot stays.
#[test]
fn marks_when_the_caret_the_breakpoint_or_the_setting_changes_should_follow() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);

    // Act
    shell.put_caret("count");
    let at_caret = look(&mut window);
    shell.put_caret("done");
    let away = look(&mut window);
    shell.run_at("debug.disable-breakpoint", &shell.cart(), 5);
    let disabled = look(&mut window);
    shell.run_at("debug.enable-breakpoint", &shell.cart(), 5);
    shell.choose_setting("debug.highlight-statements", json!(false));
    let not_highlighted = look(&mut window);

    // Assert
    assert_eq!(at_caret, (true, 0, 1));
    assert_eq!(away, (true, 1, 0));
    assert_eq!(disabled, (true, 0, 0));
    assert_eq!(not_highlighted, (true, 0, 0));
}

/// Covers BREAKPOINT-010 and BREAKPOINT-018: a breakpoint that was there before its file was opened is marked, and its mark moves with the text.
#[test]
fn marks_when_the_file_is_opened_later_should_be_there_and_move_with_the_text() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    let mut window = shell.open_window();
    let opened = look(&mut window);

    // Act
    shell.put_caret("class");
    shell.run("editor.insert-text", &[("text", "\n")]);
    let moved = look(&mut window);

    // Assert
    assert_eq!(opened, (true, 1, 0));
    assert_eq!(moved, (false, 1, 0));
    assert!(window.debug_bounds("editor-mark-icon-6").is_some());
    assert_eq!(shell.lines(), [(6, true)]);
}

/// Covers BREAKPOINT-015: with the pointer on the dot the bar opens, and its link disables the breakpoint.
#[test]
fn bar_when_the_pointer_rests_on_the_dot_should_open_and_disable_the_breakpoint() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    draw(&mut window);
    let position = margin(&mut window);

    // Act
    window.simulate_mouse_move(position, None, Modifiers::none());
    shell.context.executor().advance_clock(BAR_WAIT);
    draw(&mut window);
    let is_open =
        ["breakpoint-bar", "breakpoint-bar-Settings", "breakpoint-bar-Disable", "breakpoint-bar-line-0"].map(|part| window.debug_bounds(part).is_some());
    let link = window.debug_bounds("breakpoint-bar-Disable").map_or_default(|bounds| bounds.center());
    window.simulate_mouse_move(link, None, Modifiers::none());
    window.simulate_click(link, Modifiers::none());
    draw(&mut window);

    // Assert
    assert_eq!(is_open, [true; 4]);
    assert_eq!(shell.lines(), [(5, false)]);
}

/// Covers BREAKPOINT-020 and BREAKPOINT-100: a right click opens the menu of the dot, or beside a line without a breakpoint the one that inserts one.
#[test]
fn menu_when_the_margin_is_right_clicked_should_be_that_of_the_dot_or_of_the_empty_line() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let position = margin(&mut window);
    let is_open = |shown: &BreakpointsShell| shown.state("shell.documents").pointer("/documents/0/state/isContextMenuOpen").and_then(Value::as_bool);

    // Act
    press(&mut window, position, MouseButton::Right);
    let empty_line = (is_open(&shell), shell.lines());
    window.simulate_keystrokes("down down down enter");
    draw(&mut window);
    let inserted = (is_open(&shell), shell.lines(), shell.breakpoints().first().and_then(|entry| entry.get("isDisabledOnceHit").cloned()));
    press(&mut window, position, MouseButton::Right);
    let dot = (is_open(&shell), shell.lines());
    window.simulate_keystrokes("down enter");
    draw(&mut window);

    // Assert
    assert_eq!(empty_line, (Some(true), Vec::new()), "a right click alone changes nothing");
    assert_eq!(inserted, (Some(false), vec![(5, true)], Some(json!(true))), "the third row inserts a temporary breakpoint");
    assert_eq!(dot, (Some(true), vec![(5, true)]));
    assert_eq!(shell.lines(), [], "the first row of the menu of the dot deletes it");
}
