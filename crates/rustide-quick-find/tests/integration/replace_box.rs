//! Integration tests for the box with the row for the new text: its two forms, its arrangement, the mouse and the keys (QUICKFIND-001, QUICKFIND-008,
//! QUICKFIND-023, QUICKFIND-050).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    find_box::{
        BOX, CLOSE_BUTTON, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, FOCUS_LINE, GRIP, OPTION_BUTTONS, PLACE, REPLACE_SWITCH, TEXT, bounds_of, click, drag_grip,
        is_drawn, is_same_place,
    },
    quick_find_shell::{QUICK_FIND, QuickFindShell, places_of},
    replace_shell::{
        NEW_TEXT, PRESERVE_CASE_BUTTON, QUICK_REPLACE, REPLACE_ALL, REPLACE_ALL_BUTTON, REPLACE_NEXT, REPLACE_NEXT_BUTTON, UNDO, ready_to_replace,
    },
};

/// The text of the document.
const SHOP: &str = "cart one\ncart two\n";

/// The parts that only the form with Replace has.
const REPLACE_PARTS: [&str; 4] = [NEW_TEXT, REPLACE_NEXT_BUTTON, REPLACE_ALL_BUTTON, PRESERVE_CASE_BUTTON];

/// Returns a shell whose box was opened by `command` over a document with the caret at a word.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(command: &'static str) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.run(command, &[]);
    Ok(shell)
}

/// Returns whether the state says that the row for the new text is there, and which of its parts are drawn.
fn form(shell: &mut QuickFindShell) -> (Value, [bool; 4]) {
    (shell.active_box().get("isReplaceShown").cloned().unwrap_or_default(), REPLACE_PARTS.map(|part| is_drawn(shell, part)))
}

/// Covers QUICKFIND-001 and QUICKFIND-023: each command shows its own form, also over an open box, and the button switches between them.
#[test]
fn quick_replace_when_run_should_show_the_row_for_the_new_text_until_quick_find_takes_it_away() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    let (with, without) = ((json!(true), [true; 4]), (json!(false), [false; 4]));

    for (command, expected) in [(QUICK_REPLACE, &with), (QUICK_REPLACE, &with), (QUICK_FIND, &without), (QUICK_FIND, &without), (QUICK_REPLACE, &with)] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!((outcome, &form(&mut shell)), (CommandOutcome::Completed, expected), "{command}");
        assert_eq!(shell.active_box()["text"], "cart", "{command}");
    }
    for expected in [&without, &with] {
        click(&mut shell, REPLACE_SWITCH);
        assert_eq!((&form(&mut shell), &shell.active_box()["text"]), (expected, &json!("cart")), "the button");
    }
}

/// Covers QUICKFIND-050: the row stands between the two others, as wide as the search text, and the options with Preserve case move down by as much as the box
/// grows. Everything else keeps its place.
#[test]
fn box_when_it_has_the_row_for_the_new_text_should_grow_by_that_row() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    let fixed = [TEXT, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, CLOSE_BUTTON, REPLACE_SWITCH];
    let before = fixed.map(|part| bounds_of(&mut shell, part));
    let [box_before, place_before, grip_before] = [BOX, PLACE, GRIP].map(|part| bounds_of(&mut shell, part));
    let options_before = OPTION_BUTTONS.map(|part| bounds_of(&mut shell, part));

    // Act
    shell.run(QUICK_REPLACE, &[]);

    // Assert
    let [whole, text, new_text, next, all] = [BOX, TEXT, NEW_TEXT, REPLACE_NEXT_BUTTON, REPLACE_ALL_BUTTON].map(|part| bounds_of(&mut shell, part));
    let grown = whole.size.height - box_before.size.height;
    assert_eq!(fixed.map(|part| bounds_of(&mut shell, part)), before);
    assert_eq!((whole.origin, whole.size.width), (box_before.origin, box_before.size.width));
    assert!(
        new_text.top() >= text.bottom() && is_same_place(new_text.left(), text.left()) && is_same_place(new_text.right(), text.right()),
        "{text:?}, {new_text:?}"
    );
    assert!(new_text.right() <= next.left() && next.right() <= all.left() && all.right() <= whole.right(), "{new_text:?}, {next:?}, {all:?}");
    assert!([next, all].iter().all(|button| new_text.top() <= button.center().y && button.center().y <= new_text.bottom()), "{new_text:?}, {next:?}, {all:?}");
    let options = OPTION_BUTTONS.map(|part| bounds_of(&mut shell, part));
    for (option, option_before) in options.iter().zip(options_before) {
        assert!(
            is_same_place(option.left(), option_before.left()) && is_same_place(option.top(), option_before.top() + grown),
            "{option:?}, {option_before:?}"
        );
    }
    let [preserve, place, grip] = [PRESERVE_CASE_BUTTON, PLACE, GRIP].map(|part| bounds_of(&mut shell, part));
    assert!(options[0].top() >= new_text.bottom() && is_same_place(preserve.top(), options[0].top()), "{options:?}, {preserve:?}");
    assert!(options[2].right() <= preserve.left() && preserve.right() <= place.left(), "{options:?}, {preserve:?}, {place:?}");
    assert!(place.left() > place_before.left() && is_same_place(place.right(), place_before.right()), "{place:?}, {place_before:?}");
    assert!(is_same_place(grip.top(), grip_before.top() + grown) && place.bottom() <= whole.bottom(), "{grip:?}, {grip_before:?}");
}

