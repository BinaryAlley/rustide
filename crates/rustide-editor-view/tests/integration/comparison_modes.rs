//! Integration tests for the modes of a comparison (COMPARE-021, COMPARE-052 to COMPARE-056, COMPARE-091, COMPARE-093).

use std::{cell::Cell, rc::Rc};

use gpui::{App, Entity, Focusable as _, VisualTestContext, px};
use rustide_commands::{CommandId, CommandOutcome, MenuItem};
use rustide_editor_view::ComparisonDocument;
use rustide_text::{ByteOffset, ComparedSide};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, StateRegistry, TextPart, active_document};
use serde_json::Value;

use crate::{
    comparison_document::{EARLIER_WITH_THREE, NOW_WITH_THREE, compare, compare_three, keyboard_side, open_main_window, place, side, status},
    editor_fixture::EditorFixture,
};

/// How a comparison marks what differs, as the settings file has it.
const DISPLAY_MODE: Setting<String> = Setting { name: "comparison.display-mode", default: String::new(), description: "" };

/// Shows the active comparison in `mode`.
fn set_mode(fixture: &EditorFixture, mode: &str) -> CommandOutcome {
    let outcome = fixture.run("comparison.set-view-mode", &[("mode", mode)]);
    fixture.wait_for_structure();
    outcome
}

/// Returns what the state of the active comparison says under `field`.
fn told(fixture: &EditorFixture, field: &str) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).and_then(|state| state.get(field).cloned()).unwrap_or_default()
}

/// Returns which of the parts of the tab are drawn: the left text, the right text and the line between them.
fn drawn_parts(window: &mut VisualTestContext) -> [bool; 3] {
    window.run_until_parked();
    ["comparison-text-left", "comparison-text-right", "comparison-divider"].map(|part| window.debug_bounds(part).is_some())
}

/// Puts the caret of `side` at the start of its 0-based line `line` and gives it the keyboard.
fn put_caret(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>, side: ComparedSide, line: usize) {
    while keyboard_side(fixture, comparison) != side {
        assert_eq!(fixture.run("comparison.switch-side", &[]), CommandOutcome::Completed);
    }
    assert_eq!(fixture.run("edit.go-to-line", &[("line", &(line + 1).to_string())]), CommandOutcome::Completed);
}

/// Covers COMPARE-052, COMPARE-053, COMPARE-054 and COMPARE-101: each mode shows its texts, and the state names it.
#[test]
fn set_view_mode_when_given_a_mode_should_show_its_texts() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let first = (told(&fixture, "mode"), drawn_parts(&mut window));

    let cases = [("leftOnly", [true, false, false]), ("rightOnly", [false, true, false]), ("inline", [false, true, false]), ("sideBySide", [true; 3])];
    for (mode, parts) in cases {
        // Act
        let outcome = set_mode(&fixture, mode);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!((told(&fixture, "mode"), drawn_parts(&mut window)), (mode.into(), parts), "{mode}");
        assert_eq!(told(&fixture, "differenceCount"), 3, "the counts still tell everything in {mode}");
    }
    assert_eq!(first, ("sideBySide".into(), [true; 3]));
    let refused = set_mode(&fixture, "sideways");
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("sideways")), "{refused:?}");
}

/// Covers COMPARE-021: each mode has a key.
#[test]
fn keys_when_pressed_in_a_comparison_should_choose_the_mode() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    for (key, mode) in [("ctrl-1", "inline"), ("ctrl-3", "leftOnly"), ("ctrl-4", "rightOnly"), ("ctrl-2", "sideBySide")] {
        // Act
        window.simulate_keystrokes(&format!("ctrl-\\ {key}"));
        window.run_until_parked();

        // Assert
        assert_eq!(told(&fixture, "mode"), mode, "{key}");
    }
}

