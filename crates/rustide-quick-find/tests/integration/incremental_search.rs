//! Integration tests for incremental search (QUICKFIND-032, QUICKFIND-037). What the tests had to settle:
//!
//! - The small form of the box has the first row of the box with its usual parts, and the hint "Find..." has the debug selector [`HINT`].
//! - `isFound` is false while there is no text.
//! - The sentence that the search has begun again is the one that Find Next says (QUICKFIND-011).

use std::ops::Range;

use gpui::{Keystroke, Modifiers, Pixels, Point, point, px};
use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, to_color};
use serde_json::{Value, json};

use crate::{
    find_box::{
        BOX, CLOSE_BUTTON, FIND_NEXT_BUTTON, FOCUS_LINE, OPTION_BUTTONS, PLACE, REPLACE_SWITCH, TEXT, TEXT_LIST, TEXT_LIST_BUTTON, bounds_of, click, is_drawn,
        text_row, window,
    },
    nothing_found::is_red,
    quick_find_shell::{CLOSE, QUICK_FIND, QuickFindShell, lines_with, places_of},
    replace_shell::{NEW_TEXT, QUICK_REPLACE, REPLACE_ALL, undo_steps},
};

/// Begins a search forwards, or goes on forwards in one that runs.
const FORWARDS: &str = "edit.incremental-search";

/// Begins a search backwards, or goes on backwards in one that runs.
const BACKWARDS: &str = "edit.reverse-incremental-search";

/// The state of the search that runs, or null.
const STATE: &str = "quick-find.incremental-search";

/// The hint in the search text while that is empty.
const HINT: &str = "quick-find-text-hint";

/// A text with four carts: at 0, 5, 10 and 15.
const CARTS: &str = "cart cart cart cart\n";

/// Returns a shell whose document holds `text` and has the focus, with the selection `selection` and no box.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(text: &str, selection: Range<usize>) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", text)?;
    shell.focus_document();
    shell.select(selection);
    Ok(shell)
}

/// Returns the text that is searched for, whether the search goes backwards and whether the text is found, or null for each when no search runs.
fn running(shell: &QuickFindShell) -> [Value; 3] {
    let state = shell.state(STATE);
    ["text", "isBackwards", "isFound"].map(|field| state.get(field).cloned().unwrap_or_default())
}

/// Types the letters of `text` one after the other, and returns what is selected after each of them.
fn type_letters(shell: &mut QuickFindShell, text: &str) -> Vec<Range<usize>> {
    let mut selected = Vec::new();
    for letter in text.chars() {
        shell.type_text(&letter.to_string());
        selected.push(shell.selection());
    }
    selected
}

/// Presses `key` in the window of `shell` without letting anything come to its end that runs in the background.
///
/// # Panics
///
/// Panics when there is no such key, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test that presses a key that does not exist must fail")]
fn press_at_once(shell: &mut QuickFindShell, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("there is such a key");
    let opened = window(shell);
    let handle = opened.update(|drawn, _| drawn.window_handle());
    opened.dispatch_keystroke(handle, keystroke);
}

/// Returns the middles of the marks of matches that are not selected, from left to right.
fn marks(shell: &mut QuickFindShell) -> Vec<Point<Pixels>> {
    let color = to_color(Theme::dark().colors.find_match);
    let mut places: Vec<_> = window(shell).update(|drawn, _| {
        let scale = drawn.scale_factor();
        let quads = drawn.painted_quads();
        let centers = quads.iter().filter(|quad| quad.background.as_solid() == Some(color)).map(|quad| quad.bounds.center());
        centers.map(|center| point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale))).collect()
    });
    places.sort_by(|left, right| f32::from(left.x).total_cmp(&f32::from(right.x)));
    places.dedup_by(|next, kept| (next.x - kept.x).abs() < px(1.0));
    places
}

