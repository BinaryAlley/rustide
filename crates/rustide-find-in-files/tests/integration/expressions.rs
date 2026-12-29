//! Integration tests for the lists of regular expressions in the window "Find and Replace" (FINDFILES-016, FINDFILES-075). What the tests had to settle:
//!
//! - The buttons are the controls `textExpressions` and `newTextExpressions`, each behind its box. The lists have the same names as `openList`.
//! - The state of the window has the rows of the list that is open as `expressions`, each with its `text` and its `explanation`, or null.
//! - Afterwards the box has the focus and the caret is behind the inserted text.

use gpui::{VisualTestContext, px};
use rustide_find_in_files::FIND_WINDOW;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{RESULTS, shop, value_at},
    replace_shell::{REPLACE_ALL, on_disk},
    window_shell::{SET_CHOICE, SHOW, TEXT_BOX, WindowShell, bounds_of, button, click, list_row, press, type_text},
};

/// Opens the window on its second page (FINDFILES-001).
const SHOW_REPLACE: &str = "edit.replace-in-files";

/// The debug selector of the box with the new text.
const NEW_TEXT_BOX: &str = "find-window-new-text";

/// The debug selector of the button "(a)+" at the search text.
const TEXT_BUTTON: &str = "find-window-text-expressions-button";

/// The debug selector of the button "(a)+" at the new text.
const NEW_TEXT_BUTTON: &str = "find-window-new-text-expressions-button";

/// The expressions for the search text with what they find, as the table of FINDFILES-075 has them.
const FOR_TEXT: [(&str, &str); 16] = [
    (".", "any one character"),
    (".*", "any number of characters, as many as possible"),
    (".*?", "any number of characters, as few as possible"),
    (r"\w+", "a word"),
    (r"\d+", "a number"),
    (r"\s", "a space, a tab or a line end"),
    ("^", "the beginning of a line"),
    ("$", "the end of a line"),
    (r"\b", "the edge of a word"),
    (r"\r?\n", "a line end"),
    ("[abc]", "one of these characters"),
    ("[^abc]", "any character but these"),
    ("a|b", "the one or the other"),
    ("(x)", "a group, which is $1 in the new text"),
    ("(?<name>x)", "a group with a name, which is ${name} in the new text"),
    (r"\", r"the next character as it is, as in \."),
];

/// The expressions for the new text.
const FOR_NEW_TEXT: [&str; 6] = ["$1", "${name}", "$0", "$$", r"\n", r"\t"];

/// Returns the shell with the solution of [`shop`] open and its window "Find and Replace", opened by the command `show`, with an empty search text. Regular
/// expressions are on.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(show: &'static str) -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.run(show, &[]);
    use_expressions(&windows, true);
    let find_window = windows.floating_window().ok_or("the window does not open")?;
    Ok((windows, find_window, files))
}

/// Switches regular expressions on or off.
fn use_expressions(windows: &WindowShell, is_on: bool) {
    windows.shell.run(SET_CHOICE, &[("choice", "useRegularExpressions"), ("value", &is_on.to_string())]);
}

/// Returns the identifiers of the controls, from top to bottom.
fn control_ids(windows: &WindowShell) -> Vec<Value> {
    let controls = windows.find_window("controls");
    controls.as_array().into_iter().flatten().map(|control| value_at(control, "/id").clone()).collect()
}

/// Returns what each row of the open list of expressions has at `path`.
fn listed(windows: &WindowShell, path: &str) -> Vec<String> {
    let rows = windows.find_window("expressions");
    rows.as_array().into_iter().flatten().map(|row| value_at(row, path).as_str().unwrap_or_default().to_owned()).collect()
}

/// Puts `text` into the box `text_box` in place of what is there, and presses `keys`.
fn write(find_window: &mut VisualTestContext, text_box: &'static str, text: &str, keys: &str) {
    click(find_window, text_box);
    press(find_window, "ctrl-a backspace");
    type_text(find_window, text);
    press(find_window, keys);
}