/// Covers COMPARE-052 and COMPARE-093: the mode is a setting that every comparison follows, also one that opens later.
#[test]
fn open_when_a_mode_was_chosen_before_should_show_that_mode() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare_three(&fixture).expect("the comparison opens");
    set_mode(&fixture, "leftOnly");

    // Act
    let later = compare(&fixture, "a\nb\nc", "a\nc").expect("another comparison opens").1;

    // Assert
    assert_eq!(told(&fixture, "mode"), "leftOnly");
    assert_eq!(keyboard_side(&fixture, &later), ComparedSide::Left);
}

/// Covers COMPARE-053 and COMPARE-054: with one editor for both each line has a row of its own, and a text alone has no room for the other one.
#[test]
fn set_view_mode_when_given_a_mode_should_place_the_rows() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let last_rows = || [ComparedSide::Left, ComparedSide::Right].map(|each| side(&fixture, &comparison, each).map(|(_, _, rows)| rows));

    // Act
    let rows = ["sideBySide", "inline", "leftOnly", "rightOnly"].map(|mode| {
        set_mode(&fixture, mode);
        last_rows()
    });

    // Assert
    let [beside, inline, left_only, right_only] = rows;
    assert_eq!(beside, [Ok(7.0), Ok(7.0)]);
    assert_eq!(inline, [Ok(9.0), Ok(9.0)], "two lines changed, and each has a row in either form");
    assert_eq!((left_only, right_only), ([Ok(7.0), Ok(6.0)], [Ok(7.0), Ok(6.0)]));
}

/// Covers COMPARE-052 and COMPARE-056: the caret, the unsaved text and the mode of the keyboard survive.
#[test]
fn set_view_mode_when_the_other_text_is_hidden_should_keep_the_caret_beside_its_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    put_caret(&fixture, &comparison, ComparedSide::Right, 3);
    assert_eq!(fixture.run("editor.insert-text", &[("text", "typed ")]), CommandOutcome::Completed);
    fixture.wait_for_structure();
    let before = side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text);

    // Act
    let places = ["rightOnly", "inline", "leftOnly", "sideBySide"].map(|mode| {
        set_mode(&fixture, mode);
        place(&fixture, &comparison)
    });

    // Assert
    let right = (ComparedSide::Right, 4);
    assert_eq!(places, [right, right, (ComparedSide::Left, 4), (ComparedSide::Left, 4)], "the edited line is beside the one that was removed above it");
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text), before);
}

/// Covers COMPARE-054: F8 stops at every difference, at the line that follows where the text has none.
#[test]
fn next_difference_when_one_text_is_alone_should_stop_at_the_line_that_follows() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    set_mode(&fixture, "rightOnly");
    let step = |command: &'static str| {
        assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed);
        place(&fixture, &comparison)
    };

    // Act
    let forwards = [step("comparison.next-difference"), step("comparison.next-difference"), step("comparison.next-difference")];
    let said = status(&fixture);
    let backwards = [step("comparison.previous-difference"), step("comparison.previous-difference")];

    // Assert
    assert_eq!(forwards.map(|(_, line)| line), [4, 5, 5]);
    assert_eq!(said, "There are no more differences.");
    assert_eq!(backwards, [(ComparedSide::Right, 4), (ComparedSide::Right, 2)]);
}

/// Covers COMPARE-054: with one text there is no other side to go to.
#[test]
fn switch_side_when_one_text_is_alone_should_be_disabled() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare_three(&fixture).expect("the comparison opens");

    // Act
    let is_enabled = ["rightOnly", "inline"].map(|mode| {
        set_mode(&fixture, mode);
        fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("comparison.switch-side")))
    });

    // Assert
    assert_eq!(is_enabled, [false, true]);
}

