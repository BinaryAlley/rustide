//! Integration tests for the buttons in the box of Quick Find, pressed with the mouse (QUICKFIND-002, QUICKFIND-053).

use serde_json::{Value, json};

use crate::{
    find_box::{
        BOX, CLEAR_TEXT, CLOSE_BUTTON, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, OPTION_BUTTONS, TEXT, TEXT_LIST_BUTTON, bounds_of, click, is_drawn, menu_row,
    },
    quick_find_shell::{FIND_NEXT, QUICK_FIND, QuickFindShell, places_of},
};

/// The text of the document.
const SHOP: &str = "cart one\ncart two\n";

/// Returns a shell whose box is open with the word "cart".
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.run(QUICK_FIND, &[]);
    Ok(shell)
}

/// Covers QUICKFIND-053: the cross is in the search text, before the arrow of the list, and only while there is a text.
#[test]
fn cross_when_the_text_changes_should_be_there_only_with_a_text() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let [text, cross, arrow] = [TEXT, CLEAR_TEXT, TEXT_LIST_BUTTON].map(|part| bounds_of(&mut shell, part));

    // Act
    shell.choose("text", "");
    let when_empty = is_drawn(&mut shell, CLEAR_TEXT);
    shell.type_text("t");
    let when_typed = is_drawn(&mut shell, CLEAR_TEXT);

    // Assert
    assert!(cross.left() > text.center().x && cross.right() <= arrow.left() && arrow.right() <= text.right(), "{text:?}, {cross:?}, {arrow:?}");
    assert_eq!((when_empty, when_typed), (false, true));
    assert_eq!(bounds_of(&mut shell, TEXT), text);
}

/// Covers QUICKFIND-053: the cross empties the box, nothing is found any more, and what the user types next goes into the box.
#[test]
fn cross_when_clicked_should_empty_the_box_and_leave_the_focus_there() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let before = shell.active_box()["matchCount"].clone();

    // Act
    click(&mut shell, CLEAR_TEXT);

    // Assert
    let emptied = shell.active_box();
    assert_eq!(before, json!(2));
    assert_eq!((&emptied["isOpen"], &emptied["text"]), (&json!(true), &json!("")), "{emptied}");
    assert!(emptied["matchCount"].as_u64().is_none_or(|count| count == 0), "{emptied}");
    shell.type_text("two");
    assert_eq!((&shell.active_box()["text"], shell.text().as_str()), (&json!("two"), SHOP));
}

/// Covers QUICKFIND-002 and QUICKFIND-011: the button goes from match to match.
#[test]
fn find_next_button_when_clicked_should_go_to_the_next_match() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    shell.type_text("cart");

    for index in [0, 1] {
        // Act
        click(&mut shell, FIND_NEXT_BUTTON);

        // Assert
        assert_eq!(shell.selection(), places_of("cart", SHOP)[index]);
    }
}

/// Covers QUICKFIND-002 and QUICKFIND-015: each button switches its own option on and off.
#[test]
fn option_buttons_when_clicked_should_switch_their_options() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let names = ["matchCase", "matchWholeWord", "useRegularExpressions"];

    for (button, name) in OPTION_BUTTONS.into_iter().zip(names) {
        for is_on in [true, false] {
            // Act
            click(&mut shell, button);

            // Assert
            let shown = shell.active_box();
            assert_eq!(names.map(|other| shown[other].clone()), names.map(|other| json!(is_on && other == name)), "{name}");
        }
    }
}

/// Covers QUICKFIND-002 and QUICKFIND-004: Close does what Esc does.
#[test]
fn close_button_when_clicked_should_close_the_box_and_go_back_to_the_document() {
    // Arrange
    let mut shell = opened().expect("the box opens");

    // Act
    click(&mut shell, CLOSE_BUTTON);

    // Assert
    assert_eq!(shell.active_box()["isOpen"], false);
    assert_eq!((is_drawn(&mut shell, BOX), shell.selection()), (false, 0..0));
    shell.type_text("my ");
    assert_eq!(shell.text(), format!("my {SHOP}"));
    assert_ne!(shell.active_box(), Value::Null);
}

/// Covers QUICKFIND-052: after Find Previous the button in the box goes to the previous match, until Find Next is used again.
#[test]
fn find_next_button_when_find_previous_was_used_should_go_back() {
    // Arrange
    let text = "cart\n".repeat(6);
    let places = places_of("cart", &text);
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", &text).expect("the file opens");
    shell.find("cart");
    for _ in 0..4 {
        shell.run(FIND_NEXT, &[]);
    }
    let at_first = shell.selection();

    // Act
    click(&mut shell, FIND_NEXT_MENU_BUTTON);
    click(&mut shell, menu_row(1));
    let mut visited = vec![shell.selection()];
    for command in [None, None, Some(FIND_NEXT), None] {
        match command {
            Some(id) => drop(shell.run(id, &[])),
            None => click(&mut shell, FIND_NEXT_BUTTON),
        }
        visited.push(shell.selection());
    }

    // Assert
    assert_eq!(at_first, places[3]);
    assert_eq!(visited, [2, 1, 0, 1, 2].map(|index: usize| places[index].clone()));
}
