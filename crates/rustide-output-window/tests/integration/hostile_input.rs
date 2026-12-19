//! Hostile-input tests for [`rustide_output_window::OutputWindow`]: whatever a tool writes, and whatever the user does with it, the window stays usable.

use gpui::{Modifiers, point};
use proptest::{
    collection,
    prelude::ProptestConfig,
    prop_assert, prop_oneof, proptest,
    sample::select,
    strategy::{Just, Strategy},
    test_runner::TestCaseError,
};
use serde_json::json;

use crate::output_window_shell::{OutputWindowShell, TEXT_AREA, plain};

/// The keys that the window handles, with Enter, which can open something.
const KEYS: [&str; 22] = [
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "pageup",
    "pagedown",
    "ctrl-left",
    "ctrl-right",
    "ctrl-home",
    "ctrl-end",
    "shift-left",
    "shift-right",
    "shift-up",
    "shift-down",
    "shift-home",
    "shift-end",
    "ctrl-shift-left",
    "ctrl-shift-right",
    "ctrl-a",
    "enter",
];

/// Returns texts of lines with characters that are easily miscounted: of several bytes, several columns or none, from right to left, and for control.
fn texts() -> impl Strategy<Value = String> {
    let pieces = prop_oneof![
        Just("word"),
        Just(" "),
        Just("\t"),
        Just("\n"),
        Just("\r"),
        Just("\u{0}"),
        Just("\u{1b}[31m"),
        Just("\u{1b}"),
        Just("\u{7f}"),
        Just("\u{85}"),
        Just("\u{2028}"),
        Just("é"),
        Just("e\u{301}"),
        Just("𝄞"),
        Just("漢字"),
        Just("👩\u{200d}💻"),
        Just("\u{202e}"),
        Just("\u{5e9}\u{5dc}"),
        Just("\u{feff}"),
        Just("{\"json\": 1}"),
    ];
    collection::vec(pieces, 0..30).prop_map(|parts| parts.concat())
}

/// Checks that the caret is in a line that exists, and that lines are drawn when there are any.
///
/// # Errors
///
/// Returns what is wrong.
fn check(shell: &mut OutputWindowShell, step: &str) -> Result<(), TestCaseError> {
    let line_count = shell.number("lineCount").unwrap_or_default();
    prop_assert!(line_count == 0 || !shell.drawn_lines().is_empty(), "{step}: nothing is drawn of {line_count} lines");
    let Some((line, character)) = shell.caret() else { return Ok(()) };
    let length = shell.line_text(line).map_or(0, |text| text.chars().count());
    prop_assert!(line < line_count.max(1) && character <= length, "{step}: the caret is at {line}, {character} of {line_count} lines, where {length} are");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Covers OUTPUT-030, OUTPUT-043 and OUTPUT-045.
    #[test]
    fn render_when_the_text_is_arbitrary_should_keep_the_caret_in_it(
        written in collection::vec(texts(), 1..8),
        keys in collection::vec(select(KEYS.as_slice()), 0..12),
        (across, down) in (0.0_f32..1.0, 0.0_f32..1.0),
    ) {
        // Arrange
        let (mut shell, output) = OutputWindowShell::with_lines(written.iter().map(|text| plain(text))).map_err(TestCaseError::fail)?;
        let area = shell.bounds(TEXT_AREA);
        let position = point(area.left() + area.size.width * across, area.top() + area.size.height * down);

        // Act
        shell.window.simulate_click(position, Modifiers::none());
        shell.window.run_until_parked();

        // Assert
        check(&mut shell, "click")?;
        for key in keys {
            shell.press(key);
            check(&mut shell, key)?;
        }
        output.append(written.iter().map(|text| plain(text)));
        shell.settle();
        check(&mut shell, "more text")?;
        drop(output.clear());
        shell.settle();
        check(&mut shell, "emptied")?;
    }
}

/// Covers OUTPUT-030 and OUTPUT-023: an output that is emptied while something in it is selected leaves nothing to copy, and the keys find nothing to stumble
/// over.
#[test]
fn press_when_the_selected_text_is_gone_should_do_nothing() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines((0..50).map(|_| plain("some text"))).expect("the shell can be set up");
    shell.press("ctrl-a");
    drop(output.clear());
    shell.settle();

    for keys in KEYS {
        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.number("lineCount"), Some(0), "keys: {keys}");
        assert_eq!(shell.copy(), "nothing was copied", "keys: {keys}");
    }
    assert_eq!(shell.field("openedLine"), json!(null));
}

/// Covers OUTPUT-043 and OUTPUT-045: a line of megabytes that is nothing but tabs, or marks that join the character before them, is drawn and can be walked.
#[test]
fn render_when_a_long_line_has_no_plain_character_should_stay_usable() {
    for (name, text) in [("tabs", "\t".repeat(1_000_000)), ("joining marks", "\u{301}".repeat(1_000_000)), ("zeros", "\u{0}".repeat(1_000_000))] {
        // Arrange
        let (mut shell, _output) = OutputWindowShell::with_lines([plain("a plain line"), plain(&text)]).expect("the shell can be set up");
        shell.press("ctrl-home down");

        // Act
        shell.press("end");

        // Assert
        assert_eq!(shell.caret(), Some((1, 1_000_000)), "{name}");
        let area_width = shell.bounds(TEXT_AREA).size.width;
        assert!(shell.text_bounds(1).is_none_or(|drawn| drawn.size.width < area_width * 2.0), "{name}: more than what is visible is laid out");
    }
}
