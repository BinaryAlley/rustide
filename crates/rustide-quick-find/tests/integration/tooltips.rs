//! Integration tests for the tooltips of the box (QUICKFIND-057). What the tests had to settle: each entry of `quick-find.boxes` has `tooltips`, with the
//! tooltip of each control that is shown, by the names of [`TOOLTIPS`]. A control without one is not in it.

use gpui::{Bounds, Modifiers, Pixels, point, px};
use serde_json::{Map, Value, json};

use crate::{
    find_box::{
        CLEAR_TEXT, CLOSE_BUTTON, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, GRIP, OPTION_BUTTONS, PLACE, REPLACE_SWITCH, TEXT, TEXT_LIST_BUTTON, bounds_of,
        window,
    },
    quick_find_shell::{QUICK_FIND, QuickFindShell, SET_CHOICE, lines_with},
    replace_shell::{NEW_TEXT, NEW_TEXT_LIST_BUTTON, PRESERVE_CASE_BUTTON, REPLACE_ALL_BUTTON, REPLACE_NEXT_BUTTON, ready_to_replace},
};

/// The controls that the box has in both forms, each with its part, its name in the state and its tooltip.
const TOOLTIPS: [(&str, &str, &str); 10] = [
    (REPLACE_SWITCH, "replaceSwitch", "Switch between finding and replacing"),
    (TEXT, "text", "Search term"),
    (TEXT_LIST_BUTTON, "textList", "Show Dropdown"),
    (CLEAR_TEXT, "clearText", "Clear search"),
    (FIND_NEXT_BUTTON, "findNext", "Find Next (F3)"),
    (CLOSE_BUTTON, "close", "Close"),
    (OPTION_BUTTONS[0], "matchCase", "Match case (Alt+C)"),
    (OPTION_BUTTONS[1], "matchWholeWord", "Match whole word (Alt+W)"),
    (OPTION_BUTTONS[2], "useRegularExpressions", "Use Regular Expressions (Alt+E)"),
    (PLACE, "place", "Current document"),
];

/// The controls that only the form with Replace has.
const REPLACE_TOOLTIPS: [(&str, &str, &str); 5] = [
    (NEW_TEXT, "newText", "Replacement term"),
    (NEW_TEXT_LIST_BUTTON, "newTextList", "Show Dropdown"),
    (REPLACE_NEXT_BUTTON, "replaceNext", "Replace next (Alt+R)"),
    (REPLACE_ALL_BUTTON, "replaceAll", "Replace all (Alt+A)"),
    (PRESERVE_CASE_BUTTON, "preserveCase", "Preserve case (Alt+V)"),
];

/// Returns the tooltips of the box of the active document as the state has them.
fn tooltips(shell: &QuickFindShell) -> Value {
    shell.active_box().get("tooltips").cloned().unwrap_or_default()
}

/// Returns `controls` as the state has them.
fn as_state<'control>(controls: impl IntoIterator<Item = &'control (&'static str, &'static str, &'static str)>) -> Value {
    Value::Object(controls.into_iter().map(|(_, name, tooltip)| ((*name).to_owned(), json!(tooltip))).collect::<Map<_, _>>())
}

/// Rests the pointer on the middle of the part `part` for longer than a tooltip takes to show, and returns where the one is that shows then. Before that
/// the pointer is away from the box, so that no tooltip of another part is left.
pub(crate) fn tooltip_bounds(shell: &mut QuickFindShell, part: &'static str) -> Option<Bounds<Pixels>> {
    let middle = bounds_of(shell, part).center();
    for place in [point(px(1.0), px(1.0)), middle] {
        window(shell).simulate_mouse_move(place, None, Modifiers::none());
        shell.settle();
    }
    window(shell).debug_bounds("tooltip")
}

/// Covers QUICKFIND-057: the tooltip of each control, in both forms. Only what is shown has one, so the cross has none without a text.
#[test]
fn tooltips_when_the_box_is_open_should_be_those_of_the_spec() {
    // Arrange
    let mut shell = ready_to_replace("cart one\ncart two\n", ("cart", "bag")).expect("the box opens");

    // Act
    let with_replace = tooltips(&shell);
    shell.press("ctrl-f");
    let without_replace = tooltips(&shell);
    shell.choose("text", "");
    let without_text = tooltips(&shell);

    // Assert
    assert_eq!(with_replace, as_state(TOOLTIPS.iter().chain(&REPLACE_TOOLTIPS)));
    assert_eq!(without_replace, as_state(&TOOLTIPS));
    assert_eq!(without_text, as_state(TOOLTIPS.iter().filter(|(part, ..)| *part != CLEAR_TEXT)));
}

/// Covers QUICKFIND-057: every one of them shows when the pointer rests on its control, and the small arrow at Find Next and the grip have none.
#[test]
fn tooltip_when_the_pointer_rests_on_a_control_should_show() {
    // Arrange
    let mut shell = ready_to_replace("cart one\ncart two\n", ("cart", "bag")).expect("the box opens");

    // Act
    let missing: Vec<&str> =
        TOOLTIPS.iter().chain(&REPLACE_TOOLTIPS).map(|(part, ..)| *part).filter(|part| tooltip_bounds(&mut shell, part).is_none()).collect();
    let on_others = [FIND_NEXT_MENU_BUTTON, GRIP].map(|part| tooltip_bounds(&mut shell, part));

    // Assert
    assert_eq!(missing, Vec::<&str>::new());
    assert_eq!(on_others, [None; 2]);
    let widths =
        [CLOSE_BUTTON, OPTION_BUTTONS[0], OPTION_BUTTONS[2], REPLACE_SWITCH].map(|part| tooltip_bounds(&mut shell, part).map(|bounds| bounds.size.width));
    assert!(widths.windows(2).all(|pair| pair[0] < pair[1]), "a longer text has a wider tooltip: {widths:?}");
    let [text, arrow] = [TEXT, TEXT_LIST_BUTTON].map(|part| tooltip_bounds(&mut shell, part).map(|bounds| bounds.size));
    assert_ne!(text, arrow, "the arrow in the text has its own");
}

/// Covers QUICKFIND-053 and QUICKFIND-057: while the text is searched, the cross says that it stops the search.
#[test]
fn tooltip_of_the_cross_when_a_search_runs_should_say_that_it_stops_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(100_000, "hay", &[(99_990, "needle")])).expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "needle")]);

    // Assert
    let cross = |shown: Value| shown.get("clearText").cloned().unwrap_or_default();
    let while_running = (shell.active_box()["isCountComplete"].clone(), cross(tooltips(&shell)));
    shell.settle();
    assert_eq!((while_running, cross(tooltips(&shell))), ((json!(false), json!("Stop search")), json!("Clear search")));
}

/// Covers QUICKFIND-013 and QUICKFIND-057: the tooltip of the search text is the reason while the expression is wrong, and that of the place is its label.
#[test]
fn tooltips_when_the_expression_or_the_place_changes_should_follow_them() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
    shell.find("(cart");

    // Act
    shell.choose("useRegularExpressions", "true");
    shell.choose("place", "current-block");

    // Assert
    let shown = shell.active_box();
    assert!(shown["error"].is_string(), "{shown}");
    assert_eq!([&shown["tooltips"]["text"], &shown["tooltips"]["place"]], [&shown["error"], &json!("Current block (Current Paragraph)")]);
    shell.choose("text", "cart");
    assert_eq!(tooltips(&shell).get("text"), Some(&json!("Search term")));
}
