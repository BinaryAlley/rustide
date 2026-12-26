//! Integration tests for breakpoints as the editor shows them: the margin, the marks, the bar and the menu of the dot (BREAKPOINT-001, BREAKPOINT-010,
//! BREAKPOINT-011, BREAKPOINT-014, BREAKPOINT-015, BREAKPOINT-020, BREAKPOINT-057).

use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext};
use rustide_editor_view::ComparisonWithFile;
use rustide_text::TextEncoding;
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART, draw, painted_count};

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

/// Closes the tab of the file with [`CART`] and compares the file with `earlier`, so that it is only at the right of the comparison.
///
/// # Errors
///
/// Returns why there is no comparison.
fn compare_cart(shell: &BreakpointsShell, window: &mut VisualTestContext, earlier: &str) -> Result<(), String> {
    shell.run("file.close", &[]);
    let comparison = ComparisonWithFile {
        file: shell.cart(),
        earlier_path: shell.cart(),
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    shell.context.update(|app| comparison.open(app))?;
    draw(window);
    Ok(())
}

/// Covers COMPARE-049: a document that is only at the right of a comparison has its breakpoints there, once, and a click in the margin beside it sets one. The
/// margin of the earlier text, whose lines are others, takes no click.
#[test]
fn margin_when_the_file_is_in_a_comparison_should_set_and_mark_its_breakpoints() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 7);
    compare_cart(&shell, &mut window, "class Cart\n{\n}\n").expect("the comparison opens");
    let there_before = (window.debug_bounds("editor-mark-icon-7").is_some(), look(&mut window));

    // Act
    let beside_right = margin(&mut window);
    press(&mut window, beside_right, MouseButton::Left);
    let set = (shell.lines(), look(&mut window));
    let beside_left = Point { x: beside_right.x - gpui::px(760.0), y: beside_right.y };
    press(&mut window, beside_left, MouseButton::Left);

    // Assert
    assert_eq!(there_before, (true, (false, 1, 0)));
    assert_eq!(set, (vec![(5, true), (7, true)], (true, 2, 0)));
    assert_eq!(shell.lines(), [(5, true), (7, true)]);
}

/// Covers COMPARE-055: the row that stands for folded lines has one dot when breakpoints are in them, and none when they are gone. The row takes no click for
/// one.
#[test]
fn marks_when_the_line_is_folded_in_a_comparison_should_have_their_dot_beside_the_row() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    compare_cart(&shell, &mut window, CART).expect("the comparison opens");
    let dots = |shown: &mut VisualTestContext| {
        draw(shown);
        [1, 5, 7].map(|line| shown.debug_bounds(format!("editor-mark-icon-{line}").leak()).is_some())
    };

    // Act
    shell.run("comparison.toggle-summary", &[]);
    let without = dots(&mut window);
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    shell.run_at("debug.set-breakpoint", &shell.cart(), 7);
    let folded = dots(&mut window);
    let takes_click = window.debug_bounds("editor-indicator-margin-1").is_some();
    shell.run("comparison.toggle-summary", &[]);

    // Assert
    assert_eq!((without, folded, takes_click), ([false; 3], [true, false, false], false));
    assert_eq!(dots(&mut window), [false, true, true], "each line has its own again");
}

/// Covers COMPARE-046 and COMPARE-049: the command that names no place takes the line of the caret at the right of a comparison, and none while the earlier
/// text has the keyboard.
#[test]
fn toggle_breakpoint_when_a_comparison_is_active_should_take_the_caret_at_the_right() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    compare_cart(&shell, &mut window, &CART.replace("count();", "other();")).expect("the comparison opens");

    // Act
    shell.run("debug.toggle-breakpoint", &[]);
    let at_right = shell.lines();
    shell.run("comparison.switch-side", &[]);
    shell.run("debug.toggle-breakpoint", &[]);

    // Assert
    assert_eq!(at_right, [(5, true)]);
    assert_eq!(shell.lines(), at_right, "the earlier text has no breakpoints");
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
