//! Integration tests for the comparison in the question dialog without the mouse, and for what it says while there is nothing to go through (FILECMD-043,
//! QUESTION-025).

use std::{
    cmp::Ordering,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};
use rustide_commands::CommandOrigin;
use rustide_text::{TextEncoding, TextSnapshot, TextVersion};
use rustide_user_interface::{ComparedContent, ComparedVersion, ListScrollBar, PreparedQuestion, Question, QuestionService, VersionComparison};

use crate::{
    asked_questions::{DELETE, is_question_open, question_of, question_state},
    file_command_shell::FileCommandShell,
};

/// Long enough for a question to come by itself (QUESTION-040).
const QUIET: Duration = Duration::from_secs(60);

/// Returns a version with `content`.
fn version(content: ComparedContent) -> ComparedVersion {
    ComparedVersion { heading: "A version".into(), modified: SystemTime::UNIX_EPOCH, size: 12, content }
}

/// Returns a version with the text `text`.
fn text_version(text: &str) -> ComparedVersion {
    version(ComparedContent::Text { text: TextSnapshot::new(text, TextVersion::default()), encoding: TextEncoding::Utf8 })
}

/// Opens the dialog with `left` and `right`, and returns the shell and the dialog's window.
///
/// # Errors
///
/// Returns why it did not open.
fn open(left: ComparedVersion, right: ComparedVersion) -> Result<(FileCommandShell, VisualTestContext), String> {
    let mut shell = FileCommandShell::new()?;
    let mut main = shell.open_window();
    shell.context.update(|app| QuestionService::register(app, DELETE)).map_err(|error| error.to_string())?;
    let before = shell.context.windows();
    let comparison = VersionComparison { path: PathBuf::from("Shelf.cs"), number: 1, count: 1, left, right };
    let question = Question { origin: CommandOrigin::Rustide, ..question_of(&DELETE) };
    shell
        .context
        .update(|app| QuestionService::ask_when_quiet(app, DELETE.id, |_| Some(PreparedQuestion::new(question, |_, _| {}).with_comparison(comparison))))
        .map_err(|error| error.to_string())?;
    main.update(|window, _| window.activate_window());
    shell.context.executor().advance_clock(QUIET);
    shell.context.run_until_parked();
    let handle = shell.context.windows().into_iter().find(|handle| !before.contains(handle)).ok_or("no window opened")?;
    let dialog = VisualTestContext::from_window(handle, &shell.context);
    dialog.run_until_parked();
    Ok((shell, dialog))
}

/// Presses `keys` in `dialog`.
fn press(dialog: &mut VisualTestContext, keys: &str) {
    dialog.simulate_keystrokes(keys);
    dialog.run_until_parked();
}

/// Returns `count` lines of which each is longer than the dialog is wide.
fn long_lines(count: usize) -> String {
    (0..count).flat_map(|line| [line.to_string(), " wide".repeat(100), "\n".to_owned()]).collect()
}

/// Covers QUESTION-025: Tab reaches the buttons for the differences and then the two sides, which the keys scroll in both directions.
#[test]
fn simulate_keystrokes_when_the_sides_have_the_focus_should_scroll_both() {
    // Arrange
    let (shell, mut dialog) = open(text_version(&long_lines(300)), text_version(&format!("{}x", long_lines(300)))).expect("the dialog opens");
    press(&mut dialog, "shift-tab shift-tab shift-tab");
    let place = |drawn: &mut VisualTestContext, selector: &'static str| drawn.debug_bounds(selector);
    press(&mut dialog, "home");
    let start = place(&mut dialog, "comparison-left-text-3").expect("the line is drawn");

    for (keys, (across, down)) in [
        ("down down up", (Ordering::Equal, Ordering::Less)),
        ("right", (Ordering::Less, Ordering::Equal)),
        ("right left", (Ordering::Equal, Ordering::Equal)),
        ("pagedown pageup", (Ordering::Equal, Ordering::Equal)),
    ] {
        // Act
        press(&mut dialog, keys);

        // Assert
        let [left, right] = ["comparison-left-text-3", "comparison-right-text-3"].map(|selector| place(&mut dialog, selector));
        let moved = left.map(|now| (now.left().partial_cmp(&start.left()), now.top().partial_cmp(&start.top())));
        assert_eq!(moved, Some((Some(across), Some(down))), "{keys}: {start:?}, {left:?}");
        assert_eq!(left.map(|bounds| bounds.top()), right.map(|bounds| bounds.top()), "{keys}");
        press(&mut dialog, "home");
    }
    press(&mut dialog, "end");
    assert!(place(&mut dialog, "comparison-left-text-3").is_none(), "the line is out of sight");
    assert!(is_question_open(&shell.context));
}

