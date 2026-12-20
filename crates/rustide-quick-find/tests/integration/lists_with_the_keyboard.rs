//! Integration tests for the lists of the box of Quick Find with the keyboard (QUICKFIND-056).
//!
//! The spec does not say which row an open list begins with, so the tests compare what more and more presses of arrow down lead to.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{
    find_box::{FIND_NEXT_MENU, FIND_NEXT_MENU_BUTTON, PLACE, PLACE_LIST, TEXT_LIST, TEXT_LIST_BUTTON, click, is_drawn, register_find_in_files},
    quick_find_shell::{FIND_NEXT, QUICK_FIND, QuickFindShell, places_of},
};

/// The texts that were searched for, the latest first, as the list has them.
const EARLIER: [&str; 5] = ["fifth", "fourth", "third", "second", "first"];

/// The text of the document, with every one of [`EARLIER`] and three carts.
const SHOP: &str = "first second third fourth fifth\ncart\ncart\ncart\n";

/// More presses of arrow down than any of the lists has rows.
const MANY_ROWS: usize = 12;

/// Returns a shell where each of [`EARLIER`] was searched for, whose box is open with the text "cart" and has the focus.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let mut shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    for text in EARLIER.iter().rev() {
        shell.find(text);
        shell.run(FIND_NEXT, &[]);
    }
    shell.run(QUICK_FIND, &[]);
    shell.press("ctrl-a");
    shell.type_text("cart");
    Ok(shell)
}

/// Returns the field `field` of the box of the active document.
fn shown(shell: &QuickFindShell, field: &str) -> Value {
    shell.active_box().get(field).cloned().unwrap_or_default()
}

/// Presses arrow down `count` times.
fn press_down(shell: &mut QuickFindShell, count: usize) {
    for _ in 0..count {
        shell.press("down");
    }
}

/// Covers QUICKFIND-056: arrow down in the search text opens the list of earlier texts, and the state names it. The document's caret stays.
#[test]
fn search_text_when_down_is_pressed_should_open_the_earlier_texts() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let before = (shell.active_box()["openList"].clone(), is_drawn(&mut shell, TEXT_LIST), shell.selection());

    // Act
    shell.press("down");

    // Assert
    assert!(shell.active_box().get("openList").is_some(), "the state has no openList: {}", shell.active_box());
    assert_eq!((&before.0, before.1), (&Value::Null, false));
    assert_eq!((shown(&shell, "openList"), is_drawn(&mut shell, TEXT_LIST)), (json!("earlier-texts"), true));
    assert_eq!((shown(&shell, "text"), shell.selection()), (json!("cart"), before.2));
}

/// Covers QUICKFIND-056: each press of arrow down goes one row further, and Enter takes the row: its text is in the box and the list is closed. As with a
/// click, the caret goes to no match.
#[test]
fn earlier_texts_when_enter_is_pressed_should_take_the_row_that_the_arrows_went_to() {
    // Arrange
    let mut taken = Vec::new();

    for count in 1..=3 {
        let mut shell = opened().expect("the box opens");
        let selected = shell.selection();
        shell.press("down");

        // Act
        press_down(&mut shell, count);
        shell.press("enter");

        // Assert
        let text = shown(&shell, "text");
        assert_eq!((shown(&shell, "openList"), shown(&shell, "isOpen")), (Value::Null, json!(true)), "{count}");
        assert_eq!((is_drawn(&mut shell, TEXT_LIST), shell.selection()), (false, selected), "{count}");
        taken.push(EARLIER.iter().position(|earlier| text == *earlier).expect("an earlier text is in the box"));
    }
    assert!(taken.windows(2).all(|pair| pair[1] == pair[0] + 1), "the rows {taken:?} do not follow each other");
}

/// Covers QUICKFIND-056: arrow up goes back the way that arrow down came.
#[test]
fn earlier_texts_when_up_is_pressed_should_go_back_one_row() {
    // Arrange
    let texts = ["down down enter", "down down down up enter", "down down down enter"].map(|keys| {
        let mut shell = opened().expect("the box opens");
        shell.press("down");

        // Act
        shell.press(keys);
        shown(&shell, "text")
    });

    // Assert
    assert_eq!(texts[0], texts[1]);
    assert_ne!(texts[0], texts[2]);
}

/// Covers QUICKFIND-004 and QUICKFIND-056: Esc closes the list and nothing else. The text stays, and what is typed next goes into the box.
#[test]
fn earlier_texts_when_escape_is_pressed_should_close_and_change_nothing() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    shell.press("down");
    press_down(&mut shell, 2);

    // Act
    shell.press("escape");

    // Assert
    let after = ["openList", "text", "isOpen"].map(|field| shown(&shell, field));
    assert_eq!(after, [Value::Null, json!("cart"), json!(true)]);
    assert!(!is_drawn(&mut shell, TEXT_LIST));
    shell.press("end");
    shell.type_text("s");
    assert_eq!((shown(&shell, "text"), shell.text()), (json!("carts"), SHOP.to_owned()));
}