/// Covers QUICKFIND-037: the keys open the first row of the box, empty, red and without the line for the focus, also when there is an earlier text. The
/// document keeps the focus and its text.
#[test]
fn ctrl_i_when_pressed_in_the_document_should_show_the_small_form_of_the_box() {
    for (keys, is_backwards) in [("ctrl-i", false), ("ctrl-shift-i", true)] {
        // Arrange
        let mut shell = opened(CARTS, 7..7).expect("the shell can be set up");
        shell.find("cart");
        let whole = bounds_of(&mut shell, BOX);
        shell.run(CLOSE, &[]);
        let path = shell.state("shell.documents")["active"].clone();

        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.state(STATE), json!({ "path": path, "text": "", "isBackwards": is_backwards, "isFound": false }), "{keys}");
        let small = bounds_of(&mut shell, BOX);
        assert!(small.size.height < whole.size.height && (small.right() - whole.right()).abs() < px(3.0), "{keys}: {small:?} beside {whole:?}");
        let first_row = [REPLACE_SWITCH, TEXT, FIND_NEXT_BUTTON, CLOSE_BUTTON].map(|part| is_drawn(&mut shell, part));
        let others = [FOCUS_LINE, OPTION_BUTTONS[0], PLACE, NEW_TEXT].map(|part| is_drawn(&mut shell, part));
        assert_eq!((first_row, others), ([true; 4], [false; 4]), "{keys}");
        assert_eq!((is_drawn(&mut shell, HINT), is_red(&mut shell)), (true, true), "{keys}");
        shell.type_text("c");
        assert_eq!((is_drawn(&mut shell, HINT), is_red(&mut shell)), (false, false), "{keys}, then a letter");
        assert_eq!((shell.text().as_str(), running(&shell)[0].clone()), (CARTS, json!("c")), "{keys}");
    }
}

/// Covers QUICKFIND-037: each letter selects the first match from where the search began. One that finds nothing stays in the text and leaves the last match
/// selected. Backspace takes it back, and the search begins at the same place again. Without a text it does nothing.
#[test]
fn letters_when_typed_should_select_the_first_match_from_the_start() {
    // Arrange: from the caret on, "car" is first in "carrot" and "cart" behind it.
    let text = "cart one\ncarrot\ncart two\n";
    let mut shell = opened(text, 5..5).expect("the shell can be set up");
    shell.press("ctrl-i");

    // Act
    let selected = type_letters(&mut shell, "cartz");
    let with_z = (running(&shell), is_red(&mut shell), shell.status().contains("cartz"));
    shell.press("backspace");
    let without_z = (running(&shell), is_red(&mut shell), shell.selection());
    shell.press("backspace");
    let without_t = shell.selection();
    shell.press("backspace backspace backspace backspace");

    // Assert
    assert_eq!(selected, [9..10, 9..11, 9..12, 16..20, 16..20]);
    assert_eq!(with_z, ([json!("cartz"), json!(false), json!(false)], true, false));
    assert_eq!(without_z, ([json!("cart"), json!(false), json!(true)], false, 16..20));
    assert_eq!(without_t, 9..12);
    assert_eq!(running(&shell), [json!(""), json!(false), json!(false)]);
    assert_eq!(shell.text(), text);
}

/// Covers QUICKFIND-037: no option counts, whatever they are: capitals do not matter, parts of words are found, and every letter stands for itself. The options
/// of the box stay as they are.
#[test]
fn letters_when_the_options_are_on_should_go_by_none_of_them() {
    // Arrange
    let mut shell = opened("caxt\nmy Ca.ts\n", 0..0).expect("the shell can be set up");
    let options = ["matchCase", "matchWholeWord", "useRegularExpressions"];
    shell.find("my");
    for option in options {
        shell.choose(option, "true");
    }
    shell.run(CLOSE, &[]);
    shell.focus_document();
    shell.press("ctrl-i");

    // Act
    let selected = type_letters(&mut shell, "cA.T");

    // Assert
    assert_eq!(selected, [0..1, 0..2, 8..11, 8..12]);
    shell.press("enter");
    shell.run(QUICK_FIND, &[]);
    let shown = shell.active_box();
    assert_eq!(options.map(|option| shown[option].clone()), [json!(true), json!(true), json!(true)]);
}

/// Covers QUICKFIND-037: forwards the search begins at the end of the selection, backwards at its start, and there it finds what ends at that place or before.
#[test]
fn letters_when_something_is_selected_should_search_from_its_end_or_its_start() {
    for (keys, selection, expected) in [
        ("ctrl-i", 5..9, [10..11, 10..12, 10..13, 10..14]),
        ("ctrl-i", 10..10, [10..11, 10..12, 10..13, 10..14]),
        ("ctrl-shift-i", 10..14, [5..6, 5..7, 5..8, 5..9]),
        ("ctrl-shift-i", 9..9, [5..6, 5..7, 5..8, 5..9]),
        ("ctrl-shift-i", 8..8, [5..6, 5..7, 5..8, 0..4]),
    ] {
        // Arrange
        let mut shell = opened(CARTS, selection.clone()).expect("the shell can be set up");
        shell.press(keys);

        // Act
        let selected = type_letters(&mut shell, "cart");

        // Assert
        assert_eq!(selected, expected, "{keys} from {selection:?}");
    }
}