/// Covers FILECMD-043: Ctrl+C without a mark leaves the clipboard alone, and dragging below the sides scrolls them, so that more can be marked.
#[test]
fn simulate_mouse_move_when_text_is_marked_below_the_sides_should_scroll() {
    // Arrange
    let (shell, mut dialog) = open(text_version(&long_lines(300)), text_version(&long_lines(300))).expect("the dialog opens");
    press(&mut dialog, "ctrl-c");
    let copied_before = shell.context.read_from_clipboard();
    let side = dialog.debug_bounds("comparison-right").expect("the side is drawn");
    let first = dialog.debug_bounds("comparison-right-text-0").expect("the first line is drawn");

    // Act
    dialog.simulate_mouse_down(point(first.left(), first.center().y), MouseButton::Left, Modifiers::none());
    for step in 1..=3_u8 {
        dialog.simulate_mouse_move(point(side.center().x, side.bottom() + px(f32::from(step))), Some(MouseButton::Left), Modifiers::none());
        dialog.run_until_parked();
    }
    dialog.simulate_mouse_up(point(side.center().x, side.bottom()), MouseButton::Left, Modifiers::none());
    let scrolled = dialog.debug_bounds("comparison-right-text-5").expect("the line is drawn");
    press(&mut dialog, "ctrl-c");

    // Assert
    assert!(copied_before.is_none());
    assert!(scrolled.top() < first.top() + px(5.0) * f32::from(first.size.height), "{scrolled:?}");
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert!(copied.starts_with("0 wide") && copied.lines().count() > 3, "{} lines", copied.lines().count());
}

/// Covers FILECMD-043: without two texts there is nothing to go through, so the buttons and keys for differences do nothing.
#[test]
fn simulate_keystrokes_when_nothing_is_compared_should_stay() {
    for (left, right) in [(text_version("a"), text_version("a")), (text_version("a"), version(ComparedContent::NotShown { reason: "No text.".into() }))] {
        // Arrange
        let (shell, mut dialog) = open(left, right).expect("the dialog opens");
        let before = question_state(&shell.context);

        // Act
        press(&mut dialog, "f8 shift-f8");
        let next = dialog.debug_bounds("comparison-next").expect("the button is drawn");
        dialog.simulate_click(next.center(), Modifiers::none());
        dialog.run_until_parked();

        // Assert
        assert_eq!(question_state(&shell.context), before);
    }
}

/// Covers FILECMD-043: lines that are longer than a side is wide can be scrolled to with the mouse on either side, and the scroll bar for that is there only
/// then.
#[test]
fn simulate_mouse_move_when_the_thumb_below_a_side_is_dragged_should_scroll_both_to_the_side() {
    for (text, is_long) in [("short".to_owned(), false), (" wide".repeat(100), true)] {
        // Arrange
        let (_shell, mut dialog) = open(text_version(&text), text_version(&format!("{text}x"))).expect("the dialog opens");
        let bars = ["comparison-left-side-scroll-bar", "comparison-right-side-scroll-bar"].map(|selector| dialog.debug_bounds(selector));
        assert_eq!(bars.map(|bar| bar.is_some()), [is_long, is_long], "{text}");
        let Some(bar) = bars.first().copied().flatten() else { continue };
        let start = dialog.debug_bounds("comparison-right-text-0").expect("the line is drawn");

        // Act
        // The thumb begins behind the arrow at the end of the bar.
        let from = point(bar.left() + px(ListScrollBar::WIDTH + 5.0), bar.center().y);
        dialog.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        dialog.simulate_mouse_move(point(from.x + px(40.0), from.y), Some(MouseButton::Left), Modifiers::none());
        dialog.simulate_mouse_up(point(from.x + px(40.0), from.y), MouseButton::Left, Modifiers::none());
        dialog.run_until_parked();

        // Assert
        let [left, right] = ["comparison-left-text-0", "comparison-right-text-0"].map(|selector| dialog.debug_bounds(selector).map(|bounds| bounds.left()));
        assert!(right.is_some_and(|moved| moved < start.left()), "{start:?}, {right:?}");
        let sides = ["comparison-left", "comparison-right"].map(|selector| dialog.debug_bounds(selector).map(|bounds| bounds.left()));
        let distances = [(left, sides[0]), (right, sides[1])].map(|(line, side)| line.zip(side).map(|(inner, outer)| inner - outer));
        assert_eq!(distances[0], distances[1], "both sides scroll together");
    }
}