/// Covers QUICKFIND-050 and QUICKFIND-054: the new text becomes as wide as the search text when the box does.
#[test]
fn grip_when_dragged_should_widen_the_new_text_as_the_search_text() {
    // Arrange
    let mut shell = opened(QUICK_REPLACE).expect("the box opens");
    let before = bounds_of(&mut shell, NEW_TEXT);

    // Act
    drag_grip(&mut shell, -150.0);

    // Assert
    let [text, new_text] = [TEXT, NEW_TEXT].map(|part| bounds_of(&mut shell, part));
    assert!(new_text.size.width > before.size.width, "{before:?}, {new_text:?}");
    assert!(is_same_place(text.left(), new_text.left()) && is_same_place(text.right(), new_text.right()), "{text:?}, {new_text:?}");
}

/// Covers QUICKFIND-008 and QUICKFIND-023: from Ctrl+H to the replaced text with the keyboard alone. Typing goes first into the search text, whose word is
/// selected, then with Tab into the new text, and Shift+Tab goes back.
#[test]
fn tab_when_pressed_in_the_box_should_go_between_the_two_texts() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    let mut seen = Vec::new();

    // Act
    for (keys, typed) in [("ctrl-h", "two"), ("tab", "2"), ("shift-tab", "x"), ("tab", "3")] {
        shell.press(keys);
        shell.type_text(typed);
        let shown = shell.active_box();
        seen.push([shown["text"].as_str().unwrap_or_default().to_owned(), shown["newText"].as_str().unwrap_or_default().to_owned()]);
    }

    // Assert
    assert_eq!(seen[..2], [["two", ""], ["two", "2"]]);
    assert!(seen[2][0].ends_with('x') && seen[2][1] == "2", "{seen:?}");
    assert!(seen[3][0] == seen[2][0] && seen[3][1].ends_with('3'), "{seen:?}");
    assert_eq!(shell.text(), SHOP);
    assert!(is_drawn(&mut shell, FOCUS_LINE), "the focus is in the box");
}

/// Covers QUICKFIND-008, QUICKFIND-020, QUICKFIND-021 and QUICKFIND-023: the keys replace from both texts and leave the focus there, so that typing goes on in
/// the same one.
#[test]
fn replace_keys_when_pressed_should_replace_and_leave_the_focus() {
    let (next, all) = ("bag one\ncart two\n", "bag one\nbag two\n");
    let cases = [("alt-r", false, next), ("alt-r", true, next), ("enter", true, next), ("alt-a", false, all), ("alt-a", true, all)];
    for (keys, is_in_new_text, expected) in cases {
        // Arrange
        let mut shell = ready_to_replace(SHOP, ("cart", "bag")).expect("the box opens");
        shell.select(0..4);
        if is_in_new_text {
            shell.press("tab");
        }

        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.text(), expected, "{keys}, {is_in_new_text}");
        shell.type_text("x");
        let shown = shell.active_box();
        let typed = |name: &str| shown[name].as_str().is_some_and(|text| text.contains('x'));
        assert_eq!((typed("text"), typed("newText")), (!is_in_new_text, is_in_new_text), "{keys}: {shown}");
        assert_eq!(shell.text(), expected, "{keys}, {is_in_new_text}");
    }
}

/// Covers QUICKFIND-011: Enter in the search text still finds and replaces nothing.
#[test]
fn enter_when_pressed_in_the_search_text_should_only_find() {
    // Arrange
    let mut shell = ready_to_replace(SHOP, ("cart", "bag")).expect("the box opens");

    // Act
    let selected = [0, 1].map(|_| {
        shell.press("enter");
        shell.selection()
    });

    // Assert
    assert_eq!(selected.to_vec(), places_of("cart", SHOP));
    assert_eq!(shell.text(), SHOP);
}

