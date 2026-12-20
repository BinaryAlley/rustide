//! Integration tests for the lists of the box of Quick Find while they are open: Tab does not leave them (FINDFILES-084).

use serde_json::{Value, json};

use crate::{
    find_box::{FIND_NEXT_MENU_BUTTON, PLACE, TEXT_LIST_BUTTON, click},
    quick_find_shell::{FIND_NEXT, QuickFindShell},
    replace_shell::{NEW_TEXT, NEW_TEXT_LIST_BUTTON, open_to_replace},
};

/// The button that opens the list of expressions for the text with the focus.
const EXPRESSIONS: &str = "quick-find-expressions-button";

/// Returns a shell whose box has the row for the new text and takes the search text for an expression. `one` was searched for before, and the search text has
/// the focus.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", "one cart\ntwo cart\n")?;
    shell.find("one");
    shell.run(FIND_NEXT, &[]);
    open_to_replace(&shell, ("cart", "bag"));
    shell.choose("useRegularExpressions", "true");
    Ok(shell)
}

/// Returns the two texts of the box.
fn texts(shell: &QuickFindShell) -> [Value; 2] {
    let shown = shell.active_box();
    ["text", "newText"].map(|field| shown.get(field).cloned().unwrap_or_default())
}

/// Covers FINDFILES-084 and QUICKFIND-056: Tab and Shift+Tab do nothing in an open list, whichever it is. After Esc typing goes to the same text as without
/// them.
#[test]
fn tab_when_a_list_is_open_should_do_nothing() {
    for (opener, is_in_new_text, name) in [
        (TEXT_LIST_BUTTON, false, "earlier-texts"),
        (NEW_TEXT_LIST_BUTTON, true, "earlier-new-texts"),
        (FIND_NEXT_MENU_BUTTON, false, "find-next"),
        (PLACE, false, "places"),
        (EXPRESSIONS, false, "text-expressions"),
        (EXPRESSIONS, true, "new-text-expressions"),
    ] {
        let after_keys = |keys: &[&str]| {
            let mut shell = opened().expect("the box opens");
            if is_in_new_text {
                click(&mut shell, NEW_TEXT);
            }
            click(&mut shell, opener);
            let before = shell.active_box();
            assert_eq!(before["openList"], name);
            for key in keys {
                shell.press(key);
                assert_eq!(shell.active_box(), before, "{key} in {name}");
            }
            shell.press("escape");
            let is_closed = shell.active_box()["openList"].is_null();
            shell.type_text("x");
            (is_closed, texts(&shell))
        };

        // Arrange
        let without_tab = after_keys(&[]);

        // Act
        let with_tab = [after_keys(&["tab"]), after_keys(&["shift-tab"]), after_keys(&["tab", "tab"])];

        // Assert
        assert!(without_tab.0, "{name}");
        assert_ne!(without_tab.1, [json!("cart"), json!("bag")], "{name}: typing goes into neither text");
        assert_eq!(with_tab, [without_tab.clone(), without_tab.clone(), without_tab], "{name}");
    }
}
