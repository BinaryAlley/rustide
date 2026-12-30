//! Integration tests for [`rustide_output_window::OutputWindow`] following the end of the text (OUTPUT-020 to OUTPUT-023).

use gpui::{Modifiers, MouseButton, point, px};
use rustide_user_interface::ActiveTheme;
use serde_json::json;

use crate::output_window_shell::{OutputWindowShell, SCROLL_BAR, SCROLL_THUMB, numbered, plain};

/// What the user does in the window.
type Step = fn(&mut OutputWindowShell);

/// Returns the first line that is wholly visible.
fn first_line(shell: &mut OutputWindowShell) -> usize {
    shell.wholly_visible_lines().first().copied().unwrap_or_default()
}

/// Covers OUTPUT-020: each time lines arrive, the last one is in view.
#[test]
fn render_when_lines_arrive_at_the_end_should_keep_the_last_one_in_view() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    let output = shell.register("Build").expect("the name is new");
    let mut line_count = 0;

    for added in [1, 2, 200, 1, 5_000] {
        // Act
        output.append(numbered(added));
        shell.settle();

        // Assert
        line_count += added;
        let visible = shell.wholly_visible_lines();
        assert_eq!(visible.last(), Some(&(line_count - 1)), "after {added} more lines: {visible:?}");
        assert_eq!(shell.field("isFollowing"), json!(true), "after {added} more lines");
    }
}

/// Covers OUTPUT-021: whatever moves the user away from the end stops the following, and then no arriving line moves what is on the screen.
#[test]
fn render_when_the_user_moved_should_stop_following_and_keep_the_screen_still() {
    let steps: [(&str, Step); 7] = [
        ("scrolling up", |shell| shell.turn_wheel(3.0)),
        ("clicking", |shell| {
            let line = first_line(shell) + 1;
            shell.click_text((line, 2), Modifiers::none());
        }),
        ("clicking the last line", |shell| shell.click_text((199, 2), Modifiers::none())),
        ("selecting", |shell| {
            let line = first_line(shell) + 1;
            shell.drag((line, 0), (line + 1, 3));
        }),
        ("an arrow key", |shell| shell.press("up")),
        ("selecting with a key", |shell| shell.press("shift-up")),
        ("selecting everything", |shell| shell.press("ctrl-a")),
    ];

    for (name, step) in steps {
        // Arrange
        let (mut shell, output) = OutputWindowShell::with_lines(numbered(200)).expect("the shell can be set up");
        let was_following = shell.field("isFollowing");

        // Act
        step(&mut shell);
        let is_following = shell.field("isFollowing");
        let drawn = shell.drawn_lines();
        let rows: Vec<_> = drawn.into_iter().map(|line| (line, shell.row(line))).collect();
        let left = (shell.number("firstVisibleLine"), shell.caret());
        output.append(numbered(300));
        shell.settle();

        // Assert
        assert_eq!((was_following, is_following), (json!(true), json!(false)), "{name}");
        assert_eq!((shell.number("firstVisibleLine"), shell.caret()), left, "{name}");
        assert_eq!(shell.field("isFollowing"), json!(false), "{name}");
        assert!(!rows.is_empty(), "{name}: nothing is drawn");
        for (line, row) in rows {
            assert_eq!(shell.row(line), row, "{name}: line {line} moved");
        }
    }
}