/// Covers QUICKFIND-037: a match on the other side of the start is found too, and the status bar says with each letter that the end was passed.
#[test]
fn letters_when_the_match_is_on_the_other_side_should_say_so_each_time() {
    for (keys, caret, text, start) in [("ctrl-i", 12, "cart\nbox\nbag\n", 0), ("ctrl-shift-i", 2, "box\nbag\ncart\n", 8)] {
        // Arrange
        let mut shell = opened(text, caret..caret).expect("the shell can be set up");
        shell.press(keys);

        for count in 1..=4 {
            shell.clear_status();
            let before = shell.status();

            // Act
            let letter: String = "cart".chars().skip(count - 1).take(1).collect();
            shell.type_text(&letter);

            // Assert
            assert_eq!(shell.selection(), start..start + count, "{keys}, letter {count}");
            assert_ne!(shell.status(), before, "{keys}, letter {count}");
        }
    }
}

/// Covers QUICKFIND-037: the status bar stays as it is while nothing is passed, so it does not show the text.
#[test]
fn letters_when_the_match_is_ahead_should_leave_the_status_bar_alone() {
    // Arrange
    let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
    shell.clear_status();
    let before = shell.status();

    // Act
    shell.press("ctrl-i");
    type_letters(&mut shell, "cart");

    // Assert
    assert_eq!(shell.status(), before);
}

/// Covers QUICKFIND-037: the same keys go to the next match and the others to the previous one, whichever began. Backspace then searches again from where the
/// search began.
#[test]
fn ctrl_i_when_pressed_again_should_go_to_the_next_match() {
    for (first, again, other, places) in [("ctrl-i", "ctrl-i", "ctrl-shift-i", [5, 10, 15, 10]), ("ctrl-shift-i", "ctrl-shift-i", "ctrl-i", [5, 0, 15, 0])] {
        // Arrange
        let mut shell = opened(CARTS, if first == "ctrl-i" { 2..2 } else { 9..9 }).expect("the shell can be set up");
        shell.press(first);
        type_letters(&mut shell, "cart");

        // Act
        let mut visited = vec![shell.selection()];
        for keys in [again, again, other] {
            shell.press(keys);
            visited.push(shell.selection());
        }
        shell.press("backspace");

        // Assert
        assert_eq!(visited, places.map(|start| start..start + 4), "{first}");
        assert_eq!(shell.selection(), 5..8, "{first}: after Backspace");
    }
}

/// Covers QUICKFIND-037: without a text either of the keys takes the last text and searches in the direction in which the search began. That is the one that
/// was ended with Enter last, not the one that was ended with Esc.
#[test]
fn ctrl_i_when_there_is_no_text_should_take_the_last_one() {
    let text = "cart bag cart bag cart\n";
    for (first, then, expected) in
        [("ctrl-i", "ctrl-i", 18..22), ("ctrl-i", "ctrl-shift-i", 18..22), ("ctrl-shift-i", "ctrl-shift-i", 9..13), ("ctrl-shift-i", "ctrl-i", 9..13)]
    {
        // Arrange
        let mut shell = opened(text, 0..0).expect("the shell can be set up");
        shell.press("ctrl-i");
        type_letters(&mut shell, "cart");
        shell.press("enter");
        shell.press("ctrl-i");
        type_letters(&mut shell, "bag");
        shell.press("escape");
        shell.place_caret(14);

        // Act
        shell.press(first);
        let before = running(&shell)[0].clone();
        shell.press(then);

        // Assert
        assert_eq!((before, running(&shell)[0].clone()), (json!(""), json!("cart")), "{first} {then}");
        assert_eq!(shell.selection(), expected, "{first} {then}");
    }
}

