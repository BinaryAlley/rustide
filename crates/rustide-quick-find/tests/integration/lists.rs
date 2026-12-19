//! Integration tests for the lists of the box of Quick Find: the earlier texts and the menu of Find Next (QUICKFIND-004, QUICKFIND-052, QUICKFIND-055).

use gpui::px;
use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::json;

use crate::{
    find_box::{
        BOX, CommandsRun, FIND_IN_FILES_ROW, FIND_NEXT_MENU, FIND_NEXT_MENU_BUTTON, PLACE, PLACE_LIST, TEXT, TEXT_LIST, TEXT_LIST_BUTTON, TEXT_LIST_HEADING,
        bounds_of, click, is_drawn, is_same_place, menu_row, register_find_in_files, text_row,
    },
    quick_find_shell::{CLOSE, FIND_NEXT, QUICK_FIND, QuickFindShell, places_of},
};

/// The command behind "Find In Files..." (QUICKFIND-043).
const FIND_IN_FILES: &str = "quick-find.find-in-files";

/// How wide the window is, at whose right end the box stands.
const WINDOW_WIDTH: f32 = 1_600.0;

/// The text of the document.
const SHOP: &str = "one cart\ntwo cart\nthree cart\n";

/// Returns a shell where "one", "two" and "three" were searched for, and whose box is open.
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
    Ok(shell)
}

/// Covers QUICKFIND-052 and QUICKFIND-055: the list begins at the lower left corner of the search text and has a row for each text, then the heading, then
/// "Find In Files...".
#[test]
fn earlier_texts_when_opened_should_list_the_texts_and_then_find_in_files() {
    // Arrange
    let mut shell = opened_after_searches().expect("the box opens");
    register_find_in_files(&shell).expect("the commands are free");

    // Act
    click(&mut shell, TEXT_LIST_BUTTON);

    // Assert
    let (list, text) = (bounds_of(&mut shell, TEXT_LIST), bounds_of(&mut shell, TEXT));
    assert!(is_same_place(list.left(), text.left()) && is_same_place(list.top(), text.bottom()), "{list:?} below {text:?}");
    let parts = [text_row(0), text_row(1), text_row(2), TEXT_LIST_HEADING, FIND_IN_FILES_ROW].map(|part| bounds_of(&mut shell, part));
    assert!(parts.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "{parts:?}");
    assert!(parts.iter().all(|part| part.top() >= list.top() && part.bottom() <= list.bottom()), "{parts:?} in {list:?}");
    assert!(!is_drawn(&mut shell, text_row(3)));
}

/// Covers QUICKFIND-052: the latest text comes first, and a click puts one into the box and searches for it.
#[test]
fn earlier_texts_when_one_is_clicked_should_search_for_it() {
    for (row, expected) in [(0, "three"), (1, "two"), (2, "one")] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        shell.choose("text", "cart");
        let selected = shell.selection();
        click(&mut shell, TEXT_LIST_BUTTON);

        // Act
        click(&mut shell, text_row(row));

        // Assert
        let shown = shell.active_box();
        assert_eq!((&shown["isOpen"], &shown["text"], &shown["matchCount"]), (&json!(true), &json!(expected), &json!(1)), "{expected}");
        assert!(!is_drawn(&mut shell, TEXT_LIST), "{expected}: the list is still open");
        assert_eq!(shell.selection(), selected, "{expected}: choosing a text goes to no match yet");
    }
}

/// Covers QUICKFIND-052: without an earlier text the list begins with the heading.
#[test]
fn earlier_texts_when_there_are_none_should_begin_with_the_heading() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    register_find_in_files(&shell).expect("the commands are free");
    shell.open("Empty.txt", "\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    click(&mut shell, TEXT_LIST_BUTTON);

    // Assert
    assert!(!is_drawn(&mut shell, text_row(0)));
    assert!(bounds_of(&mut shell, TEXT_LIST_HEADING).bottom() <= bounds_of(&mut shell, FIND_IN_FILES_ROW).top());
}

