//! Integration tests for the scope, the options and the settings that keep them (GOTOALL-007, GOTOALL-008, GOTOALL-013, GOTOALL-018).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::go_shell::{GO_TO_ALL, GO_TO_FILE, GO_TO_TEXT, GoShell, shop};

/// Covers GOTOALL-007.
#[test]
fn set_scope_when_a_document_is_active_should_look_only_in_its_project_or_in_it() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/Library/Price.cs"));
    shell.run(GO_TO_TEXT, &[("text", "class")]);

    for (scope, count) in [("current-document", 1), ("current-project", 2), ("entire-solution", 4)] {
        // Act
        shell.run("go-to-all.set-scope", &[("scope", scope)]);

        // Assert
        let state = shell.go_to_all();
        // The linked file belongs to both projects.
        assert_eq!((&state["scope"], &state["rowCount"]), (&json!(scope), &json!(count)), "{state}");
    }
}

/// Covers GOTOALL-007 and GOTOALL-018: the scope is kept for each filter by itself.
#[test]
fn set_scope_when_a_person_chooses_it_should_be_kept_for_that_filter_alone() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_FILE, &[("text", "cart")]);

    // Act
    shell.run("go-to-all.set-scope", &[("scope", "current-project")]);
    shell.run("go-to-all.close", &[]);

    // Assert
    assert_eq!((shell.setting("go-to-all.scope-of-files"), shell.setting("go-to-all.scope")), (json!("current-project"), Value::Null));
    for (command, scope) in [(GO_TO_FILE, "current-project"), (GO_TO_ALL, "entire-solution"), (GO_TO_TEXT, "entire-solution")] {
        shell.run(command, &[("text", "cart")]);
        assert_eq!(shell.go_to_all()["scope"], scope, "{command}");
        shell.run("go-to-all.close", &[]);
    }
}

/// Covers GOTOALL-008 and GOTOALL-018: each option changes what is found and is kept.
#[test]
fn toggle_option_when_the_filter_is_text_should_change_what_is_found_and_be_kept() {
    let cases = [
        ("matchCase", "go-to-all.match-case", "CART", 2, 0),
        ("matchWholeWord", "go-to-all.match-whole-word", "cart", 2, 1),
        ("useRegularExpressions", "go-to-all.use-regular-expression", "ca.t", 0, 2),
    ];
    for (option, setting, text, without, with) in cases {
        // Arrange
        let files = shop();
        let shell = GoShell::new(&files).expect("the shell can be set up");
        shell.run(GO_TO_TEXT, &[("text", text)]);
        let count_before = shell.go_to_all()["rowCount"].clone();

        // Act
        let outcome = shell.run("go-to-all.toggle-option", &[("option", option)]);

        // Assert
        let state = shell.go_to_all();
        assert_eq!((outcome, &state["options"][option]), (CommandOutcome::Completed, &json!(true)), "{option}");
        assert_eq!((count_before, &state["rowCount"]), (json!(without), &json!(with)), "{option}");
        assert_eq!(shell.setting(setting), true, "{option}");
    }
}

/// Covers GOTOALL-008: the options belong to the filter text.
#[test]
fn toggle_option_when_another_filter_is_on_should_fail_and_change_nothing() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_FILE, &[("text", "cart")]);

    // Act
    let outcome = shell.run("go-to-all.toggle-option", &[("option", "matchCase")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.go_to_all()["options"]["matchCase"], false);
}

/// Covers GOTOALL-013 and GOTOALL-018: what a person chose is there again the next time Rustide starts.
#[test]
fn toggle_preview_when_a_person_hides_it_should_stay_hidden_after_the_next_start() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let files = shop();
    let shell = GoShell::empty(Some(folder.path())).expect("the shell can be set up");
    shell.open_solution(&files);
    shell.run(GO_TO_ALL, &[("text", "cart")]);
    let is_shown_at_first = !shell.go_to_all()["preview"].is_null();

    // Act
    shell.run("go-to-all.toggle-preview", &[]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!((is_shown_at_first, &state["showsPreview"], &state["preview"]), (true, &json!(false), &Value::Null));
    let next = GoShell::empty(Some(folder.path())).expect("the shell can be set up");
    next.open_solution(&files);
    next.run(GO_TO_ALL, &[("text", "cart")]);
    assert_eq!(next.go_to_all()["showsPreview"], false);
}

/// Covers GOTOALL-024 to GOTOALL-026 and GOTOALL-007: the filters without a button have scopes of their own, which are kept.
#[test]
fn set_scope_when_the_filter_has_no_button_should_be_kept_for_that_filter_alone() {
    let filters = [("edit.go-to-recent-file", "go-to-all.scope-of-recent-files"), ("edit.go-to-symbol", "go-to-all.scope-of-symbols")];
    for (command, setting) in filters {
        // Arrange
        let files = shop();
        let shell = GoShell::new(&files).expect("the shell can be set up");
        shell.run(command, &[]);

        // Act
        shell.run("go-to-all.set-scope", &[("scope", "current-project")]);
        shell.run("go-to-all.close", &[]);

        // Assert
        assert_eq!(shell.setting(setting), "current-project", "{command}");
        for (other, _) in filters.into_iter().chain([(GO_TO_ALL, ""), (GO_TO_FILE, "")]) {
            shell.run(other, &[]);
            let expected = if other == command { "current-project" } else { "entire-solution" };
            assert_eq!(shell.go_to_all()["scope"], expected, "{command}: {other}");
            shell.run("go-to-all.close", &[]);
        }
    }
}

/// Covers GOTOALL-024 and GOTOALL-007: with a scope the recent files are those of the active document's project.
#[test]
fn set_scope_when_the_filter_is_recent_files_should_list_only_those_in_it() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    for file in ["Shop/App/Cart.cs", "Shop/Library/Price.cs", "Shop/App/CartView.cs"] {
        shell.open(&files.path(file));
    }
    shell.run("edit.go-to-recent-file", &[]);
    let everywhere = shell.rows();

    // Act
    shell.run("go-to-all.set-scope", &[("scope", "current-project")]);

    // Assert
    let recent = |name: &str| ("recent-file".to_owned(), name.to_owned());
    assert_eq!((everywhere, shell.rows()), (vec![recent("Price.cs"), recent("Cart.cs")], vec![recent("Cart.cs")]));
}