/// Covers FINDFILES-016 and, within a few pixels, the measurement of the search box: the buttons are there only while regular expressions are on, at the right
/// of the box, which is narrower then.
#[test]
fn expressions_button_when_regular_expressions_are_switched_should_come_and_go() {
    for (show, expected) in [(SHOW, &["textExpressions"][..]), (SHOW_REPLACE, &["textExpressions", "newTextExpressions"])] {
        // Arrange
        let (windows, mut find_window, _files) = opened(show).expect("the shell can be set up");
        use_expressions(&windows, false);
        find_window.run_until_parked();
        let pairs = [(TEXT_BOX, TEXT_BUTTON), (NEW_TEXT_BOX, NEW_TEXT_BUTTON)].into_iter().take(expected.len());
        let before: Vec<_> = pairs.map(|(text_box, part)| (text_box, part, bounds_of(&mut find_window, text_box))).collect();
        let ids_before = control_ids(&windows);

        // Act
        use_expressions(&windows, true);
        find_window.run_until_parked();

        // Assert
        let ids = control_ids(&windows);
        let added: Vec<&Value> = ids.iter().filter(|id| !ids_before.contains(id)).collect();
        assert_eq!(added, expected, "{show}");
        for (id, text_box) in expected.iter().zip(["text", "newText"]) {
            let control = windows.control(id);
            assert_eq!(control, json!({ "kind": "button", "id": id, "text": "(a)+", "isImplemented": true, "isEnabled": true }));
            let next = ids.iter().skip_while(|known| *known != text_box).nth(1);
            assert_eq!(next, Some(&json!(id)), "the button does not follow its box: {ids:?}");
        }
        for (text_box, part, wide) in &before {
            let (narrow, shown) = (bounds_of(&mut find_window, text_box), bounds_of(&mut find_window, part));
            assert!((narrow.size.width - px(474.0)).abs() < px(5.0) && (narrow.left() - wide.left()).abs() < px(1.0), "{narrow:?}, {wide:?}");
            assert!(narrow.right() <= shown.left() && (shown.right() - wide.right()).abs() < px(1.0), "{narrow:?}, {shown:?}, {wide:?}");
            assert!((narrow.center().y - shown.center().y).abs() < px(1.0), "{narrow:?}, {shown:?}");
        }
        use_expressions(&windows, false);
        find_window.run_until_parked();
        assert_eq!(control_ids(&windows), ids_before, "{show}");
        for (text_box, part, wide) in before {
            assert_eq!((bounds_of(&mut find_window, text_box), find_window.debug_bounds(part)), (wide, None), "{show}");
        }
    }
}

/// Covers FINDFILES-075: the two lists have the expressions of the spec in its order, each explained. All of a list is inside the window.
#[test]
fn expressions_button_when_clicked_should_list_the_expressions_of_the_spec() {
    let for_text = FOR_TEXT.map(|(text, _)| text);
    for (part, name, expected) in [(TEXT_BUTTON, "textExpressions", &for_text[..]), (NEW_TEXT_BUTTON, "newTextExpressions", &FOR_NEW_TEXT)] {
        // Arrange
        let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
        let before = (windows.find_window("openList"), windows.find_window("expressions"));

        // Act
        click(&mut find_window, part);

        // Assert
        assert_eq!((before, windows.find_window("openList")), ((Value::Null, Value::Null), json!(name)));
        assert_eq!(listed(&windows, "/text"), expected);
        let explanations = listed(&windows, "/explanation");
        if part == TEXT_BUTTON {
            assert_eq!(explanations, FOR_TEXT.map(|(_, explanation)| explanation));
        }
        assert!(explanations.iter().all(|explanation| !explanation.trim().is_empty()), "{explanations:?}");
        let window_size = find_window.update(|shown, _| shown.viewport_size());
        for index in 0..expected.len() {
            let row = bounds_of(&mut find_window, list_row(index));
            let is_inside = row.left() >= px(0.0) && row.top() >= px(0.0) && row.right() <= window_size.width && row.bottom() <= window_size.height;
            assert!(is_inside, "{name}, {index}: {row:?} in {window_size:?}");
        }
        assert_eq!(find_window.debug_bounds(list_row(expected.len())), None, "{name}");
    }
}

