//! Integration tests for the search box and Clear All Filters (ERRORLIST-020, ERRORLIST-022).

use std::iter;

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ListCell, Setting, SettingsRegistry};
use rustide_workspace::{ErrorListEntry, Severity};
use serde_json::{Value, json};

use crate::error_list_shell::{
    ENTRIES_STATE, ErrorListShell, MESSAGE, ORDERS, bounds_of, click, control_selector, homeless, located, press, row_selector, selector, text_in,
};

/// The search box.
const SEARCH: &str = "error-list.search";

/// The button Clear All Filters.
const CLEAR: &str = "error-list.clear-all-filters";

/// Returns the shell with four entries, in the order that the list has them.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        located(Severity::Error, "Shop.Core", ORDERS, 12, "The name Total does not exist"),
        located(Severity::Error, "Shop.Web", "/shop/Pages.cs", 40, "Missing semicolon"),
        ErrorListEntry { code: Some("NU1605".to_owned()), ..homeless(Severity::Warning, "Detected package downgrade") },
        homeless(Severity::Message, "Consider a shorter name"),
    ])
}

/// Returns the button Clear All Filters as whether it can be used and whether it is checked.
fn clear_button(shell: &ErrorListShell) -> (Value, Value) {
    let button = shell.control(CLEAR);
    (button.get("isEnabled").cloned().unwrap_or_default(), button.get("isChecked").cloned().unwrap_or_default())
}

/// Clicks the search box and types `text` into it.
fn type_into_box(window: &mut VisualTestContext, text: &str) {
    click(window, control_selector(SEARCH));
    window.simulate_input(text);
    window.run_until_parked();
}

/// Covers ERRORLIST-022 and ERRORLIST-010: the text is found in every visible column whatever its capitals, the order stays, and the buttons count what is
/// shown. The path, the glyph and the column that the list does not show are not searched.
#[test]
fn search_when_a_text_is_given_should_show_the_entries_with_it_in_a_visible_column() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let [total, semicolon, downgrade, shorter] =
        ["The name Total does not exist", "Missing semicolon", "Detected package downgrade", "Consider a shorter name"];
    let cases: [(&str, &[&str]); 10] = [
        ("NAME", &[total, shorter]),
        ("cs0103", &[total, semicolon]),
        ("nu16", &[downgrade]),
        ("shop.web", &[semicolon]),
        ("orders.CS", &[total]),
        ("40", &[semicolon]),
        ("/shop", &[]),
        ("warning", &[]),
        ("nothing has this", &[]),
        ("", &[total, semicolon, downgrade, shorter]),
    ];

    for (text, expected) in cases {
        // Act
        let outcome = shell.run(SEARCH, &[("text", text)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "text: {text}");
        assert_eq!(shell.descriptions(), expected, "text: {text}");
        assert_eq!((shell.window_state("search"), shell.state(ENTRIES_STATE)["search"].clone()), (json!(text), json!(text)));
    }
    shell.run(SEARCH, &[("text", "name")]);
    assert_eq!(text_in(&shell.control("error-list.toggle-errors"), "text"), "1 of 2 Errors");
    assert_eq!(text_in(&shell.control("error-list.toggle-warnings"), "text"), "0 of 1 Warning");
}

/// Covers ERRORLIST-022: a column that the user hid is not searched, and one that is shown again is.
#[test]
fn search_when_a_column_is_hidden_should_not_look_into_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    let columns = Setting { name: "error-list.columns", default: Value::Null, description: "" };
    shell.run(SEARCH, &[("text", "cs0103")]);
    let before = shell.descriptions().len();

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &columns, json!({ "hidden": ["code"] })));
    shell.settle();

    // Assert
    assert_eq!((before, shell.descriptions().len()), (2, 0));
}

/// Covers ERRORLIST-022 and ERRORLIST-040: entries that arrive while something is searched for are searched too.
#[test]
fn search_when_entries_arrive_should_show_those_with_the_text() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run(SEARCH, &[("text", "semicolon")]);

    // Act
    shell.publish([homeless(Severity::Error, "Another semicolon"), homeless(Severity::Error, "Another comma")]);

    // Assert
    let mut found = shell.descriptions();
    found.sort();
    assert_eq!(found, ["Another semicolon", "Missing semicolon"]);
}

/// Covers ERRORLIST-022: what is typed is searched for at once. Esc in the box empties it and leaves the focus there, and so does the cross.
#[test]
fn box_when_typed_into_should_search_and_be_emptied_by_esc_and_the_cross() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    type_into_box(&mut window, "semi");
    let typed = (shell.descriptions(), shell.window_state("search"));
    press(&mut window, "escape");
    let after_escape = (shell.descriptions().len(), shell.window_state("search"));
    window.simulate_input("na");
    window.run_until_parked();
    let typed_again = (shell.descriptions().len(), shell.window_state("search"));
    let cross = bounds_of(&mut window, selector(format!("{SEARCH}-clear")));
    window.simulate_click(cross.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(typed, (vec!["Missing semicolon".to_owned()], json!("semi")));
    assert_eq!(after_escape, (4, json!("")));
    assert_eq!(typed_again, (2, json!("na")));
    assert_eq!((shell.descriptions().len(), shell.window_state("search")), (4, json!("")));
}

