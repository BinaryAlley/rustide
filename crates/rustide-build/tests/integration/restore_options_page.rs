//! Behavior tests for the page NuGet Package Manager > General of the options window (specs/options/pages/nuget-package-manager.md, OPTNUGET-001), read as
//! automation reads it.

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{OptionsEntry, register_options_entry};
use serde_json::{Value, json};

use crate::restoring_shell::RestoringShell;

/// The rows of the page from top to bottom, each with its frame, its label and whether it works.
const ROWS: [(&str, &str, bool); 5] = [
    ("Package Restore", "Allow NuGet to download missing packages", true),
    ("Package Restore", "Automatically check for missing packages during build in Rustide", true),
    ("Binding Redirects", "Skip applying binding redirects", false),
    ("Package Management", "Default package management format:", false),
    ("Package Management", "Prompt for format selection on first package install", false),
];

/// Shows the page in a shell with the section that Rustide announces for every feature with a page in it.
///
/// # Errors
///
/// Returns why the page is not shown.
fn shell_with_page() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&[])?;
    let section = OptionsEntry { id: "nuget-package-manager", name: "NuGet Package Manager", parent: None, place: None, search_words: &[] };
    restoring.shell.context.update(|app| register_options_entry(app, section)).map_err(|error| format!("{error:?}"))?;
    let arguments = CommandArguments::default().with("page", "nuget-package-manager.general");
    let outcome = restoring.shell.run_with("tools.options", &arguments);
    if outcome == CommandOutcome::Completed { Ok(restoring) } else { Err(format!("{outcome:?}")) }
}

/// Returns the groups of the page.
fn groups(restoring: &RestoringShell) -> Vec<Value> {
    restoring.shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the rows of the page, each with the heading of its group.
fn rows(restoring: &RestoringShell) -> Vec<(Value, Value)> {
    let of_group = |group: &Value| group["items"].as_array().cloned().unwrap_or_default().into_iter().map(|row| (group["heading"].clone(), row)).collect();
    groups(restoring).iter().flat_map(|group| -> Vec<(Value, Value)> { of_group(group) }).collect()
}

/// Covers OPTNUGET-001, RESTORE-030 and RESTORE-031: the rows of the specification in their order, of which the first two are not red any more.
#[test]
fn options_window_when_the_page_is_shown_should_have_the_rows_of_the_specification() {
    // Act
    let restoring = shell_with_page().expect("the page can be shown");

    // Assert
    let shown: Vec<Value> = rows(&restoring).iter().map(|(_, row)| json!([row["label"], row["isImplemented"], row["isEnabled"]])).collect();
    assert_eq!(shown, ROWS.map(|(_, label, works)| json!([label, works, works])).to_vec(), "{:?}", groups(&restoring));
    for ((group, _, _), (heading, row)) in ROWS.iter().zip(rows(&restoring)) {
        assert!(heading.to_string().contains(group), "{row} is in the group {heading}");
    }
}

/// Covers OPTNUGET-001 and AGENTS.md rule 30: the button that deletes what NuGet has stored is there, red and disabled.
#[test]
fn options_window_when_the_page_is_shown_should_mark_the_button_as_not_implemented() {
    // Act
    let restoring = shell_with_page().expect("the page can be shown");

    // Assert
    let button = groups(&restoring).last().cloned().unwrap_or_default();
    assert_eq!([&button["label"], &button["isImplemented"], &button["isEnabled"]], [&json!("Clear All NuGet Storage"), &json!(false), &json!(false)]);
}

/// Covers RESTORE-031: the second setting does nothing while the first one is off, so it is disabled then.
#[test]
fn options_window_when_downloading_is_off_should_disable_restoring_before_a_build() {
    // Arrange
    let restoring = shell_with_page().expect("the page can be shown");
    let arguments = CommandArguments::default().with("setting", "packages.download-missing").with("value", "false");

    // Act
    let outcome = restoring.shell.run_with("options.set-value", &arguments);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let enabled: Vec<Value> = rows(&restoring).iter().take(2).map(|(_, row)| row["isEnabled"].clone()).collect();
    assert_eq!(enabled, [json!(true), json!(false)]);
}