/// Covers QUICKFIND-032 and QUICKFIND-037: how each key ends the search, where the caret is then, and that the box is gone. The keys type nothing.
#[test]
fn keys_when_they_end_the_search_should_leave_the_caret_where_the_spec_says() {
    for (keys, anchor, head) in
        [("enter", 10, 14), ("escape", 14, 14), ("right", 15, 15), ("left", 13, 13), ("shift-right", 10, 15), ("shift-left", 10, 13), ("home", 0, 0)]
    {
        // Arrange
        let mut shell = opened(CARTS, 8..8).expect("the shell can be set up");
        shell.press("ctrl-i");
        type_letters(&mut shell, "cart");

        // Act
        shell.press(keys);

        // Assert
        let selection = &shell.editor()["selection"];
        assert_eq!([&selection["anchor"], &selection["head"]], [&json!(anchor), &json!(head)], "{keys}");
        assert_eq!((shell.state(STATE), is_drawn(&mut shell, BOX), shell.text().as_str()), (Value::Null, false, CARTS), "{keys}");
        assert_eq!(marks(&mut shell), Vec::new(), "{keys}");
        shell.type_text("x");
        assert_eq!(shell.text().matches('x').count(), 1, "{keys}: the next letter goes into the text");
    }
}

/// Covers QUICKFIND-037: a click ends the search and puts the caret there.
#[test]
fn click_when_the_search_runs_should_end_it_and_put_the_caret_there() {
    // Arrange
    let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
    shell.press("ctrl-i");
    type_letters(&mut shell, "cart");
    let others = marks(&mut shell);
    let target = others.last().copied().expect("the other matches are marked");

    // Act
    window(&mut shell).simulate_click(target, Modifiers::none());
    shell.settle();

    // Assert
    let caret = shell.selection();
    assert!(caret.is_empty() && (15..=19).contains(&caret.start), "the caret is at {caret:?}");
    assert_eq!((shell.state(STATE), is_drawn(&mut shell, BOX)), (Value::Null, false));
}

/// Covers QUICKFIND-037: every other command ends the search and does what it does.
#[test]
fn commands_when_the_search_runs_should_end_it_and_do_their_work() {
    for command in ["edit.select-all", "edit.delete", QUICK_FIND, QUICK_REPLACE] {
        // Arrange
        let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
        shell.press("ctrl-i");
        type_letters(&mut shell, "cart");

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(shell.state(STATE), Value::Null, "{command}");
        let has_whole_box = is_drawn(&mut shell, PLACE);
        match command {
            "edit.select-all" => assert_eq!((shell.selection(), has_whole_box), (0..CARTS.len(), false)),
            "edit.delete" => assert_eq!((shell.text().as_str(), has_whole_box), (" cart cart cart\n", false)),
            _ => assert_eq!((shell.active_box()["isOpen"].clone(), has_whole_box), (json!(true), true), "{command}"),
        }
    }
}

/// Covers QUICKFIND-037: an open box becomes the small form when the focus is in the text, and is closed at the end. With the focus in the box the keys do
/// nothing.
#[test]
fn ctrl_i_when_the_box_is_open_should_make_it_small_only_from_the_text() {
    // Arrange
    let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
    shell.press("ctrl-h");
    let before = shell.active_box();

    // Act
    shell.press("ctrl-i ctrl-shift-i");
    let from_the_box = (shell.state(STATE), shell.active_box(), is_drawn(&mut shell, NEW_TEXT));
    shell.focus_document();
    shell.press("ctrl-i");

    // Assert
    assert_eq!(from_the_box, (Value::Null, before, true));
    assert_eq!((running(&shell)[0].clone(), is_drawn(&mut shell, BOX)), (json!(""), true));
    assert_eq!([PLACE, NEW_TEXT].map(|part| is_drawn(&mut shell, part)), [false; 2]);
    shell.press("enter");
    assert_eq!((shell.active_box()["isOpen"].clone(), is_drawn(&mut shell, BOX)), (json!(false), false));
}