/// Covers COMPARE-021: the menu has all rows of the specification, with a mark at the mode, and what is not built yet is not implemented.
#[test]
fn options_menu_when_a_mode_is_chosen_should_mark_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare_three(&fixture).expect("the comparison opens");
    set_mode(&fixture, "rightOnly");

    // Act
    let rows = fixture.context.read(rustide_editor_view::comparison_options_menu);

    // Assert
    let shown: Vec<(String, Option<bool>)> = rows
        .iter()
        .filter_map(|item| match item {
            MenuItem::CommandRow(row) => Some((fixture.context.read(|app| CommandDispatcher::label(app, row.command)).to_string(), row.is_checked)),
            MenuItem::Command(_) | MenuItem::DisabledCommand(_) | MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => None,
        })
        .collect();
    let expected = [("Inline Mode", false), ("Side-By-Side Mode", false), ("Left File Only", false), ("Right File Only", true)];
    assert_eq!(shown.get(..4), Some(expected.map(|(label, is_chosen)| (label.to_owned(), Some(is_chosen))).as_slice()));
    assert_eq!(shown.get(4), Some(&("Ignore Trim Whitespace".to_owned(), Some(true))), "it is on at first");
    assert_eq!(rows.len(), 7, "four modes, a line and two options");
}

/// Covers COMPARE-021: a click on the gear opens the menu.
#[test]
fn show_options_when_run_should_open_the_menu() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let has_focus =
        |asked: &mut VisualTestContext| asked.update(|shown, app| comparison.read(app).editor(ComparedSide::Right).focus_handle(app).is_focused(shown));
    let before = has_focus(&mut window);

    // Act
    let outcome = fixture.run("comparison.show-options", &[]);
    window.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(before && !has_focus(&mut window), "the menu has the keyboard");
}

/// Covers COMPARE-053: with one editor the removed lines are drawn in it, and a press on one gives them the caret.
#[test]
fn pointer_down_when_a_removed_line_is_pressed_should_put_the_caret_there() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    set_mode(&fixture, "inline");
    window.run_until_parked();
    let removed = window.debug_bounds("comparison-removed-row-4").expect("the row of \"gone\" is drawn");

    // Act
    window.simulate_click(gpui::point(removed.left() + removed.size.width / 2.0, removed.top() + px(3.0)), gpui::Modifiers::default());
    window.run_until_parked();

    // Assert
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Left, 4));
    assert!(window.debug_bounds("comparison-removed-row-3").is_none(), "an equal line is drawn once");
}

/// Selects the first seven rows in the inline mode, which are four lines of the text at the right and three removed ones.
fn select_across(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) {
    set_mode(fixture, "inline");
    put_caret(fixture, comparison, ComparedSide::Right, 0);
    for _ in 0..7 {
        assert_eq!(fixture.run("editor.select-down", &[]), CommandOutcome::Completed);
    }
}

/// Covers COMPARE-053: what is seen is copied, removed lines among the others.
#[test]
fn copy_when_the_selection_touches_both_texts_should_copy_what_is_seen() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    select_across(&fixture, &comparison);

    // Act
    let outcome = fixture.run("edit.copy", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let copied = fixture.context.read(App::read_from_clipboard).and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("one\ntwo old\ntwo new\nthree\ngone\nfour\nfive old\n"));
}

/// Covers COMPARE-053: typing over such a selection is refused, and Undo is not.
#[test]
fn insert_text_when_the_selection_touches_both_texts_should_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    select_across(&fixture, &comparison);

    for command in ["editor.insert-text", "edit.delete", "edit.cut"] {
        // Act
        let outcome = fixture.run(command, if command == "editor.insert-text" { &[("text", "x")] } else { &[] });

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("removed lines")), "{command}: {outcome:?}");
        assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text), Ok(NOW_WITH_THREE.to_owned()));
        assert_eq!(side(&fixture, &comparison, ComparedSide::Left).map(|(text, _, _)| text), Ok(EARLIER_WITH_THREE.to_owned()));
    }
}