/// Covers FINDFILES-016 and FINDFILES-075: a click puts the expression at the caret, where typing goes on, and searches nothing.
#[test]
fn expression_when_clicked_should_be_inserted_at_the_caret() {
    let for_text = FOR_TEXT.into_iter().enumerate().map(|(index, (expression, _))| ("text", "newText", index, expression));
    let for_new_text = FOR_NEW_TEXT.into_iter().enumerate().map(|(index, expression)| ("newText", "text", index, expression));
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
    for (field, other, index, expression) in for_text.chain(for_new_text) {
        // Arrange
        let (text_box, part) = if field == "text" { (TEXT_BOX, TEXT_BUTTON) } else { (NEW_TEXT_BOX, NEW_TEXT_BUTTON) };
        let other_before = windows.find_window(other);
        write(&mut find_window, text_box, "ab", "left");
        click(&mut find_window, part);

        // Act
        click(&mut find_window, list_row(index));
        let inserted = windows.find_window(field);
        let left = ["openList", "expressions", "focusedControl"].map(|name| windows.find_window(name));
        type_text(&mut find_window, "x");

        // Assert
        assert_eq!(inserted, format!("a{expression}b"));
        assert_eq!(left, [Value::Null, Value::Null, json!(field)], "{expression}");
        assert_eq!(windows.find_window(field), format!("a{expression}xb"), "the caret is not behind {expression}");
        assert_eq!(windows.find_window(other), other_before, "{expression}");
    }
    assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null);
}

/// Covers FINDFILES-075 and UNDOREDO-012: the expression takes the place of what is selected, and of nothing else. Undo in the box takes it back.
#[test]
fn expression_when_something_is_selected_should_take_its_place() {
    for (field, text_box, part, expression) in [("text", TEXT_BOX, TEXT_BUTTON, r"\w+"), ("newText", NEW_TEXT_BOX, NEW_TEXT_BUTTON, "$$")] {
        for (keys, rest) in [("shift-left shift-left shift-left", "one "), ("ctrl-a", "")] {
            // Arrange
            let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
            write(&mut find_window, text_box, "one two", keys);
            click(&mut find_window, part);

            // Act
            click(&mut find_window, list_row(3));

            // Assert
            assert_eq!(windows.find_window(field), format!("{rest}{expression}"), "{keys}");
            press(&mut find_window, "ctrl-z");
            assert_eq!(windows.find_window(field), "one two", "{keys}: Undo does not take back {expression}");
        }
    }
}

/// Covers FINDFILES-075 with UNDOREDO-012 and UNDOREDO-030: an expression of one character is a step of its own, and no part of what is typed before or after.
#[test]
fn expression_when_typing_goes_on_behind_it_should_stay_a_step_of_its_own() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
    write(&mut find_window, TEXT_BOX, "ab", "end");
    click(&mut find_window, TEXT_BUTTON);
    click(&mut find_window, list_row(0));
    type_text(&mut find_window, "xy");
    let typed = windows.find_window("text");

    // Act
    let undone = [(); 2].map(|()| {
        press(&mut find_window, "ctrl-z");
        windows.find_window("text")
    });

    // Assert
    assert_eq!((typed, undone), (Value::from("ab.xy"), [Value::from("ab."), Value::from("ab")]));
}

