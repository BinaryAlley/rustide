//! Integration tests for the lists of the box of Quick Find with the keyboard, and for the state that names the open one (QUICKFIND-056).

use serde_json::{Value, json};

use crate::{
    find_box::{FIND_NEXT_MENU_BUTTON, PLACE, TEXT, TEXT_LIST_BUTTON, bounds_of, click, register_find_in_files, window},
    quick_find_shell::{CLOSE, FIND_NEXT, QUICK_FIND, QuickFindShell, places_of},
};

/// The text of the document.
const SHOP: &str = "one cart\ntwo cart\nthree cart\n";

/// Returns a shell where "one", "two" and "three" were searched for, and whose box is open with "cart" and has the focus.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened_after_searches() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    for text in ["one", "two", "three"] {
        shell.find(text);
        shell.run(FIND_NEXT, &[]);
    }
    shell.find("cart");
    Ok(shell)
}

/// Presses `keys`, separated by spaces, one after the other.
fn press_all(shell: &mut QuickFindShell, keys: &str) {
    for key in keys.split_whitespace() {
        shell.press(key);
    }
}

/// Covers QUICKFIND-056: the state names the list that is open, whatever opened it, and null without one.
#[test]
fn open_list_when_a_list_opens_and_closes_should_name_it() {
    for (opener, expected) in [(TEXT_LIST_BUTTON, "earlier-texts"), (FIND_NEXT_MENU_BUTTON, "find-next"), (PLACE, "places")] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        let before = shell.active_box();

        // Act
        click(&mut shell, opener);
        let opened = shell.active_box();
        shell.press("escape");
        let after_escape = shell.active_box();
        shell.run(CLOSE, &[]);

        // Assert
        let closed = shell.active_box();
        let lists = [&before, &opened, &after_escape, &closed].map(|state| state.get("openList").cloned());
        assert_eq!(lists, [Some(Value::Null), Some(json!(expected)), Some(Value::Null), Some(Value::Null)], "{expected}");
    }
}

/// Covers QUICKFIND-056: from the search text Arrow down opens the list, the arrow keys go from row to row as far as the ends, and Enter takes the row.
#[test]
fn arrow_keys_when_pressed_in_the_search_text_should_open_the_list_and_choose_from_it() {
    let cases =
        [("down", "three"), ("down down", "two"), ("down down down up", "two"), ("down down down down down", "one"), ("down up up", "three"), ("up", "one")];
    for (keys, expected) in cases {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        let selected = shell.selection();

        // Act
        shell.press("down");
        let opened = shell.active_box()["openList"].clone();
        press_all(&mut shell, keys);
        shell.press("enter");

        // Assert
        let shown = shell.active_box();
        assert_eq!(opened, "earlier-texts", "{keys}");
        assert_eq!((&shown["text"], &shown["openList"], &shown["matchCount"]), (&json!(expected), &Value::Null, &json!(1)), "{keys}");
        assert_eq!((shell.selection(), shell.text().as_str()), (selected, SHOP), "{keys}: choosing a text only looks for it");
        shell.type_text("s");
        assert_ne!(shell.active_box()["text"], expected, "{keys}: the focus left the box");
    }
}

/// Covers QUICKFIND-055 and QUICKFIND-056: "Find In Files..." is a row like the others, and the heading above it is none.
#[test]
fn arrow_keys_when_find_in_files_is_there_should_reach_its_entry() {
    for (keys, is_reached) in [("down down down", false), ("down down down down", true), ("up", true), ("up up", false)] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        let commands_run = register_find_in_files(&shell).expect("the commands are free");
        shell.press("down");

        // Act
        press_all(&mut shell, keys);
        shell.press("enter");

        // Assert
        assert_eq!(commands_run.borrow().contains(&"edit.find-in-files"), is_reached, "{keys}: {commands_run:?}");
        assert_eq!(shell.active_box()["text"] == "cart", is_reached, "{keys}");
    }
}

/// Covers QUICKFIND-056: the menu of Find Next works with the keyboard as the lists do.
#[test]
fn arrow_keys_when_the_menu_of_find_next_is_open_should_choose_its_rows() {
    let carts = places_of("cart", SHOP);
    for (keys, expected) in [("down", 2), ("down down", 0), ("up up", 0)] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");
        shell.select(carts[1].clone());
        click(&mut shell, FIND_NEXT_MENU_BUTTON);

        // Act
        press_all(&mut shell, keys);
        shell.press("enter");

        // Assert
        assert_eq!((shell.selection(), &shell.active_box()["openList"]), (carts[expected].clone(), &Value::Null), "{keys}");
    }
}

/// Covers QUICKFIND-030 and QUICKFIND-056: the list of places begins at the present choice, and Enter takes the row that the arrow keys went to. A place that
/// does nothing yet can be reached, and says so.
#[test]
fn arrow_keys_when_the_list_of_places_is_open_should_begin_at_the_present_choice() {
    for keys in ["", "down", "down up", "up"] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");
        let offered = shell.active_box()["places"].as_array().cloned().unwrap_or_default();
        let present = offered.iter().position(|place| place["name"] == "current-document").expect("the document is offered");
        let row = match keys {
            "down" => present + 1,
            "up" => present.saturating_sub(1),
            _ => present,
        };
        let is_working = offered[row]["isImplemented"] == true;
        click(&mut shell, PLACE);

        // Act
        press_all(&mut shell, keys);
        shell.press("enter");

        // Assert
        let shown = shell.active_box();
        let expected = if is_working { &offered[row]["name"] } else { &offered[present]["name"] };
        assert_eq!((&shown["place"], &shown["openList"]), (expected, &Value::Null), "{keys}");
        assert_eq!(shell.status().contains("not implemented"), !is_working, "{keys}: {}", shell.status());
    }
}

/// Covers QUICKFIND-011 and QUICKFIND-056: Enter in a list where no row was gone to closes it and finds, as without the list.
#[test]
fn enter_when_no_row_of_the_open_list_was_gone_to_should_find_the_next_match() {
    // Arrange
    let mut shell = opened_after_searches().expect("the box opens");
    shell.place_caret(0);
    shell.run(QUICK_FIND, &[]);
    shell.choose("text", "cart");
    shell.press("down");

    // Act
    shell.press("enter");

    // Assert
    let shown = shell.active_box();
    assert_eq!((&shown["text"], &shown["openList"]), (&json!("cart"), &Value::Null));
    assert_eq!(shell.selection(), places_of("cart", SHOP)[0]);
}

/// Covers QUICKFIND-056: the pointer and the keys move the same highlight, so the keys go on from the row under the pointer.
#[test]
fn arrow_keys_when_the_pointer_is_on_a_row_should_go_on_from_there() {
    // Arrange
    let mut shell = opened_after_searches().expect("the box opens");
    shell.press("down");
    let row = bounds_of(&mut shell, "quick-find-text-list-row-1").center();
    window(&mut shell).simulate_mouse_move(row, None, gpui::Modifiers::none());
    shell.settle();

    // Act
    press_all(&mut shell, "down enter");

    // Assert
    assert_eq!(shell.active_box()["text"], "one");
}

/// Covers QUICKFIND-056: in the document the arrow keys are the caret's, also while the box is open.
#[test]
fn arrow_down_when_the_document_has_the_focus_should_move_the_caret() {
    // Arrange
    let mut shell = opened_after_searches().expect("the box opens");
    shell.focus_document();
    shell.place_caret(0);

    // Act
    shell.press("down");

    // Assert
    assert_eq!((shell.selection(), &shell.active_box()["openList"]), (9..9, &Value::Null));
    bounds_of(&mut shell, TEXT);
}