/// Covers QUICKFIND-055 and AGENTS.md rule 60: the entry opens Find in Files, and is not there without that feature.
#[test]
fn find_in_files_entry_when_the_feature_is_there_should_open_it() {
    for has_feature in [true, false] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        let commands_run = if has_feature { register_find_in_files(&shell).expect("the commands are free") } else { CommandsRun::default() };
        click(&mut shell, TEXT_LIST_BUTTON);
        let is_listed = is_drawn(&mut shell, FIND_IN_FILES_ROW);

        // Act
        if is_listed {
            click(&mut shell, FIND_IN_FILES_ROW);
        }

        // Assert
        assert_eq!(is_listed, has_feature);
        assert_eq!(commands_run.borrow().contains(&"edit.find-in-files"), has_feature, "{commands_run:?}");
        let outcome = shell.run(FIND_IN_FILES, &[]);
        assert_eq!(outcome == CommandOutcome::Completed, has_feature, "{outcome:?}");
    }
}

/// Covers QUICKFIND-043: it would change what the user has in Find in Files, so it is for the user only.
#[test]
fn find_in_files_command_when_an_agent_runs_it_should_refuse() {
    // Arrange
    let shell = opened_after_searches().expect("the box opens");
    let commands_run = register_find_in_files(&shell).expect("the commands are free");

    // Act
    let outcome = shell.run_as_an_agent(FIND_IN_FILES, &[]);

    // Assert
    let registered = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(FIND_IN_FILES)));
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(registered.is_some_and(|command| matches!(command.agent_access, AgentAccess::UserOnly { .. })));
    assert!(commands_run.borrow().is_empty(), "{commands_run:?}");
}

/// Covers QUICKFIND-052: the menu begins below the first row at its small arrow, or further left where the window ends, and its three rows do what their names
/// say.
#[test]
fn find_next_menu_when_a_row_is_clicked_should_run_its_command() {
    let carts = places_of("cart", SHOP);
    for (row, expected, runs_find_all) in [(0, 2, false), (1, 0, false), (2, 1, true)] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        let commands_run = register_find_in_files(&shell).expect("the commands are free");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("cart");
        shell.select(carts[1].clone());
        click(&mut shell, FIND_NEXT_MENU_BUTTON);
        let [menu, button, text, whole] = [FIND_NEXT_MENU, FIND_NEXT_MENU_BUTTON, TEXT, BOX].map(|part| bounds_of(&mut shell, part));
        let has_more = is_drawn(&mut shell, menu_row(3));

        // Act
        click(&mut shell, menu_row(row));

        // Assert
        let is_held_by_the_window = menu.left() < button.left() && menu.right() > px(WINDOW_WIDTH - 20.0);
        assert!(is_same_place(menu.left(), button.left()) || is_held_by_the_window, "{menu:?}, {button:?}");
        assert!(menu.top() >= text.center().y && menu.top() < whole.bottom(), "{menu:?} is not below the first row: {text:?}, {whole:?}");
        assert!(!has_more && !is_drawn(&mut shell, FIND_NEXT_MENU), "row {row}");
        assert_eq!(shell.selection(), carts[expected], "row {row}");
        assert_eq!(commands_run.borrow().contains(&"find-in-files.find-all"), runs_find_all, "row {row}: {commands_run:?}");
    }
}

/// Covers QUICKFIND-004: Esc closes an open list or menu first, and the box the next time.
#[test]
fn escape_when_a_list_is_open_should_close_it_before_the_box() {
    for (opener, list) in [(TEXT_LIST_BUTTON, TEXT_LIST), (FIND_NEXT_MENU_BUTTON, FIND_NEXT_MENU), (PLACE, PLACE_LIST)] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");
        click(&mut shell, opener);
        let was_open = is_drawn(&mut shell, list);

        // Act
        shell.press("escape");
        let after_once = (is_drawn(&mut shell, list), shell.active_box()["isOpen"].clone());
        shell.press("escape");

        // Assert
        assert!(was_open, "{list}");
        assert_eq!(after_once, (false, json!(true)), "{list}");
        assert_eq!(shell.active_box()["isOpen"], false, "{list}");
    }
}

/// Covers QUICKFIND-052: no list stays open over a document whose box is gone.
#[test]
fn close_when_a_list_is_open_should_close_that_too() {
    for (opener, list) in [(TEXT_LIST_BUTTON, TEXT_LIST), (PLACE, PLACE_LIST)] {
        // Arrange
        let mut shell = opened_after_searches().expect("the box opens");
        register_find_in_files(&shell).expect("the commands are free");
        click(&mut shell, opener);
        let was_open = is_drawn(&mut shell, list);

        // Act
        shell.run(CLOSE, &[]);

        // Assert
        assert!(was_open, "{list}");
        assert!(!is_drawn(&mut shell, list) && !is_drawn(&mut shell, BOX), "{list}");
    }
}
