//! Integration tests for Quick Find in the [`rustide::Workbench`], beside the features that it works with: Find in Files, with which it shares the text, the
//! options and the results, and Solution Explorer, whose window may have the focus (QUICKFIND-005, QUICKFIND-006, QUICKFIND-011, QUICKFIND-017).

use gpui::{Modifiers, VisualTestContext, px};
use rustide_user_interface::ToolWindowId;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// The text of the document.
const SHOP: &str = "cart one\nCart two\ncart three\n";

/// The names of the options, in both features.
const OPTIONS: [&str; 3] = ["matchCase", "matchWholeWord", "useRegularExpressions"];

/// Returns the entry of the only open document in the state of the boxes.
fn shown(shell: &EditShell) -> Value {
    shell.state("quick-find.boxes").get(0).cloned().unwrap_or_default()
}

/// Returns what is selected in the document, from its start to its end.
fn selection(shell: &EditShell) -> [Value; 2] {
    let editor = shell.editor();
    ["/selection/anchor", "/selection/head"].map(|end| editor.pointer(end).cloned().unwrap_or_default())
}

/// Covers QUICKFIND-001: without a document Ctrl+F opens the window of Find in Files and Ctrl+H its page for replacing. With one they open the box and leave
/// the window alone.
#[test]
fn ctrl_f_when_no_document_is_open_should_open_the_window_of_find_in_files() {
    for (keys, page) in [("ctrl-f", "find"), ("ctrl-h", "replace")] {
        for has_document in [false, true] {
            // Arrange
            let mut shell = EditShell::new().expect("the workbench opens");
            if has_document {
                shell.open("Shop.txt", SHOP).expect("the file opens");
                shell.focus(Place::Document);
            }
            let page_of_window = |asked: &EditShell| {
                let window = ToolWindowId::new("find-in-files");
                let is_open = asked.context.read(|app| asked.workbench.docking.read(app).layout().is_open(window));
                is_open.then(|| asked.state("find-in-files.window")["page"].clone())
            };
            let before = page_of_window(&shell);

            // Act
            shell.press(keys);

            // Assert
            let after = page_of_window(&shell);
            assert_eq!((before, after), (None, (!has_document).then(|| json!(page))), "{keys}, document: {has_document}");
            assert_eq!(shown(&shell)["isOpen"], if has_document { json!(true) } else { Value::Null }, "{keys}, document: {has_document}");
        }
    }
}

/// Covers QUICKFIND-017: the matches of the document, and of no other file, are in the results of Find in Files.
#[test]
fn find_all_when_find_in_files_is_there_should_list_the_matches_of_the_document_there() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Other.txt", SHOP).expect("the file opens");
    let path = shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-find", &[]);
    shell.run("quick-find.set-choice", &[("choice", "matchCase"), ("value", "true")]);

    // Act
    shell.run("quick-find.find-all", &[]);

    // Assert
    let results = shell.state("find-in-files.results");
    let places: Vec<(Value, Value)> = results["results"].as_array().into_iter().flatten().map(|item| (item["path"].clone(), item["line"].clone())).collect();
    assert_eq!(places, [(json!(path), json!(1)), (json!(path), json!(3))], "{results}");
    assert_eq!((&results["search"]["text"], &results["search"]["lookIn"]), (&json!("cart"), &json!("current-document")));
}

/// Covers QUICKFIND-005: what the user chose in one of the two is there in the other, text and options.
#[test]
fn set_choice_when_one_feature_changes_it_should_change_it_in_the_other() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", "\ncart one\n").expect("the file opens");
    let options_of = |state: &Value| OPTIONS.map(|option| state[option].clone());

    // Act
    shell.run("edit.quick-find", &[]);
    shell.run("quick-find.set-choice", &[("choice", "text"), ("value", "one")]);
    shell.run("quick-find.set-choice", &[("choice", "matchCase"), ("value", "true")]);
    shell.run("quick-find.close", &[]);
    let in_find_in_files = shell.state("find-in-files.search");
    shell.run("find-in-files.find-all", &[("text", "cart"), ("matchCase", "false"), ("matchWholeWord", "true"), ("lookIn", "current-document")]);
    shell.run("edit.quick-find", &[]);

    // Assert
    assert_eq!((&in_find_in_files["text"], options_of(&in_find_in_files)), (&json!("one"), [json!(true), json!(false), json!(false)]));
    let in_quick_find = shown(&shell);
    assert_eq!((&in_quick_find["text"], options_of(&in_quick_find)), (&json!("cart"), [json!(false), json!(true), json!(false)]));
    assert_eq!(shell.state("find-in-files.search")["earlierTexts"], json!(["cart", "one"]));
}