/// Covers ERRORLIST-022: Esc with the focus in the list clears the search, and only the next one leaves the window. A letter or a shortcut of the list that is
/// typed in the box belongs to its text.
#[test]
fn escape_when_pressed_in_the_list_should_clear_the_search_first() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    shell.open_document(ORDERS);
    let mut window = shell.open_window();
    type_into_box(&mut window, "name");
    press(&mut window, "ctrl-a");
    let selected_from_the_box = shell.selected();
    click(&mut window, row_selector(0));

    // Act
    press(&mut window, "escape");
    let first = (shell.window_state("search"), shell.is_document_focused(&mut window));
    press(&mut window, "escape");

    // Assert
    assert_eq!(selected_from_the_box, Vec::<String>::new());
    assert_eq!(first, (json!(""), false));
    assert!(shell.is_document_focused(&mut window), "the second Esc does not lead to the document");
}

/// Covers ERRORLIST-061: the command clears the search and nothing else.
#[test]
fn clear_search_when_run_should_empty_the_box_only() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run("error-list.toggle-messages", &[]);
    shell.run(SEARCH, &[("text", "name")]);

    // Act
    let outcome = shell.run("error-list.clear-search", &[]);

    // Assert
    assert_eq!((outcome, shell.window_state("search"), shell.descriptions().len()), (CommandOutcome::Completed, json!(""), 3));
}

/// Covers ERRORLIST-005: without an entry that has the text the list says that the filters leave none.
#[test]
fn search_when_nothing_has_the_text_should_say_so_in_place_of_the_rows() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    shell.run(SEARCH, &[("text", "nothing has this")]);

    // Assert
    assert_eq!(shell.window_state("message"), json!("No entry matches the filters."));
    assert!(window.debug_bounds(MESSAGE).is_some());
}

/// Covers ERRORLIST-020: Clear All Filters can be used while the scope, the search or a severity narrows the list, and takes all of it back.
#[test]
fn clear_all_filters_when_something_narrows_the_list_should_show_everything_again() {
    // Arrange
    let cases: [(&str, &[(&str, &str)]); 3] =
        [("error-list.set-scope", &[("scope", "current-document")]), (SEARCH, &[("text", "semicolon")]), ("error-list.toggle-errors", &[])];
    let shell = shell().expect("the shell can be set up");
    let at_first = clear_button(&shell);

    for (command, arguments) in cases {
        shell.run(command, arguments);
        let narrowed = (clear_button(&shell), shell.descriptions().len());

        // Act
        let outcome = shell.run(CLEAR, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "command: {command}");
        assert_eq!(narrowed.0, (json!(true), json!(true)), "command: {command}");
        assert!(narrowed.1 < 4, "command: {command}");
        assert_eq!(shell.descriptions().len(), 4, "command: {command}");
        assert_eq!(clear_button(&shell), at_first, "command: {command}");
    }
    assert_eq!(at_first, (json!(false), json!(false)));
}

/// Covers ERRORLIST-020: one use of the button takes back everything at once.
#[test]
fn clear_all_filters_when_several_things_narrow_the_list_should_reset_them_all() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run("error-list.set-scope", &[("scope", "open-documents")]);
    shell.run(SEARCH, &[("text", "name")]);
    shell.run("error-list.toggle-warnings", &[]);

    // Act
    shell.run(CLEAR, &[]);

    // Assert
    let state = shell.state(ENTRIES_STATE);
    assert_eq!([&state["scope"], &state["search"], &state["showsWarnings"]], [&json!("entire-solution"), &json!(""), &json!(true)]);
    assert_eq!(shell.descriptions().len(), 4);
}

/// Covers MCPOPTIONS-054: an agent cannot find out by searching what a description says that it is not told. A person finds the entry.
#[test]
fn search_when_an_agent_searches_should_not_look_into_what_it_is_not_told() {
    // Arrange
    let closed = if cfg!(windows) { "C:/shop/.git/Hooks.cs" } else { "/shop/.git/Hooks.cs" };
    let entries = [located(Severity::Error, "Shop", closed, 1, "secret-8812"), located(Severity::Error, "Shop", ORDERS, 2, "open-8812")];
    let shell = ErrorListShell::with_entries(entries).expect("the shell can be set up");
    let arguments = CommandArguments::default().with("text", "8812");

    // Act
    let counts = [CommandOrigin::Agent(None), CommandOrigin::User].map(|origin| {
        shell.context.update(|app| CommandDispatcher::run_for(app, origin, |run_app| CommandDispatcher::run(CommandId::new(SEARCH), &arguments, run_app)));
        shell.context.run_until_parked();
        shell.descriptions().len()
    });

    // Assert
    assert_eq!(counts, [1, 2]);
}

/// Covers ERRORLIST-022 and THEMEDARK-118: the found letters stand out in the cells.
#[test]
fn with_search_when_the_text_is_found_should_make_it_stand_out() {
    // Arrange
    let plain = ListCell::text("The name Total");

    // Act
    let searched = plain.clone().with_search("name");

    // Assert
    assert_eq!(searched, plain.clone().with_matches(iter::once(4..8)));
    assert_eq!(plain.clone().with_search(""), plain);
}