/// Covers OUTPUT-022: Ctrl+End, and scrolling down to the last line, follow again.
#[test]
fn render_when_the_user_returns_to_the_end_should_follow_again() {
    let steps: [(&str, Step); 2] = [("Ctrl+End", |shell| shell.press("ctrl-end")), ("scrolling", |shell| shell.turn_wheel(-100_000.0))];

    for (name, step) in steps {
        // Arrange
        let (mut shell, output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
        shell.press("ctrl-home");
        output.append(numbered(1_000));
        shell.settle();
        let away = (shell.field("isFollowing"), shell.number("firstVisibleLine"));

        // Act
        step(&mut shell);
        let visible = shell.wholly_visible_lines();
        output.append(numbered(1_000));
        shell.settle();

        // Assert
        assert_eq!(away, (json!(false), Some(0)), "{name}");
        assert_eq!(visible.last(), Some(&1_999), "{name}: {visible:?}");
        assert_eq!(shell.field("isFollowing"), json!(true), "{name}");
        assert_eq!(shell.wholly_visible_lines().last(), Some(&2_999), "{name}");
    }
}

/// Covers OUTPUT-022: scrolling down, but not as far as the last line, does not follow.
#[test]
fn turn_wheel_when_the_last_line_is_not_reached_should_not_follow() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
    shell.press("ctrl-home");

    // Act
    shell.turn_wheel(-100.0);

    // Assert
    let first = shell.number("firstVisibleLine").expect("the state says which line is first");
    assert!(first > 0 && first < 900, "the first visible line is {first}");
    assert_eq!(shell.field("isFollowing"), json!(false));
}

/// Covers OUTPUT-004, OUTPUT-021 and OUTPUT-022: the scroll bar is as wide as the editor's, its thumb is at the end while the window follows, and dragging it
/// away and back stops the following and starts it again.
#[test]
fn scroll_thumb_when_dragged_should_scroll_stop_the_following_and_start_it_again_at_the_end() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(1_000)).expect("the shell can be set up");
    let (bar, arrow, thumb) = (shell.bounds(SCROLL_BAR), shell.bounds("output-vertical-scroll-arrow-down"), shell.bounds(SCROLL_THUMB));
    let expected_width = shell.context.read(|app| ActiveTheme::of(app).metrics.editor_scroll_bar_width);
    let mut drag_to = |position| {
        let grabbed = shell.bounds(SCROLL_THUMB).center();
        shell.window.simulate_mouse_down(grabbed, MouseButton::Left, Modifiers::none());
        shell.window.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
        shell.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        shell.window.run_until_parked();
        (shell.number("firstVisibleLine"), shell.field("isFollowing"), shell.wholly_visible_lines().last().copied())
    };

    // Act
    let at_the_top = drag_to(point(bar.center().x, bar.top()));
    let at_the_end = drag_to(point(bar.center().x, bar.bottom()));

    // Assert
    assert_eq!(bar.size.width, px(expected_width.get()));
    assert!((thumb.bottom() - arrow.top()).abs() <= px(1.0), "the thumb is not at the end: {thumb:?} above {arrow:?}");
    assert_eq!((at_the_top.0, at_the_top.1), (Some(0), json!(false)));
    assert_eq!((at_the_end.1, at_the_end.2), (json!(true), Some(999)));
}

/// Covers OUTPUT-023.
#[test]
fn render_when_the_output_was_emptied_should_follow_again() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines(numbered(500)).expect("the shell can be set up");
    shell.press("ctrl-home");
    let was_following = shell.field("isFollowing");

    // Act
    drop(output.clear());
    output.append(numbered(300));
    shell.settle();

    // Assert
    assert_eq!(was_following, json!(false));
    assert_eq!(shell.field("isFollowing"), json!(true));
    assert_eq!(shell.wholly_visible_lines().last(), Some(&299));
}

/// Covers OUTPUT-061 and AGENTS.md rule 63: an agent that reads, a part far away as well, changes nothing.
#[test]
fn output_text_when_read_should_not_stop_the_following_or_scroll() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines(numbered(5_000)).expect("the shell can be set up");
    let before = (shell.number("firstVisibleLine"), shell.drawn_lines());

    // Act
    let read = shell.line_text(3);
    shell.settle();

    // Assert
    assert_eq!(read.as_deref(), Some("line 3"));
    assert_eq!((shell.number("firstVisibleLine"), shell.drawn_lines()), before);
    output.append([plain("the last one")]);
    shell.settle();
    assert_eq!(shell.wholly_visible_lines().last(), Some(&5_000));
}