/// Covers COMPARE-053: a caret that leaves the removed lines goes on in the text that can be edited.
#[test]
fn move_down_when_the_caret_leaves_the_removed_lines_should_go_on_at_the_right() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    set_mode(&fixture, "inline");
    assert_eq!(fixture.run("comparison.go-to-difference", &[("index", "1")]), CommandOutcome::Completed);
    let in_removed = place(&fixture, &comparison);

    // Act
    let outcome = fixture.run("editor.caret-down", &[]);

    // Assert
    assert_eq!((in_removed, outcome), ((ComparedSide::Left, 4), CommandOutcome::Completed));
    assert_eq!(place(&fixture, &comparison), (ComparedSide::Right, 4), "\"four\" is an equal line");
}

/// Covers COMPARE-053: Up and Down stop at every row that is seen, removed ones too.
#[test]
fn caret_down_when_both_texts_are_in_one_editor_should_go_through_every_row() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    set_mode(&fixture, "inline");
    put_caret(&fixture, &comparison, ComparedSide::Right, 0);
    let steps = |command: &'static str| {
        [(); 9].map(|()| {
            assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed);
            place(&fixture, &comparison)
        })
    };

    // Act
    let down = steps("editor.caret-down");
    let up = steps("editor.caret-up");

    // Assert
    let (left, right) = (ComparedSide::Left, ComparedSide::Right);
    let rows = [(right, 1), (left, 2), (right, 2), (right, 3), (left, 4), (right, 4), (left, 6), (right, 5), (right, 6), (right, 7)];
    assert_eq!(Some(down.as_slice()), rows.get(1..));
    let mut back = up;
    back.reverse();
    assert_eq!(Some(back.as_slice()), rows.get(..9));
}

/// Covers COMPARE-053: a page has removed rows in it too, and the last row is the end.
#[test]
fn caret_page_down_when_removed_lines_are_on_the_way_should_count_them() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare(&fixture, &format!("a\n{}b", "gone\n".repeat(200)), "a\nb").expect("the comparison opens").1;
    set_mode(&fixture, "inline");
    put_caret(&fixture, &comparison, ComparedSide::Right, 0);

    // Act
    let places = ["editor.caret-page-down", "editor.caret-page-down", "editor.caret-page-up", "editor.caret-page-up"].map(|command| {
        assert_eq!(fixture.run(command, &[]), CommandOutcome::Completed);
        place(&fixture, &comparison)
    });

    // Assert
    let [(first_side, first), (second_side, second), third, last] = places;
    assert_eq!((first_side, second_side), (ComparedSide::Left, ComparedSide::Left));
    assert_eq!(second - first, first - 1, "both pages are equally long");
    assert_eq!((third, last), ((ComparedSide::Left, first), (ComparedSide::Right, 1)));
}

/// Covers COMPARE-053: the column stays on the way through a shorter removed line.
#[test]
fn caret_down_when_a_removed_line_is_shorter_should_keep_the_column() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare(&fixture, "abcdef\ngo\nabcdef", "abcdef\nabcdef").expect("the comparison opens").1;
    set_mode(&fixture, "inline");
    put_caret(&fixture, &comparison, ComparedSide::Right, 0);
    assert_eq!(fixture.run("editor.caret-line-end", &[]), CommandOutcome::Completed);

    // Act
    let columns = [(); 2].map(|()| {
        assert_eq!(fixture.run("editor.caret-down", &[]), CommandOutcome::Completed);
        fixture.context.read(|app| {
            let shown = comparison.read(app);
            let model = shown.editor(shown.keyboard_side()).read(app).model()?;
            Some(model.snapshot().position_of(model.selection().head).offset_in_line.get())
        })
    });

    // Assert
    assert_eq!(columns, [Some(2), Some(6)]);
}