/// Covers QUICKFIND-011: F3 acts on the document while a tool window has the focus, which stays there.
#[test]
fn find_keys_when_a_tool_window_has_the_focus_should_find_in_the_document_and_leave_the_focus() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");
    shell.press("escape");
    shell.focus(Place::Tree);

    // Act
    shell.press("f3");
    let first = selection(&shell);
    shell.press("f3");
    let second = selection(&shell);
    shell.press("delete");

    // Assert
    assert_eq!((first, second), ([json!(0), json!(4)], [json!(9), json!(13)]));
    assert_eq!(shell.text(), SHOP, "the document does not have the focus");
}

/// Covers QUICKFIND-006: Ctrl+F in a tool window without one of its own opens the box over the active document, and the keys go there.
#[test]
fn ctrl_f_when_a_tool_window_has_the_focus_should_open_the_box_of_the_document() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.focus(Place::Tree);

    // Act
    shell.press("ctrl-f");
    shell.window.simulate_input("two");
    shell.window.run_until_parked();

    // Assert
    let box_shown = shown(&shell);
    assert_eq!((&box_shown["isOpen"], &box_shown["text"]), (&json!(true), &json!("two")), "{box_shown}");
    assert_eq!(shell.text(), SHOP);
}

/// Covers QUICKFIND-043 and QUICKFIND-055: Find in Files opens on its first page with the text and the options of the box, whatever word the caret is at.
#[test]
fn find_in_files_when_run_from_the_box_should_open_the_window_with_the_text_and_the_options() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-find", &[]);
    shell.run("quick-find.set-choice", &[("choice", "text"), ("value", "t.o")]);
    shell.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);

    // Act
    shell.run("quick-find.find-in-files", &[]);

    // Assert
    let window = shell.state("find-in-files.window");
    let is_checked = |option: &str| {
        let controls = window["controls"].as_array().cloned().unwrap_or_default();
        controls.into_iter().find(|control| control["id"] == option).map(|control| control["isChecked"].clone())
    };
    assert_eq!((&window["page"], &window["text"]), (&json!("find"), &json!("t.o")), "{window}");
    assert_eq!(OPTIONS.map(is_checked), [Some(json!(false)), Some(json!(false)), Some(json!(true))], "{window}");
}

/// Covers QUICKFIND-052: beside Solution Explorer there is room, so the menu of Find Next begins at its small arrow and reaches beyond the editor.
#[test]
fn find_next_menu_when_there_is_room_should_begin_at_its_arrow() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-find", &[]);
    let arrow = shell.window.debug_bounds("quick-find-find-next-menu-button").expect("the arrow is drawn");

    // Act
    let was_drawn = shell.click("quick-find-find-next-menu-button");

    // Assert
    let menu = shell.window.debug_bounds("menu-0").expect("the menu is open");
    let editor = shell.window.debug_bounds("editor-bottom-bar").expect("the editor is drawn");
    assert!(was_drawn && (menu.left() - arrow.left()).abs() < px(2.5), "{menu:?}, {arrow:?}");
    assert!(menu.right() > editor.right(), "{menu:?} over {editor:?}");
}

