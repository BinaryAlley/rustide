//! Integration tests for what Quick Replace keeps: the new text, the earlier ones and Preserve case, and their list (QUICKFIND-002, QUICKFIND-024,
//! QUICKFIND-025, QUICKFIND-052, QUICKFIND-055).

use std::{cell::Cell, rc::Rc};

use rustide_commands::{AgentAccess, Command, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    find_box::{FIND_IN_FILES_ROW, TEXT_LIST_BUTTON, bounds_of, click, is_drawn, is_same_place, register_find_in_files},
    quick_find_shell::{CLOSE, QUICK_FIND, QuickFindShell, SET_CHOICE},
    replace_shell::{
        NEW_TEXT, NEW_TEXT_LIST, NEW_TEXT_LIST_BUTTON, NEW_TEXT_LIST_HEADING, QUICK_REPLACE, REPLACE_ALL, REPLACE_IN_FILES, REPLACE_IN_FILES_ROW, REPLACE_NEXT,
        open_to_replace, ready_to_replace,
    },
};

/// The setting with the earlier new texts, which Replace in Files has too.
const EARLIER_NEW_TEXTS: &str = "find-in-files.earlier-new-texts";

/// The setting with Preserve case, which Replace in Files has too.
const PRESERVE_CASE: &str = "find-in-files.preserve-case";

/// Returns the earlier new texts, the latest first.
fn earlier_new_texts(shell: &QuickFindShell) -> Vec<String> {
    let setting = Setting { name: EARLIER_NEW_TEXTS, default: Vec::<String>::new(), description: "" };
    shell.context.read(|app| SettingsRegistry::get(app, &setting))
}

/// Returns the row `index` of the list of earlier new texts.
fn new_text_row(index: usize) -> &'static str {
    ["quick-find-new-text-list-row-0", "quick-find-new-text-list-row-1", "quick-find-new-text-list-row-2"].get(index).copied().unwrap_or_default()
}

/// Covers QUICKFIND-024: a new text joins the earlier ones when it replaced something, not while it is typed. An empty one works and is not listed.
#[test]
fn replace_when_a_new_text_is_used_should_make_it_an_earlier_one() {
    for command in [REPLACE_NEXT, REPLACE_ALL] {
        // Arrange
        let shell = ready_to_replace("cart one\n", ("cart", "")).expect("the box opens");
        for typed in ["b", "ba", "bag"] {
            shell.choose("newText", typed);
        }
        shell.select(0..4);
        let while_typing = earlier_new_texts(&shell);

        // Act
        shell.run(command, &[]);
        let after_the_first = earlier_new_texts(&shell);
        open_to_replace(&shell, ("bag", ""));
        shell.select(0..3);
        shell.run(command, &[]);

        // Assert
        assert_eq!((while_typing, after_the_first), (Vec::new(), vec!["bag".to_owned()]), "{command}");
        assert_eq!((shell.text().as_str(), earlier_new_texts(&shell)), (" one\n", vec!["bag".to_owned()]), "{command}");
    }
}

/// Covers QUICKFIND-006 and QUICKFIND-024: each open box keeps its own new text, one that is opened later begins with the last, and Preserve case is the same
/// in all.
#[test]
fn quick_replace_when_two_documents_have_a_box_should_keep_their_new_texts_apart() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let first = shell.open("First.txt", "cart one\n").expect("the file opens");
    open_to_replace(&shell, ("cart", "bag"));
    shell.run(REPLACE_ALL, &[]);
    let second = shell.open("Second.txt", "cart two\n").expect("the file opens");
    shell.run(QUICK_REPLACE, &[]);
    let at_first = shell.box_of(&second)["newText"].clone();

    // Act
    shell.choose("newText", "box");
    shell.choose("preserveCase", "true");

    // Assert
    let boxes = [&first, &second].map(|path| shell.box_of(path));
    assert_eq!(at_first, "bag");
    assert_eq!(boxes.each_ref().map(|shown| shown["newText"].clone()), [json!("bag"), json!("box")]);
    assert_eq!(boxes.each_ref().map(|shown| shown["preserveCase"].clone()), [json!(true), json!(true)]);
}