/// Covers QUICKFIND-037: the arrow of the small form opens the list of the earlier texts below it, the latest first.
#[test]
fn arrow_of_the_small_form_when_clicked_should_open_the_earlier_texts() {
    // Arrange
    let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
    for text in ["cart ", "cart"] {
        shell.find(text);
        shell.run(CLOSE, &[]);
    }
    let earlier = shell.earlier_texts();
    shell.focus_document();
    shell.press("ctrl-i");
    let before = is_drawn(&mut shell, TEXT_LIST);

    // Act
    click(&mut shell, TEXT_LIST_BUTTON);

    // Assert
    assert_eq!((earlier, before), (vec!["cart".to_owned(), "cart ".to_owned()], false));
    let (list, text) = (bounds_of(&mut shell, TEXT_LIST), bounds_of(&mut shell, TEXT));
    assert!(list.top() >= text.center().y, "{list:?} below {text:?}");
    assert_eq!([0, 1, 2].map(|row| is_drawn(&mut shell, text_row(row))), [true, true, false]);
    assert_eq!([PLACE, NEW_TEXT].map(|part| is_drawn(&mut shell, part)), [false; 2], "the box is not the small form any more");
}

/// Covers QUICKFIND-037: the cross of the small form ends the search, leaves the match selected and gives the keys back to the text.
#[test]
fn cross_of_the_small_form_when_clicked_should_end_the_search_and_leave_the_match_selected() {
    // Arrange
    let mut shell = opened(CARTS, 2..2).expect("the shell can be set up");
    shell.press("ctrl-i");
    type_letters(&mut shell, "cart");
    let before = (running(&shell)[0].clone(), shell.selection());

    // Act
    click(&mut shell, CLOSE_BUTTON);

    // Assert
    assert_eq!(before, (json!("cart"), 5..9));
    assert_eq!((shell.state(STATE), is_drawn(&mut shell, BOX), shell.selection()), (Value::Null, false, 5..9));
    shell.type_text("x");
    assert_eq!(shell.text(), "cart x cart cart\n", "the next letter goes into the text");
}

/// Covers QUICKFIND-037: the switch in front of the small form ends the search and opens Quick Replace, the whole box with the row for the new text.
#[test]
fn switch_of_the_small_form_when_clicked_should_open_quick_replace() {
    // Arrange
    let mut shell = opened(CARTS, 2..2).expect("the shell can be set up");
    shell.press("ctrl-i");
    type_letters(&mut shell, "cart");
    let before = [PLACE, NEW_TEXT].map(|part| is_drawn(&mut shell, part));

    // Act
    click(&mut shell, REPLACE_SWITCH);

    // Assert
    assert_eq!(before, [false; 2]);
    let shown = shell.active_box();
    assert_eq!((shell.state(STATE), [&shown["isOpen"], &shown["isReplaceShown"]]), (Value::Null, [&json!(true); 2]));
    assert_eq!([PLACE, NEW_TEXT].map(|part| is_drawn(&mut shell, part)), [true; 2]);
    assert_eq!((shell.selection(), shell.text().as_str()), (5..9, CARTS));
}

/// Covers QUICKFIND-037: Enter before the match of the last letter is known ends the search and leaves the caret and the selection as they are, however far the
/// searching has come, also once it would have ended. What is typed next goes there.
#[test]
fn enter_when_the_match_is_not_known_yet_should_leave_the_selection_as_it_is() {
    let text = lines_with(5_000, "hay", &[(1, "car"), (5_000, "cart needle")]);
    for (letters, last_letter, selected) in [("", "n", 0..0), ("car", "t", 0..3)] {
        for step_count in 0..4 {
            // Arrange
            let case = format!("{letters:?}, then {last_letter}, after {step_count} steps");
            let mut shell = opened(&text, 0..0).expect("the shell can be set up");
            shell.press("ctrl-i");
            type_letters(&mut shell, letters);
            press_at_once(&mut shell, last_letter);
            let at_once = (running(&shell)[0].clone(), shell.selection());
            for _ in 0..step_count {
                shell.context.executor().tick();
            }
            let before = shell.selection();

            // Act
            press_at_once(&mut shell, "enter");

            // Assert
            assert_eq!(at_once, (json!(format!("{letters}{last_letter}")), selected.clone()), "{case}: the match is known at once");
            assert_eq!((shell.state(STATE), shell.selection()), (Value::Null, before.clone()), "{case}");
            shell.settle();
            assert_eq!((shell.selection(), is_drawn(&mut shell, BOX)), (before.clone(), false), "{case}: once the searching would have ended");
            shell.type_text("x");
            let mut expected = text.clone();
            expected.replace_range(before, "x");
            assert!(shell.text() == expected, "{case}: the next letter went to another place");
        }
    }
}

