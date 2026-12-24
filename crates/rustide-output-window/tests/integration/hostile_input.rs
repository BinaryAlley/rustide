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
use rustide_text::ByteOffset;
use rustide_user_interface::{ScrollPlace, TextSurfaceHandle};
use serde_json::json;

use crate::{
    output_window_shell::{OutputWindowShell, TEXT_AREA, numbered, plain},
    surface_shell::{MARK, SurfaceShell, line_of, mark_fill, put_box, settle, undrawn_output},
};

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

/// Covers QUICKFIND-036: ranges past the end, the wrong way round or inside a character leave a selection that is in the text, and the window usable.
#[test]
fn select_range_when_the_range_is_not_in_the_text_should_select_something_that_is() {
    let ranges = [(0, usize::MAX), (usize::MAX, usize::MAX), (1_000, 2_000), (9, 3), (1, 2), (usize::MAX, 0)];
    for text in ["", "é𝄞 and more\nnext"] {
        for (start, end) in ranges {
            // Arrange
            let (mut shell, _output) = SurfaceShell::with_lines(text.lines().map(plain)).expect("the shell can be set up");
            let range = ByteOffset::new(start)..ByteOffset::new(end);

            // Act
            shell.update(|surface, app| {
                surface.show_range(range.clone(), app);
                surface.select_range(range, app);
            });

            // Assert
            let selected = shell.read(TextSurfaceHandle::selected_range);
            assert_eq!(selected.is_some(), !text.is_empty(), "{start}..{end} of {text:?}");
            if let (Some(selected), Some(snapshot)) = (selected, shell.read(TextSurfaceHandle::text_snapshot)) {
                assert!(snapshot.text_in(selected.clone()).is_ok(), "{start}..{end} of {text:?} selects {selected:?}");
            }
            check(&mut shell.shell, "select").expect("the window is usable");
        }
    }
}

/// Covers QUICKFIND-036: in an output that was emptied there is nothing to select, to scroll to or to mark, and what arrives later is followed.
#[test]
fn select_range_when_the_output_is_empty_should_go_on_following() {
    // Arrange
    let (mut shell, output) = SurfaceShell::with_lines(numbered(200)).expect("the shell can be set up");
    let (range, version) = (shell.line(100), shell.version());
    shell.update(put_box);
    drop(output.clear());
    shell.shell.settle();

    // Act
    shell.update(|surface, app| {
        surface.select_range(range.clone(), app);
        surface.show_range(range.clone(), app);
        surface.scroll_to_place(ScrollPlace::new(f32::MAX, f32::MAX), app);
        surface.set_marks(&MARK, Some(SurfaceShell::marks([range], version)), app);
    });
    let selected = shell.read(TextSurfaceHandle::selected_range);
    output.append(numbered(300));
    shell.shell.settle();

    // Assert
    assert_eq!(selected, Some(ByteOffset::default()..ByteOffset::default()));
    assert_eq!(shell.painted(mark_fill), vec![]);
    assert_eq!(shell.shell.field("isFollowing"), json!(true));
    assert_eq!(shell.shell.wholly_visible_lines().last(), Some(&299));
}

/// Covers QUICKFIND-036: a range that waits for the first drawing does no harm when its text is gone by then: the new text is drawn.
#[test]
fn show_range_when_its_text_is_gone_before_the_first_drawing_should_draw_the_new_text() {
    // Act
    let shell = OutputWindowShell::after_preparing(|context, view| {
        let (output, surface) = undrawn_output(context, view)?;
        let range = line_of(&surface, 20, context);
        context.update(|app| surface.show_range(range, app));
        drop(output.clear());
        settle(context);
        output.append(numbered(300));
        settle(context);
        Ok(())
    });

    // Assert
    let mut shell = shell.expect("the shell can be set up");
    check(&mut shell, "shown").expect("the window is usable");
    assert_eq!(shell.number("lineCount"), Some(300));
    assert!(!shell.wholly_visible_lines().is_empty(), "nothing is in view");
}

/// Covers QUICKFIND-036 and AGENTS.md rule 25: marks of a version that the text does not have yet are not drawn.
#[test]
fn set_marks_when_their_version_is_unknown_should_draw_nothing() {
    // Arrange
    let (mut shell, _output) = SurfaceShell::with_lines(numbered(3)).expect("the shell can be set up");
    let marks = SurfaceShell::marks([shell.line(1)], shell.version().next());

    // Act
    shell.update(|surface, app| {
        surface.set_marks(&MARK, Some(marks.clone()), app);
        surface.set_searched_area(Some(marks), app);
    });

    // Assert
    assert_eq!((shell.painted(mark_fill), shell.painted(|colors| colors.searched_area)), (vec![], vec![]));
}

/// Covers QUICKFIND-036: scrolling past the end, or by what is no number, stops where there is text.
#[test]
fn scroll_to_place_when_the_place_is_nowhere_should_stay_in_the_text() {
    for (rows, columns) in [(f32::MAX, f32::MAX), (f32::INFINITY, 0.0), (-5.0, -5.0), (f32::NAN, f32::NAN), (f32::NEG_INFINITY, f32::INFINITY)] {
        // Arrange
        let (mut shell, _output) = SurfaceShell::with_lines(numbered(200)).expect("the shell can be set up");

        // Act
        shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(rows, columns), app));

        // Assert
        let place = shell.read(TextSurfaceHandle::scroll_place).expect("the window is there");
        assert!((0.0..200.0).contains(&place.rows()) && (0.0..200.0).contains(&place.columns()), "{rows}, {columns} led to {place:?}");
        check(&mut shell.shell, "scroll").expect("the window is usable");
    }
}

/// Covers QUICKFIND-036: while no output is chosen there is no text, so whatever is asked of it changes nothing, and the first output is followed afterwards.
#[test]
fn scroll_to_place_when_there_is_no_text_should_change_nothing() {
    // Arrange
    let mut shell = SurfaceShell::new(OutputWindowShell::new().expect("the shell can be set up"));
    let range = ByteOffset::new(3)..ByteOffset::new(7);

    // Act
    shell.update(|surface, app| {
        surface.scroll_to_place(ScrollPlace::new(50.0, 50.0), app);
        surface.select_range(range.clone(), app);
        surface.show_range(range, app);
    });
    let place = shell.read(TextSurfaceHandle::scroll_place);
    let output = shell.shell.register("Build").expect("the name is new");
    output.append(numbered(300));
    shell.shell.settle();

    // Assert
    assert_eq!(place, Some(ScrollPlace::new(0.0, 0.0)));
    assert_eq!(shell.shell.field("isFollowing"), json!(true));
    assert_eq!(shell.shell.wholly_visible_lines().last(), Some(&299));
}