/// Covers COMPARE-053: dragging takes in the rows between its ends, whichever text these are in and whichever way it goes.
#[test]
fn pointer_moved_when_the_drag_crosses_both_texts_should_select_what_lies_between() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    set_mode(&fixture, "inline");
    window.run_until_parked();
    let removed = [2, 4].map(|line| {
        let name: &'static str = if line == 2 { "comparison-removed-row-2" } else { "comparison-removed-row-4" };
        window.debug_bounds(name).expect("the removed row is drawn")
    });
    let [two_old, gone] = removed;
    // The end of the text is left of this place in every line.
    let right_of_text = two_old.left() + two_old.size.width * 0.75;
    let middle_of = |row: gpui::Bounds<gpui::Pixels>| gpui::point(right_of_text, row.top() + row.size.height / 2.0);
    let one = gpui::point(right_of_text, two_old.top() - two_old.size.height / 2.0);
    let four = gpui::point(right_of_text, gone.bottom() + gone.size.height / 2.0);
    let cases = [
        ("down out of removed lines", middle_of(two_old), four, "\ntwo new\nthree\ngone\nfour"),
        ("up out of removed lines", middle_of(gone), one, "\ntwo old\ntwo new\nthree\ngone"),
        ("down into removed lines", one, middle_of(gone), "\ntwo old\ntwo new\nthree\ngone"),
        ("up into removed lines", four, middle_of(two_old), "\ntwo new\nthree\ngone\nfour"),
    ];

    for (case, from, to, expected) in cases {
        // Act
        window.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::none());
        window.simulate_mouse_move(to, Some(gpui::MouseButton::Left), gpui::Modifiers::none());
        window.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!(fixture.run("edit.copy", &[]), CommandOutcome::Completed);
        let copied = fixture.context.read(App::read_from_clipboard).and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(expected), "case: {case}");
    }
}

/// Covers COMPARE-091 and COMPARE-093: the setting is there with its default, and the open comparison takes a change.
#[test]
fn display_mode_when_it_is_changed_should_be_followed_by_the_open_comparison() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let drawings = Rc::new(Cell::new(0));
    let counted = Rc::clone(&drawings);
    let editor = fixture.context.read(|app| comparison.read(app).editor(ComparedSide::Left).clone());
    let _subscription = window.update(|_, app| app.observe(&editor, move |_, _| counted.set(counted.get() + 1)));

    // Act
    let changed = ["codeContour", "blockOutline", "mixedOutline", "wholeLine"].map(|value| {
        let before = drawings.get();
        window.update(|_, app| SettingsRegistry::set(app, &DISPLAY_MODE, value.to_owned()));
        window.run_until_parked();
        drawings.get() > before
    });

    // Assert
    assert_eq!(changed, [true; 4]);
}

/// Covers COMPARE-053: in one editor the text at the right is the only one to search, with the removed lines in it, and something can be selected in both.
#[test]
fn text_parts_when_both_texts_are_in_one_editor_should_have_the_removed_lines_in_the_right_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "same\nold\nend", "same\nend").expect("the comparison opens");
    let parts = |app: &App| active_document(app).map_or_default(|entry| entry.text_parts(app));
    let beside = fixture.context.read(parts);
    set_mode(&fixture, "inline");

    // Act
    let inline = fixture.context.read(parts);

    // Assert
    let names = |all: &[TextPart]| -> Vec<&'static str> { all.iter().map(|part| part.name).collect() };
    assert_eq!((names(&beside).len(), names(&inline)), (2, vec!["right"]));
    assert!(beside.iter().all(|part| part.joined.is_none()), "{beside:?}");
    let joined = inline.into_iter().next().and_then(|part| part.joined).expect("the removed line is shown in it");
    let ends = [(ComparedSide::Left, ByteOffset::new(6)), (ComparedSide::Right, ByteOffset::new(6))];
    fixture.context.update(|app| (joined.select)(ends, app));
    fixture.wait_for_structure();
    let selected = fixture.context.read(parts).into_iter().next().and_then(|part| part.joined?.selected_removed);
    assert_eq!(selected.map(|range| range.start), Some(ByteOffset::new(6)));
    assert_eq!(keyboard_side(&fixture, &comparison), ComparedSide::Right);
    assert_eq!(side(&fixture, &comparison, ComparedSide::Right).map(|(_, line, _)| line), Ok(2));
}
