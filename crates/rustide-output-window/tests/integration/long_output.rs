//! Integration tests for very long texts, very long lines and unusual characters in [`rustide_output_window::OutputWindow`] (OUTPUT-040 to OUTPUT-045).

use std::{cell::Cell, rc::Rc};

use gpui::{Modifiers, Window};
use rustide_user_interface::shown_text;
use rustide_workspace::{OutputLimits, Severity};
use serde_json::json;

use crate::output_window_shell::{OutputWindowShell, TEXT_AREA, message, numbered, plain};

/// Returns how many lines are laid out at the end, a hundred lines above it and at the start of the text in `shell`.
fn laid_out(shell: &mut OutputWindowShell) -> [usize; 3] {
    let at_the_end = shell.drawn_lines().len();
    shell.turn_wheel(100.0);
    let in_between = shell.drawn_lines().len();
    shell.press("ctrl-home");
    [at_the_end, in_between, shell.drawn_lines().len()]
}

/// Covers OUTPUT-040 and BUILDBASE-030: as many lines are laid out of a million as of two hundred, wherever the user is.
#[test]
fn render_when_there_are_a_million_lines_should_lay_out_the_visible_ones_only() {
    // Arrange
    let (mut short, _short_output) = OutputWindowShell::with_lines(numbered(200)).expect("the shell can be set up");
    let (mut long, _long_output) = OutputWindowShell::with_lines(numbered(1_000_000)).expect("the shell can be set up");
    let last = long.wholly_visible_lines().last().copied();

    // Act
    let (of_few, of_many) = (laid_out(&mut short), laid_out(&mut long));

    // Assert
    let visible = long.wholly_visible_lines().len();
    assert_eq!((last, long.drawn_lines().first()), (Some(999_999), Some(&0)), "the end and the start were not reached");
    for (few, many) in of_few.into_iter().zip(of_many) {
        assert!(many > 0 && many.abs_diff(few) <= 2, "{many} lines are laid out of a million, and {few} of two hundred");
        assert!(many <= visible + 10, "{many} lines are laid out while {visible} are visible");
    }
    for far_away in [100_000, 500_000, 999_999] {
        assert_eq!(long.row(far_away), None, "line {far_away} is laid out while the start is visible");
    }
}

/// Covers OUTPUT-041: however often something is written, the window hears of it at most once for a frame.
#[test]
fn observe_when_text_arrives_many_times_between_two_frames_should_be_told_once() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines(numbered(10)).expect("the shell can be set up");
    let count = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&count);
    let view = shell.view.clone();
    let _subscription = shell.context.update(|app| app.observe(&view, move |_, _| counted.set(counted.get() + 1)));
    // A blinking caret would be a reason of its own to draw.
    shell.window.update(Window::blur);
    shell.settle();
    count.set(0);

    // Act
    for _ in 0..100 {
        output.append(numbered(1_000));
        shell.context.run_until_parked();
    }
    let told = count.get();
    shell.settle();

    // Assert
    assert!(told <= 2, "the window was told {told} times");
    assert_eq!(shell.number("lineCount"), Some(100_010));
    assert_eq!(shell.wholly_visible_lines().last(), Some(&100_009));
}

/// Covers OUTPUT-042: while the user reads, removing older lines moves nothing on the screen, and the caret and the box of the opened message stay with their
/// lines. When the lines being read are removed themselves, the window goes on with those that are left.
#[test]
fn render_when_old_lines_are_removed_while_the_user_reads_should_keep_the_screen_still() {
    // Arrange
    let limit = OutputLimits::default().maximum_line_count;
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    let path = shell.write_file("Customer.txt", "one\ntwo\nthree\n").expect("the file can be written");
    let output = shell.register("Build").expect("the name is new");
    let opened_line = limit - 250;
    output.append(numbered(opened_line));
    output.append([message("the message", Severity::Error, &path, 2, None)]);
    output.append(numbered(249));
    shell.settle();
    shell.run("output.go-to-message", &[("line", &opened_line.to_string())]);
    shell.show();
    shell.turn_wheel(100.0);
    let first = shell.wholly_visible_lines().first().copied().expect("lines are visible");
    shell.click_text((first + 1, 3), Modifiers::none());
    let seen = |drawn: &mut OutputWindowShell| {
        let visible = drawn.wholly_visible_lines();
        let rows: Vec<_> = visible.into_iter().map(|line| (drawn.line_text(line), drawn.row(line))).collect();
        let text_at = |line: Option<usize>| line.and_then(|index| drawn.line_text(index));
        (rows, text_at(drawn.caret().map(|(line, _)| line)), text_at(drawn.number("openedLine")))
    };
    let before = seen(&mut shell);

    // Act
    output.append(numbered(5_000));
    shell.settle();
    let after_some = (seen(&mut shell), shell.number("removedLineCount"), shell.line_text(0));
    output.append(numbered(limit));
    shell.settle();

    // Assert
    assert_eq!(before.2.as_deref(), Some("the message"));
    assert!(!before.0.is_empty(), "nothing is visible");
    let removed = after_some.1.unwrap_or_default();
    assert!(removed >= 5_000, "{removed} lines were removed");
    assert!(after_some.2.is_some_and(|notice| notice.contains(&removed.to_string())), "the first line does not say how many lines are missing");
    assert_eq!(after_some.0, before);
    assert!(!shell.wholly_visible_lines().is_empty(), "nothing is visible after the lines being read were removed");
    assert_eq!(shell.field("openedLine"), json!(null), "the opened message was removed");
}