/// Covers QUICKFIND-005, QUICKFIND-024 and QUICKFIND-025: the last new text and Preserve case are there after a restart, under the names of Replace in Files.
#[test]
fn quick_replace_when_rustide_was_started_again_should_begin_with_the_new_text_of_before() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let before = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    before.open("Shop.txt", "cart one\n").expect("the file opens");
    open_to_replace(&before, ("cart", "bag"));
    before.choose("preserveCase", "true");
    before.run(REPLACE_ALL, &[]);
    before.quit();
    let shell = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\n").expect("the file opens");

    // Act
    shell.run(QUICK_REPLACE, &[]);

    // Assert
    let shown = shell.active_box();
    assert_eq!((&shown["newText"], &shown["preserveCase"]), (&json!("bag"), &json!(true)), "{shown}");
    let registered = shell.context.read(SettingsRegistry::settings);
    for name in [EARLIER_NEW_TEXTS, PRESERVE_CASE] {
        assert!(registered.iter().any(|(setting, description)| *setting == name && !description.is_empty()), "{name}");
    }
}

/// Covers QUICKFIND-024: what is chosen in Replace in Files is there in the open box.
#[test]
fn box_when_preserve_case_changes_elsewhere_should_follow_it() {
    // Arrange
    let shell = ready_to_replace("CART\n", ("cart", "bag")).expect("the box opens");

    // Act
    shell.choose_setting(PRESERVE_CASE, Value::Bool(true));

    // Assert
    assert_eq!(shell.active_box()["preserveCase"], true);
    shell.run(REPLACE_ALL, &[]);
    assert_eq!(shell.text(), "BAG\n");
}

/// Covers QUICKFIND-052: the list begins at the lower left corner of the new text, the latest text first, and a click puts one there and replaces nothing.
#[test]
fn earlier_new_texts_when_one_is_clicked_should_put_it_into_the_box() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.choose_setting(EARLIER_NEW_TEXTS, json!(["second", "first"]));
    shell.open("Shop.txt", "cart one\n").expect("the file opens");
    open_to_replace(&shell, ("cart", ""));
    click(&mut shell, NEW_TEXT_LIST_BUTTON);
    let [list, new_text, heading] = [NEW_TEXT_LIST, NEW_TEXT, NEW_TEXT_LIST_HEADING].map(|part| bounds_of(&mut shell, part));
    let rows = [0, 1].map(|index| bounds_of(&mut shell, new_text_row(index)));
    let has_more = is_drawn(&mut shell, new_text_row(2));

    // Act
    click(&mut shell, new_text_row(1));

    // Assert
    assert!(is_same_place(list.left(), new_text.left()) && is_same_place(list.top(), new_text.bottom()), "{list:?} below {new_text:?}");
    assert!(rows[0].bottom() <= rows[1].top() && rows[1].bottom() <= heading.top() && !has_more, "{rows:?}, {heading:?}");
    assert_eq!((&shell.active_box()["newText"], shell.text().as_str()), (&json!("first"), "cart one\n"));
    assert!(!is_drawn(&mut shell, NEW_TEXT_LIST));
}

/// Covers QUICKFIND-004 and QUICKFIND-052: Esc closes the list before the box.
#[test]
fn escape_when_the_list_of_new_texts_is_open_should_close_it_first() {
    // Arrange
    let mut shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");
    click(&mut shell, NEW_TEXT_LIST_BUTTON);
    let was_open = is_drawn(&mut shell, NEW_TEXT_LIST);

    // Act
    shell.press("escape");

    // Assert
    assert!(was_open && !is_drawn(&mut shell, NEW_TEXT_LIST));
    assert_eq!(shell.active_box()["isOpen"], true);
}

