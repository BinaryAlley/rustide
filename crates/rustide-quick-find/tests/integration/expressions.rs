//! Integration tests for the button "(a)+" of the box, which lists regular expressions (QUICKFIND-015, FINDFILES-075). What the tests had to settle:
//!
//! - The button is called `quick-find-expressions-button`, the list `quick-find-expressions-list`, and its rows as those of the other lists.
//! - In the state `openList` is `text-expressions` or `new-text-expressions` while the list is open, and `expressions` has its rows, each with its `text` and
//!   its `explanation`, or null.
//!
//! That the rows are the same as in Find in Files is tested in `rustide`, where both features are.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    find_box::{BOX, OPTION_BUTTONS, PLACE, TEXT, bounds_of, click, is_drawn, is_same_place, window},
    quick_find_shell::{QUICK_FIND, QuickFindShell},
    replace_shell::{NEW_TEXT, PRESERVE_CASE_BUTTON, QUICK_REPLACE, UNDO},
};

/// The button that opens the list.
const BUTTON: &str = "quick-find-expressions-button";

/// The open list.
const LIST: &str = "quick-find-expressions-list";

/// The rows of the list.
const ROWS: [&str; 16] = [
    "quick-find-expressions-list-row-0",
    "quick-find-expressions-list-row-1",
    "quick-find-expressions-list-row-2",
    "quick-find-expressions-list-row-3",
    "quick-find-expressions-list-row-4",
    "quick-find-expressions-list-row-5",
    "quick-find-expressions-list-row-6",
    "quick-find-expressions-list-row-7",
    "quick-find-expressions-list-row-8",
    "quick-find-expressions-list-row-9",
    "quick-find-expressions-list-row-10",
    "quick-find-expressions-list-row-11",
    "quick-find-expressions-list-row-12",
    "quick-find-expressions-list-row-13",
    "quick-find-expressions-list-row-14",
    "quick-find-expressions-list-row-15",
];

/// The expressions for the search text, in the order of FINDFILES-075.
const FOR_TEXT: [&str; 16] = [".", ".*", ".*?", r"\w+", r"\d+", r"\s", "^", "$", r"\b", r"\r?\n", "[abc]", "[^abc]", "a|b", "(x)", "(?<name>x)", r"\"];

/// The expressions for the new text, in the order of FINDFILES-075.
const FOR_NEW_TEXT: [&str; 6] = ["$1", "${name}", "$0", "$$", r"\n", r"\t"];

/// The text of the document.
const SHOP: &str = "cart one\ncart two\n";

/// Returns a shell whose box was opened by `command`, is empty, has the focus in the search text and takes it for an expression.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(command: &'static str) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.run(command, &[]);
    shell.choose("text", "");
    shell.choose("useRegularExpressions", "true");
    Ok(shell)
}

/// Returns the field `field` of the box of the active document.
fn shown(shell: &QuickFindShell, field: &str) -> Value {
    shell.active_box().get(field).cloned().unwrap_or_default()
}