/// Covers QUICKFIND-014 and QUICKFIND-037: all other matches are marked while the search runs.
#[test]
fn marks_when_a_letter_is_typed_should_be_behind_the_other_matches() {
    // Arrange
    let mut shell = opened("cart cart box car\n", 0..0).expect("the shell can be set up");
    let before = marks(&mut shell).len();
    shell.press("ctrl-i");

    // Act
    type_letters(&mut shell, "car");
    let with_car = marks(&mut shell).len();
    type_letters(&mut shell, "t");

    // Assert
    assert_eq!((before, with_car, marks(&mut shell).len()), (0, 2, 1));
}

/// Covers QUICKFIND-018 and QUICKFIND-037: when somebody else edits the text meanwhile, the search goes on in the new one, from the place that has moved along.
#[test]
fn replace_all_when_an_agent_runs_it_meanwhile_should_let_the_search_go_on() {
    // Arrange
    let mut shell = opened("box cart cart cart cart\n", 11..11).expect("the shell can be set up");
    shell.press("ctrl-i");
    type_letters(&mut shell, "car");
    let before = shell.selection();

    // Act
    shell.run_as_an_agent(REPLACE_ALL, &[("text", "box"), ("newText", "boxes")]);

    // Assert
    assert_eq!((before, shell.text().as_str()), (14..17, "boxes cart cart cart cart\n"));
    assert_eq!((running(&shell), shell.selection()), ([json!("car"), json!(false), json!(true)], 16..19));
    shell.type_text("t");
    assert_eq!(shell.selection(), 16..20);
    shell.press("ctrl-i");
    assert_eq!(shell.selection(), 21..25);
    shell.press("backspace");
    assert_eq!(shell.selection(), 16..19, "the place where the search began has moved along");
}

/// Covers QUICKFIND-019 and QUICKFIND-037: of several carets the main one stays, and the search begins there.
#[test]
fn letters_when_there_are_several_carets_should_leave_the_main_one() {
    // Arrange
    let mut shell = opened(CARTS, 1..1).expect("the shell can be set up");
    shell.run("edit.insert-caret", &[("anchor", "7")]);
    let count_before = shell.caret_count();
    let main = shell.selection();
    shell.press("ctrl-i");

    // Act
    type_letters(&mut shell, "cart");

    // Assert
    let expected = places_of("cart", CARTS).into_iter().find(|place| place.start >= main.end).expect("there is a match behind the main caret");
    assert_eq!((count_before, shell.caret_count(), shell.selection()), (2, 1, expected));
}

/// Covers QUICKFIND-005 and QUICKFIND-037: at the end, and not before, the text joins the earlier ones, whichever way it ends. The document has no step to
/// undo.
#[test]
fn earlier_texts_when_the_search_ends_should_have_its_text() {
    for keys in ["enter", "escape", "right"] {
        // Arrange
        let mut shell = opened(CARTS, 0..0).expect("the shell can be set up");
        shell.press("ctrl-i");
        type_letters(&mut shell, "cart");
        let before = shell.earlier_texts();

        // Act
        shell.press(keys);

        // Assert
        assert_eq!((before, shell.earlier_texts()), (Vec::new(), vec!["cart".to_owned()]), "{keys}");
        assert_eq!(undo_steps(&shell), Vec::<String>::new(), "{keys}");
    }
}

/// Covers QUICKFIND-037 and AGENTS.md rule 62: both commands are for the user only, and they need a document.
#[test]
fn commands_when_an_agent_runs_them_or_no_document_is_open_should_do_nothing() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let without_document = [FORWARDS, BACKWARDS].map(|command| shell.is_enabled(command));
    shell.open("Shop.txt", CARTS).expect("the file opens");
    shell.focus_document();

    for command in [FORWARDS, BACKWARDS] {
        // Act
        let outcome = shell.run_as_an_agent(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(shell.state(STATE), Value::Null, "{command}");
        let registered = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(command)));
        assert!(registered.is_some_and(|known| matches!(known.agent_access, AgentAccess::UserOnly { .. })), "{command} is not for the user only");
        assert!(shell.is_enabled(command), "{command}");
    }
    assert_eq!(without_document, [false; 2]);
    assert!(shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(FORWARDS))), "the row in the menu is still red");
}