/// Covers QUICKFIND-023: without the row the keys of replacing do nothing, neither in the document nor in the menu bar.
#[test]
fn replace_keys_when_the_row_is_not_there_should_do_nothing() {
    for keys in ["alt-r", "alt-a"] {
        // Arrange
        let mut shell = ready_to_replace(SHOP, ("cart", "bag")).expect("the box opens");
        shell.press("ctrl-f");
        shell.select(0..4);
        let before = shell.active_box();

        // Act
        shell.press(keys);

        // Assert
        assert_eq!((shell.text().as_str(), shell.active_box()), (SHOP, before), "{keys}");
        shell.type_text("two");
        assert_eq!(shell.active_box()["text"], "two", "{keys}: the focus is in the box, and its text was selected");
    }
}

/// Covers QUICKFIND-002 and QUICKFIND-020 to QUICKFIND-022: the buttons do what the keys do, and Preserve case goes on and off.
#[test]
fn replace_buttons_when_clicked_should_replace() {
    // Arrange
    let mut shell = ready_to_replace("CART one\nCart two\ncart three\n", ("cart", "bag")).expect("the box opens");
    shell.select(0..4);

    // Act
    let preserves = [0, 1, 2].map(|_| {
        click(&mut shell, PRESERVE_CASE_BUTTON);
        shell.active_box()["preserveCase"].clone()
    });
    click(&mut shell, REPLACE_NEXT_BUTTON);
    let after_next = shell.text();
    click(&mut shell, REPLACE_ALL_BUTTON);

    // Assert
    assert_eq!(preserves, [json!(true), json!(false), json!(true)]);
    assert_eq!(after_next, "BAG one\nCart two\ncart three\n");
    assert_eq!(shell.text(), "BAG one\nBag two\nbag three\n");
}

/// Covers QUICKFIND-004: Esc in the new text closes the box, and the keys go to the document again.
#[test]
fn escape_when_pressed_in_the_new_text_should_close_the_box() {
    // Arrange
    let mut shell = ready_to_replace(SHOP, ("cart", "bag")).expect("the box opens");
    shell.press("tab");

    // Act
    shell.press("escape");

    // Assert
    assert_eq!(shell.active_box()["isOpen"], false);
    shell.type_text("my ");
    assert_eq!(shell.text(), format!("my {SHOP}"));
}

/// Covers QUICKFIND-008 and UNDOREDO-012: each text has its own history, and the document's is another one.
#[test]
fn undo_when_the_focus_is_in_the_new_text_should_take_back_the_typing_there() {
    // Arrange
    let mut shell = ready_to_replace(SHOP, ("cart", "")).expect("the box opens");
    shell.press("tab");
    shell.type_text("bag");

    // Act
    shell.run(UNDO, &[]);

    // Assert
    let shown = shell.active_box();
    assert_eq!((&shown["text"], shell.text().as_str()), (&json!("cart"), SHOP));
    assert!(shown["newText"].as_str().is_some_and(|left| left != "bag" && "bag".starts_with(left)), "{shown}");
}

/// Covers AGENTS.md rule 22 and QUICKFIND-006: there is nothing to replace in without a document.
#[test]
fn is_enabled_when_no_document_is_open_should_be_off_for_the_commands_that_replace() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let commands = [QUICK_REPLACE, REPLACE_NEXT, REPLACE_ALL];

    // Act
    let enabled = commands.map(|command| shell.is_enabled(command));

    // Assert
    assert_eq!(enabled, [false; 3]);
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run(QUICK_REPLACE, &[]);
    assert_eq!(commands.map(|command| shell.is_enabled(command)), [true; 3]);
}

/// Covers QUICKFIND-002 and QUICKFIND-008: in either text Alt+V switches Preserve case on and off and types nothing. Without the row it does nothing.
#[test]
fn alt_v_when_pressed_in_the_box_should_switch_preserve_case() {
    // Arrange
    let mut shell = ready_to_replace(SHOP, ("cart", "bag")).expect("the box opens");

    for part in [TEXT, NEW_TEXT] {
        for expected in [true, false] {
            click(&mut shell, part);

            // Act
            shell.press("alt-v");

            // Assert
            let shown = shell.active_box();
            assert_eq!([&shown["preserveCase"], &shown["text"], &shown["newText"]], [&json!(expected), &json!("cart"), &json!("bag")], "in {part}");
        }
    }
    shell.press("ctrl-f");
    let before = shell.active_box();
    shell.press("alt-v");
    assert_eq!((shell.active_box(), before["isReplaceShown"].clone(), shell.text().as_str()), (before, json!(false), SHOP));
}