/// Covers QUICKFIND-055 and QUICKFIND-056: the entry "Find In Files..." below the texts is a row for the keyboard too.
#[test]
fn earlier_texts_when_the_arrows_go_to_the_end_should_reach_find_in_files() {
    // Arrange
    let mut counts = Vec::new();

    for count in 0..MANY_ROWS {
        let mut shell = opened().expect("the box opens");
        let commands_run = register_find_in_files(&shell).expect("the commands are free");
        shell.press("down");

        // Act
        press_down(&mut shell, count);
        shell.press("enter");

        // Assert
        if commands_run.borrow().contains(&"edit.find-in-files") {
            counts.push(count);
        }
    }
    let first = counts.first().copied().expect("no number of presses reaches the entry");
    assert!(first >= EARLIER.len() - 1, "the entry comes after {first} presses, before the texts");
}

/// Covers QUICKFIND-056: a list that the mouse opened has the same name in the state and is closed by Esc, and then none is open.
#[test]
fn open_list_when_a_list_is_opened_by_a_click_should_name_it_until_escape() {
    for (opener, list, name) in
        [(TEXT_LIST_BUTTON, TEXT_LIST, "earlier-texts"), (FIND_NEXT_MENU_BUTTON, FIND_NEXT_MENU, "find-next"), (PLACE, PLACE_LIST, "places")]
    {
        // Arrange
        let mut shell = opened().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");

        // Act
        click(&mut shell, opener);
        let while_open = (shown(&shell, "openList"), is_drawn(&mut shell, list));
        shell.press("escape");

        // Assert
        assert_eq!(while_open, (json!(name), true), "{name}");
        assert_eq!((shown(&shell, "openList"), is_drawn(&mut shell, list)), (Value::Null, false), "{name}");
        assert_eq!(shown(&shell, "isOpen"), true, "{name}");
    }
}

/// Covers QUICKFIND-056: in the menu of Find Next the arrows go from Find Next to Find Previous to Find All, and Enter runs the command of the row.
#[test]
fn find_next_menu_when_enter_is_pressed_should_run_the_command_of_the_row() {
    // Arrange
    let carts = places_of("cart", SHOP);
    let mut commands = Vec::new();

    for count in 0..MANY_ROWS {
        let mut shell = opened().expect("the box opens");
        let commands_run = register_find_in_files(&shell).expect("the commands are free");
        shell.select(carts[1].clone());
        click(&mut shell, FIND_NEXT_MENU_BUTTON);

        // Act
        press_down(&mut shell, count);
        shell.press("enter");

        // Assert
        let command = if commands_run.borrow().contains(&"find-in-files.find-all") {
            "all"
        } else if shell.selection() == carts[2] {
            "next"
        } else if shell.selection() == carts[0] {
            "previous"
        } else {
            "none"
        };
        assert!(command == "none" || shown(&shell, "openList").is_null(), "{count}: the menu is still open");
        commands.push(command);
    }
    let first = commands.iter().position(|command| *command == "next").expect("no number of presses reaches Find Next");
    assert_eq!(commands.get(first..first + 3), Some(&["next", "previous", "all"][..]), "{commands:?}");
}

/// Covers QUICKFIND-030, QUICKFIND-056 and AGENTS.md rule 30: Enter takes a place in the list, which closes it, and never one that does nothing yet. Nothing is
/// searched for by that, and the document keeps its selection.
#[test]
fn place_list_when_enter_is_pressed_should_take_only_a_place_that_works() {
    // Arrange
    let mut taken = BTreeSet::new();

    for count in 0..MANY_ROWS {
        let mut shell = opened().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");
        let before = (shown(&shell, "text"), shell.selection());
        click(&mut shell, PLACE);

        // Act
        press_down(&mut shell, count);
        shell.press("enter");

        // Assert
        let (place, places) = (shown(&shell, "place"), shown(&shell, "places"));
        assert_eq!((shown(&shell, "text"), shell.selection()), before, "{count}");
        assert_eq!(shown(&shell, "openList").is_null(), !is_drawn(&mut shell, PLACE_LIST), "{count}");
        let is_working = |known: &Value| known["name"] == place && known["isImplemented"] == true;
        assert!(places.as_array().is_some_and(|all| all.iter().any(is_working)), "{count}: {place} of {places}");
        if shown(&shell, "openList").is_null() {
            taken.insert(place.as_str().unwrap_or_default().to_owned());
        }
    }
    for place in ["current-document", "all-open-documents"] {
        assert!(taken.contains(place), "Enter never takes {place}, only {taken:?}");
    }
}

/// Covers QUICKFIND-006 and QUICKFIND-056: a list belongs to the box of its document, so that of another document says that none is open.
#[test]
fn boxes_state_when_a_list_is_open_should_name_it_for_its_document_only() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    let other = shell.open("Other.txt", SHOP).expect("the file opens");
    shell.find("cart");
    shell.run(FIND_NEXT, &[]);
    let active = shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    shell.press("down");

    // Assert
    let open_list = |path: &str| shell.box_of(path).get("openList").cloned();
    assert_eq!((open_list(&active), open_list(&other)), (Some(json!("earlier-texts")), Some(Value::Null)));
}