/// Covers QUICKFIND-022 to QUICKFIND-024 and UNDOREDO-030: from Ctrl+H to the replaced text with the keyboard alone, and back with Ctrl+Z in the document.
#[test]
fn alt_a_when_both_texts_were_typed_should_replace_everything_as_one_step() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.press("ctrl-h");
    shell.window.simulate_input("cart");
    shell.press("tab");
    shell.window.simulate_input("bag");

    // Act
    shell.press("alt-a");
    let replaced = shell.text();
    shell.press("escape");
    shell.press("ctrl-z");

    // Assert
    assert_eq!(replaced, "bag one\nbag two\nbag three\n");
    assert_eq!(shell.text(), SHOP);
}

/// Covers QUICKFIND-024: the new text that was used last and Preserve case are those of Replace in Files too, in both directions.
#[test]
fn replace_all_when_one_feature_replaced_should_share_the_new_text_with_the_other() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-replace", &[]);
    for (choice, value) in [("text", "one"), ("newText", "1"), ("preserveCase", "true")] {
        shell.run("quick-find.set-choice", &[("choice", choice), ("value", value)]);
    }

    // Act
    shell.run("quick-find.replace-all", &[]);
    let in_find_in_files = shell.state("find-in-files.search");
    let options = [("text", "two"), ("newText", "2"), ("preserveCase", "false"), ("lookIn", "current-document")];
    shell.run("find-in-files.replace-all", &options);
    shell.open("Other.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-replace", &[]);

    // Assert
    assert_eq!((&in_find_in_files["earlierNewTexts"], &in_find_in_files["preserveCase"]), (&json!(["1"]), &json!(true)), "{in_find_in_files}");
    let boxes = shell.state("quick-find.boxes");
    let of_the_other = boxes.as_array().into_iter().flatten().find(|shown| shown["path"].as_str().is_some_and(|path| path.ends_with("Other.txt")));
    let shown = of_the_other.expect("the document has a box");
    assert_eq!((&shown["newText"], &shown["preserveCase"]), (&json!("2"), &json!(false)), "{shown}");
}

/// Covers QUICKFIND-025 and QUICKFIND-055: Find in Files opens on its page for replacing, with the text and the options of the box.
#[test]
fn replace_in_files_when_run_from_the_box_should_open_the_page_for_replacing() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-replace", &[]);
    for (choice, value) in [("text", "t.o"), ("useRegularExpressions", "true"), ("newText", "2")] {
        shell.run("quick-find.set-choice", &[("choice", choice), ("value", value)]);
    }

    // Act
    shell.run("quick-find.replace-in-files", &[]);

    // Assert
    let window = shell.state("find-in-files.window");
    assert_eq!([&window["page"], &window["text"], &window["newText"]], [&json!("replace"), &json!("t.o"), &json!("2")], "{window}");
}

/// Covers QUICKFIND-015 and FINDFILES-075: both features list the same expressions with the same explanations, for the search text and for the new text.
#[test]
fn expressions_when_both_features_list_them_should_be_the_same() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("edit.quick-replace", &[]);
    shell.run("quick-find.set-choice", &[("choice", "useRegularExpressions"), ("value", "true")]);
    let mut of_the_box = Vec::new();

    // Act
    for text_box in ["quick-find-text", "quick-find-new-text"] {
        assert!(shell.click(text_box) && shell.click("quick-find-expressions-button"), "the box has no button for expressions");
        of_the_box.push(shown(&shell)["expressions"].clone());
        shell.press("escape");
    }
    shell.run("edit.replace-in-files", &[]);
    let opened = shell.context.windows().into_iter().next_back().expect("the window opens");
    let mut find_window = VisualTestContext::from_window(opened, &shell.context);
    let of_the_window = ["find-window-text-expressions-button", "find-window-new-text-expressions-button"].map(|button| {
        let bounds = find_window.debug_bounds(button).expect("the window has the button");
        find_window.simulate_click(bounds.center(), Modifiers::none());
        find_window.run_until_parked();
        let listed = shell.state("find-in-files.window")["expressions"].clone();
        find_window.simulate_keystrokes("escape");
        find_window.run_until_parked();
        listed
    });

    // Assert
    assert_eq!(of_the_box, of_the_window);
    assert!(of_the_box.iter().all(|rows| rows.as_array().is_some_and(|rows| rows.len() >= 6)), "{of_the_box:?}");
}