/// Covers FINDFILES-015 and FINDFILES-075: Find in Files understands each expression that it offers. Only a `\` alone waits for what comes next.
#[test]
fn expression_when_it_stands_alone_should_be_valid() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
    for (index, (expression, _)) in FOR_TEXT.into_iter().enumerate() {
        write(&mut find_window, TEXT_BOX, "", "end");
        click(&mut find_window, TEXT_BUTTON);

        // Act
        click(&mut find_window, list_row(index));

        // Assert
        let message = windows.find_window("message");
        assert_eq!(windows.find_window("text"), expression);
        assert_eq!(message.is_null(), expression != r"\", "{expression}: {message}");
    }
}

/// Covers FINDFILES-058 and FINDFILES-075: what comes from the two lists replaces as the explanations say: `\w+` is the rest of the word, `$0` the match.
#[test]
fn expression_when_chosen_for_both_texts_should_replace_as_explained() {
    // Arrange
    let (windows, mut find_window, files) = opened(SHOW_REPLACE).expect("the shell can be set up");
    for (text_box, part, text, keys, index) in [(TEXT_BOX, TEXT_BUTTON, "Tot", "end", 3), (NEW_TEXT_BOX, NEW_TEXT_BUTTON, "[]", "left", 2)] {
        write(&mut find_window, text_box, text, keys);
        click(&mut find_window, part);
        click(&mut find_window, list_row(index));
    }

    // Act
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();

    // Assert
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), "one [Total] here\n");
}

/// Covers FINDFILES-016 and FINDFILES-079: Tab reaches the buttons behind their boxes, Space and Enter open the list, the arrows go through it, and Enter
/// takes the row without searching.
#[test]
fn expressions_button_when_used_with_the_keyboard_should_insert_the_row() {
    for (field, before, name, tab_count) in [("text", "Total", "textExpressions", 1), ("newText", "", "newTextExpressions", 3)] {
        let mut taken = Vec::new();
        for (key, count) in [("space", 1), ("enter", 2), ("space", 3), ("enter", 4)] {
            // Arrange
            let (windows, mut find_window, _files) = opened(SHOW_REPLACE).expect("the shell can be set up");
            type_text(&mut find_window, "Total");
            press(&mut find_window, &vec!["tab"; tab_count].join(" "));
            let focused = windows.find_window("focusedControl");

            // Act
            press(&mut find_window, key);
            let (open_list, rows) = (windows.find_window("openList"), listed(&windows, "/text"));
            press(&mut find_window, &vec!["down"; count].join(" "));
            press(&mut find_window, "enter");
            windows.shell.settle();

            // Assert
            assert_eq!((focused, open_list), (json!(name), json!(name)), "{key}");
            let text = windows.find_window(field);
            let inserted = text.as_str().and_then(|shown| shown.strip_prefix(before)).unwrap_or_default().to_owned();
            assert!(rows.contains(&inserted), "{key}, {count} rows down in {name}: {text}");
            assert_eq!((windows.find_window("openList"), windows.find_window("focusedControl")), (Value::Null, json!(field)), "{key}");
            assert_eq!((windows.shell.state(RESULTS)["search"].clone(), windows.is_open(FIND_WINDOW)), (Value::Null, true), "{key} in {name}");
            taken.push(inserted);
        }
        taken.dedup();
        assert_eq!(taken.len(), 4, "{name}: the arrows reach only {taken:?}");
    }
}

/// Covers FINDFILES-006 and FINDFILES-016: Esc closes the list before the window and inserts nothing.
#[test]
fn escape_when_the_list_of_expressions_is_open_should_close_only_the_list() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW).expect("the shell can be set up");
    type_text(&mut find_window, "Total");
    click(&mut find_window, TEXT_BUTTON);
    let open_list = windows.find_window("openList");

    // Act
    press(&mut find_window, "escape");

    // Assert
    assert_eq!((open_list, windows.find_window("openList")), (json!("textExpressions"), Value::Null));
    assert_eq!((windows.find_window("text"), windows.is_open(FIND_WINDOW)), (json!("Total"), true));
    press(&mut find_window, "escape");
    assert!(!windows.is_open(FIND_WINDOW));
}