/// Returns what each row of the open list has as `field`.
fn listed(shell: &QuickFindShell, field: &str) -> Vec<String> {
    let rows = shown(shell, "expressions");
    rows.as_array().into_iter().flatten().map(|row| row.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Covers QUICKFIND-015 and QUICKFIND-050: the button is there only while expressions are on, behind the options and before the place. The box keeps its size,
/// and the options and the right end of the place stay where they are.
#[test]
fn expressions_button_when_the_option_is_switched_should_come_and_go() {
    for (command, last_option) in [(QUICK_FIND, OPTION_BUTTONS[2]), (QUICK_REPLACE, PRESERVE_CASE_BUTTON)] {
        // Arrange
        let mut shell = opened(command).expect("the box opens");
        shell.choose("useRegularExpressions", "false");
        let parts = [BOX, TEXT, OPTION_BUTTONS[0], OPTION_BUTTONS[1], OPTION_BUTTONS[2], last_option];
        let before = (parts.map(|part| bounds_of(&mut shell, part)), bounds_of(&mut shell, PLACE));
        let was_drawn = is_drawn(&mut shell, BUTTON);

        // Act
        click(&mut shell, OPTION_BUTTONS[2]);

        // Assert
        assert!(!was_drawn, "{command}");
        let [option, button, place] = [last_option, BUTTON, PLACE].map(|part| bounds_of(&mut shell, part));
        assert_eq!(parts.map(|part| bounds_of(&mut shell, part)), before.0, "{command}");
        assert!(option.right() <= button.left() && button.right() <= place.left(), "{command}: {option:?}, {button:?}, {place:?}");
        assert!(option.top() <= button.center().y && button.center().y <= option.bottom(), "{command}: {option:?}, {button:?}");
        assert!(is_same_place(place.right(), before.1.right()), "{command}: {place:?}, {:?}", before.1);
        click(&mut shell, OPTION_BUTTONS[2]);
        assert!(!is_drawn(&mut shell, BUTTON), "{command}");
        assert_eq!(bounds_of(&mut shell, PLACE), before.1, "{command}");
    }
}

/// Covers QUICKFIND-015 and FINDFILES-075: the list is that for the text with the focus, and for the search text without one. All of it is inside the window.
#[test]
fn expressions_button_when_clicked_should_list_the_expressions_for_the_text_with_the_focus() {
    for (command, focuses_new_text, name, expected) in [
        (QUICK_FIND, false, "text-expressions", &FOR_TEXT[..]),
        (QUICK_REPLACE, false, "text-expressions", &FOR_TEXT),
        (QUICK_REPLACE, true, "new-text-expressions", &FOR_NEW_TEXT),
    ] {
        // Arrange
        let mut shell = opened(command).expect("the box opens");
        if focuses_new_text {
            click(&mut shell, NEW_TEXT);
        }
        let before = ["openList", "expressions"].map(|field| shown(&shell, field));

        // Act
        click(&mut shell, BUTTON);

        // Assert
        assert_eq!((before, shown(&shell, "openList")), ([Value::Null, Value::Null], json!(name)));
        assert_eq!(listed(&shell, "text"), expected, "{command}");
        assert!(listed(&shell, "explanation").iter().all(|explanation| !explanation.trim().is_empty()), "{:?}", listed(&shell, "explanation"));
        let size = window(&mut shell).update(|drawn, _| drawn.viewport_size());
        let list = bounds_of(&mut shell, LIST);
        assert!(list.left() >= size.width * 0.0 && list.right() <= size.width && list.bottom() <= size.height, "{list:?} in {size:?}");
        assert!(list.top() >= bounds_of(&mut shell, BUTTON).center().y, "{list:?}");
        for (row, text) in ROWS.into_iter().zip(expected) {
            let bounds = bounds_of(&mut shell, row);
            assert!(bounds.left() >= list.left() && bounds.right() <= list.right() && bounds.bottom() <= list.bottom(), "{text}: {bounds:?} in {list:?}");
        }
        assert!(ROWS.get(expected.len()).is_none_or(|row| !is_drawn(&mut shell, row)), "{name}");
    }
}

/// Covers QUICKFIND-015: while the focus is in the document, the list is that for the search text.
#[test]
fn expressions_button_when_the_document_has_the_focus_should_list_those_for_the_search_text() {
    // Arrange
    let mut shell = opened(QUICK_REPLACE).expect("the box opens");
    click(&mut shell, NEW_TEXT);
    shell.focus_document();

    // Act
    click(&mut shell, BUTTON);
    click(&mut shell, ROWS[3]);

    // Assert
    assert_eq!(["text", "newText"].map(|field| shown(&shell, field)), [json!(r"\w+"), json!("")]);
    assert_eq!(shell.text(), SHOP);
}

/// Covers QUICKFIND-015 and FINDFILES-075: a click puts the expression at the caret or in place of what is selected. Typing goes on behind it, and one Undo
/// takes it back. The document and its caret stay.
#[test]
fn expression_when_clicked_should_be_put_in_at_the_caret() {
    for (text_box, field, other, row, expression) in [(TEXT, "text", "newText", 4, r"\d+"), (NEW_TEXT, "newText", "text", 2, "$0")] {
        for (keys, start, end) in [("left", "a", "b"), ("shift-left", "a", ""), ("ctrl-a", "", "")] {
            // Arrange
            let mut shell = opened(QUICK_REPLACE).expect("the box opens");
            click(&mut shell, text_box);
            shell.type_text("ab");
            shell.press(keys);
            click(&mut shell, BUTTON);

            // Act
            click(&mut shell, ROWS[row]);

            // Assert
            let after = [field, other, "openList", "expressions"].map(|name| shown(&shell, name));
            assert_eq!(after, [json!(format!("{start}{expression}{end}")), json!(""), Value::Null, Value::Null], "{field}, {keys}");
            assert!(!is_drawn(&mut shell, LIST), "{field}, {keys}");
            shell.type_text("x");
            assert_eq!(shown(&shell, field), format!("{start}{expression}x{end}"), "{field}, {keys}: the caret is not behind the expression");
            shell.press("backspace");
            assert_eq!((shell.text().as_str(), shell.selection()), (SHOP, 0..0), "{field}, {keys}");
        }
    }
}

/// Covers FINDFILES-075 and UNDOREDO-012: one Undo in the box takes the expression back.
#[test]
fn undo_when_an_expression_was_put_in_should_take_it_back() {
    for (text_box, field) in [(TEXT, "text"), (NEW_TEXT, "newText")] {
        // Arrange
        let mut shell = opened(QUICK_REPLACE).expect("the box opens");
        click(&mut shell, text_box);
        shell.type_text("ab");
        shell.press("ctrl-a");
        click(&mut shell, BUTTON);
        click(&mut shell, ROWS[1]);
        let with_expression = shown(&shell, field);

        // Act
        let undone = shell.run(UNDO, &[]);

        // Assert
        assert_eq!((undone, with_expression == "ab"), (CommandOutcome::Completed, false), "{field}");
        assert_eq!((shown(&shell, field), shell.text()), (json!("ab"), SHOP.to_owned()), "{field}");
    }
}

/// Covers QUICKFIND-010 and QUICKFIND-015: what is put in is searched at once, as when it is typed.
#[test]
fn expression_when_put_in_should_be_searched_at_once() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    click(&mut shell, BUTTON);

    // Act
    click(&mut shell, ROWS[3]);

    // Assert
    assert_eq!(["text", "matchCount", "error"].map(|field| shown(&shell, field)), [json!(r"\w+"), json!(4), Value::Null]);
    assert_eq!(shell.selection(), 0..0);
}

/// Covers QUICKFIND-056: in the open list the arrows go from row to row and Enter takes one, after which typing goes on in the box.
#[test]
fn expressions_list_when_used_with_the_keyboard_should_take_the_row_of_the_arrows() {
    // Arrange
    let mut taken = Vec::new();

    for count in 1..=3 {
        let mut shell = opened(QUICK_FIND).expect("the box opens");
        click(&mut shell, BUTTON);

        // Act
        for _ in 0..count {
            shell.press("down");
        }
        shell.press("enter");

        // Assert
        let text = shown(&shell, "text");
        assert_eq!((shown(&shell, "openList"), shell.selection()), (Value::Null, 0..0), "{count}");
        taken.push(FOR_TEXT.iter().position(|expression| text == *expression).expect("an expression is in the box"));
        shell.type_text("x");
        assert_eq!(shown(&shell, "text"), format!("{}x", text.as_str().unwrap_or_default()), "{count}");
    }
    assert!(taken.windows(2).all(|pair| pair[1] == pair[0] + 1), "the rows {taken:?} do not follow each other");
}

/// Covers QUICKFIND-004 and QUICKFIND-056: Esc closes the list and nothing else, and switching expressions off closes it too.
#[test]
fn expressions_list_when_closed_should_change_nothing() {
    for is_escape in [true, false] {
        // Arrange
        let mut shell = opened(QUICK_FIND).expect("the box opens");
        shell.type_text("cart");
        click(&mut shell, BUTTON);
        let was_open = is_drawn(&mut shell, LIST);

        // Act
        if is_escape {
            shell.press("escape");
        } else {
            shell.choose("useRegularExpressions", "false");
        }

        // Assert
        assert!(was_open);
        assert!(!is_drawn(&mut shell, LIST), "Esc: {is_escape}");
        let fields = ["openList", "expressions", "isOpen", "text", "useRegularExpressions"].map(|field| shown(&shell, field));
        assert_eq!(fields, [Value::Null, Value::Null, json!(true), json!("cart"), json!(is_escape)], "Esc: {is_escape}");
    }
}