/// Covers QUICKFIND-052, QUICKFIND-055 and AGENTS.md rule 60: the entry of this list is the one for replacing, it opens Replace in Files, and it is not there
/// without that feature.
#[test]
fn replace_in_files_entry_when_the_feature_is_there_should_open_it() {
    for has_feature in [true, false] {
        // Arrange
        let mut shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");
        let opened = Rc::new(Cell::new(0));
        if has_feature {
            register_find_in_files(&shell).expect("the commands are free");
            let counted = Rc::clone(&opened);
            let command = Command::new(CommandId::new("edit.replace-in-files"), "Replace in Files");
            let handler = Rc::new(move |_: &_, _: &mut _| {
                counted.set(counted.get() + 1);
                Ok(())
            });
            shell.context.update(|app| CommandDispatcher::register(app, command, Some(handler))).expect("the command is free");
            shell.settle();
        }
        click(&mut shell, NEW_TEXT_LIST_BUTTON);
        let is_listed = [REPLACE_IN_FILES_ROW, FIND_IN_FILES_ROW].map(|row| is_drawn(&mut shell, row));

        // Act
        if is_listed[0] {
            click(&mut shell, REPLACE_IN_FILES_ROW);
        }

        // Assert
        assert_eq!((is_listed, opened.get()), ([has_feature, false], usize::from(has_feature)));
        let outcome = shell.run(REPLACE_IN_FILES, &[]);
        assert_eq!(outcome == CommandOutcome::Completed, has_feature, "{outcome:?}");
    }
}

/// Covers QUICKFIND-055: the list of the search text keeps its own entry in the form with Replace.
#[test]
fn earlier_texts_when_the_row_for_the_new_text_is_there_should_still_end_with_find_in_files() {
    // Arrange
    let mut shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");
    register_find_in_files(&shell).expect("the commands are free");

    // Act
    click(&mut shell, TEXT_LIST_BUTTON);

    // Assert
    assert_eq!([FIND_IN_FILES_ROW, REPLACE_IN_FILES_ROW].map(|row| is_drawn(&mut shell, row)), [true, false]);
}

/// Covers QUICKFIND-025: the choices belong to the user, and nonsense changes nothing.
#[test]
fn set_choice_when_a_choice_of_replacing_is_refused_should_change_nothing() {
    // Arrange
    let shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");
    let before = shell.active_box();

    for (choice, value) in [("newText", "box"), ("preserveCase", "true"), ("isReplaceShown", "false")] {
        // Act
        let outcome = shell.run_as_an_agent(SET_CHOICE, &[("choice", choice), ("value", value)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{choice}: {outcome:?}");
        assert_eq!(shell.active_box(), before, "{choice}");
    }
    for choice in ["preserveCase", "isReplaceShown"] {
        let outcome = shell.run(SET_CHOICE, &[("choice", choice), ("value", "perhaps")]);
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{choice}: {outcome:?}");
        assert_eq!(shell.active_box(), before, "{choice}");
    }
    let registered = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(REPLACE_IN_FILES)));
    assert!(registered.is_some_and(|command| matches!(command.agent_access, AgentAccess::UserOnly { .. })), "Replace In Files... is for the user only");
}

/// Covers QUICKFIND-006 and QUICKFIND-023: the new text is kept while the box shows only the search, and is there when Replace comes back.
#[test]
fn quick_find_when_the_row_for_the_new_text_goes_should_keep_the_new_text() {
    // Arrange
    let shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");

    // Act
    shell.run(QUICK_FIND, &[]);
    shell.run(QUICK_REPLACE, &[]);

    // Assert
    assert_eq!(shell.active_box()["newText"], "bag");
    shell.run(CLOSE, &[]);
    assert_eq!(earlier_new_texts(&shell), Vec::<String>::new(), "it was never used");
}