/// Covers OUTPUT-043: of a line of megabytes only the visible part is laid out, at its start and at its end, and all of it can be selected.
#[test]
fn render_when_a_line_is_megabytes_long_should_lay_out_its_visible_part_only() {
    // Arrange
    const LENGTH: usize = 3_000_000;
    let (mut shell, _output) = OutputWindowShell::with_lines([plain("short"), plain(&"x".repeat(LENGTH))]).expect("the shell can be set up");
    let area_width = shell.bounds(TEXT_AREA).size.width;
    shell.click_text((1, 0), Modifiers::none());

    // Act
    let width_at_the_start = shell.text_bounds(1).map(|text| text.size.width);
    shell.press("end");
    let (at_the_end, width_at_the_end) = (shell.caret(), shell.text_bounds(1).map(|text| text.size.width));
    let is_caret_in_view = shell.is_caret_painted();
    shell.press("shift-home");

    // Assert
    assert!(width_at_the_start.is_some_and(|width| width < area_width * 2.0), "{width_at_the_start:?} of the line are laid out at its start");
    assert!(width_at_the_end.is_some_and(|width| width < area_width * 2.0), "{width_at_the_end:?} of the line are laid out at its end");
    assert_eq!(at_the_end, Some((1, LENGTH)));
    assert!(is_caret_in_view, "the end of the line did not scroll into view");
    assert_eq!(shell.copy().len(), LENGTH);
}

/// Covers OUTPUT-045: a tab goes to the next multiple of four columns, and any other control character takes one column. Copying gives the text as it was
/// written (OUTCOLOR-004).
#[test]
fn click_text_when_the_line_has_tabs_and_control_characters_should_find_the_character_at_that_column() {
    let cases = [("\tb", 4, 1), ("a\tb", 4, 2), ("abc\tb", 4, 4), ("abcd\tb", 8, 5), ("a\t\tb", 8, 3), ("a\u{1}b", 2, 2), ("\u{7f}\u{8}b", 2, 2)];
    for (text, column, character) in cases {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines([plain("a plain line"), plain(text)]).expect("the shell can be set up");

        // Act
        shell.click_text((1, column), Modifiers::none());

        // Assert
        assert_eq!(shell.caret(), Some((1, character)), "text: {text:?}");
        shell.press("home shift-end");
        assert_eq!(shell.copy(), text, "text: {text:?}");
    }
}

/// Covers OUTPUT-045 and OUTPUT-043: a control character is shown as the editor shows it, as one replacement character, and a tab as the spaces to its next
/// stop; of a long line only the columns asked for are shown.
#[test]
fn shown_text_when_the_line_has_tabs_and_control_characters_should_show_them_as_the_editor_does() {
    let replaced = "\u{fffd}";
    let cases = [
        ("a\u{1}c", 0..100, format!("a{replaced}c")),
        ("\u{1}\u{8}\u{7f}\u{85}", 0..100, replaced.repeat(4)),
        ("a\tb", 0..100, "a   b".to_owned()),
        ("\u{1}\tb", 0..100, format!("{replaced}   b")),
        ("a\tb", 2..4, "  ".to_owned()),
        ("ab\u{1}cd", 2..4, format!("{replaced}c")),
        ("é𝄞 text", 0..4, "é𝄞 t".to_owned()),
        ("text", 4..10, String::new()),
        ("", 0..10, String::new()),
    ];
    for (text, columns, expected) in cases {
        // Act
        let shown = shown_text(text, columns.clone());

        // Assert
        assert_eq!(shown, expected, "text: {text:?}, columns: {columns:?}");
    }
}

/// Covers OUTPUT-045: what is laid out of a line is what is shown of it, with a column for a control character.
#[test]
fn render_when_the_text_has_a_control_character_should_give_it_a_column() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines([plain("a\u{1}\u{7f}d"), plain("abcd")]).expect("the shell can be set up");

    // Act
    let widths = [0, 1].map(|line| shell.text_bounds(line).map(|bounds| bounds.size.width));

    // Assert
    assert!(widths.iter().all(Option::is_some), "a line is not drawn");
    assert_eq!(widths.first(), widths.last());
}
