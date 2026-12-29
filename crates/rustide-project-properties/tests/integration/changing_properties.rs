//! Behavior tests for changing properties: what is written, what is refused, and the way back.

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::properties_shell::{GATE, PropertiesShell};

/// Sets a property.
const SET: &str = "project-properties.set";

/// Covers PROJPROP-030, PROJPROP-031 and PROJPROP-032: the file is written at once, and nothing but the entry changes.
#[test]
fn set_when_a_value_is_given_should_write_it_at_once() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.change(SET, &[("property", "Nullable"), ("value", "Disable")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.gate(), GATE.replace("<Nullable>enable", "<Nullable>disable"));
    assert_eq!(shell.property("nullable", "/values/0/label"), "Disable");
    assert_eq!(shell.page("/changes/0/state"), "succeeded");
}

/// Covers PROJPROP-032: a byte order mark stays where it is.
#[test]
fn set_when_the_file_begins_with_a_byte_order_mark_should_keep_it() {
    // Arrange
    let text = format!("\u{feff}{GATE}");
    let shell = PropertiesShell::with_page(&text).expect("the page opens");

    // Act
    shell.change(SET, &[("property", "nullable"), ("value", "disable")]);

    // Assert
    assert_eq!(shell.gate(), text.replace("<Nullable>enable", "<Nullable>disable"));
}

/// Covers PROJPROP-030: a value that holds already writes nothing.
#[test]
fn set_when_the_file_says_it_already_should_write_nothing() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.change(SET, &[("property", "nullable"), ("value", "enable")]);

    // Assert
    assert_eq!((outcome, shell.gate(), shell.page("/changes")), (CommandOutcome::Completed, GATE.to_owned(), json!([])));
}

/// Covers PROJPROP-024, PROJPROP-033 and PROJPROP-034.
#[test]
fn vary_when_a_configuration_gets_a_value_should_write_it_for_that_one() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    shell.run("project-properties.vary", &[("property", "nullable"), ("by", "configuration")]);
    let unwritten = shell.gate();
    shell.change(SET, &[("property", "nullable"), ("value", "warnings"), ("configuration", "Release")]);
    let varied = (shell.property("nullable", "/values/0/written"), shell.property("nullable", "/values/1/written"));
    shell.change("project-properties.unify", &[("property", "nullable")]);
    let unified = shell.gate();
    shell.change("project-properties.reset", &[("property", "nullable")]);

    // Assert
    assert_eq!(unwritten, GATE, "nothing is written before a value changes");
    assert_eq!(varied, (json!("enable"), json!("warnings")));
    assert!(unified.contains("<Nullable>enable</Nullable>") && !unified.contains("Condition"), "{unified}");
    assert!(!shell.gate().contains("Nullable") && shell.gate().contains("<OutputType>Exe</OutputType>"), "{}", shell.gate());
    assert_eq!(shell.property("nullable", "/values/0/isSetInProject"), false);
}

/// Covers PROJPROP-025 and PROJPROP-041.
#[test]
fn set_when_windows_is_chosen_should_show_the_rows_of_its_versions() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    shell.change(SET, &[("property", "target-system"), ("value", "Windows")]);
    let rows = shell.properties();
    shell.change(SET, &[("property", "target-system-version"), ("value", "10.0.19041.0")]);

    // Assert
    assert!(rows.iter().any(|id| id == "target-system-version") && rows.iter().any(|id| id == "supported-system-version"), "{rows:?}");
    assert_eq!(shell.gate(), GATE.replace("net9.0", "net9.0-windows10.0.19041.0"));
}

/// Covers PROJPROP-031: Undo on the page takes changes back, and Redo makes them again.
#[test]
fn undo_when_a_property_was_changed_should_put_the_text_back() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    shell.change(SET, &[("property", "nullable"), ("value", "disable")]);
    let changed = shell.gate();

    // Act
    shell.change("edit.undo", &[]);
    let undone = shell.gate();
    shell.change("edit.redo", &[]);

    // Assert
    assert_eq!((undone.as_str(), shell.gate()), (GATE, changed));
}

/// Covers PROJPROP-031: a step back never takes a change of somebody else with it.
#[test]
fn undo_when_the_file_changed_outside_since_should_refuse() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    shell.change(SET, &[("property", "nullable"), ("value", "disable")]);
    let outside = shell.gate().replace("Exe", "WinExe");
    fs::write(shell.project("River.Gate"), &outside).expect("the file can be written");

    // Act
    shell.change("edit.undo", &[]);

    // Assert
    assert_eq!(shell.gate(), outside);
    assert_eq!(shell.page("/changes/0/state"), "failed");
}

/// Covers PROJPROP-036: a file that cannot be written keeps its content, and the row shows the value before with the reason.
#[test]
fn set_when_the_file_is_gone_should_say_why_nothing_changed() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let project = shell.project("River.Gate");
    fs::remove_file(&project).expect("the file can be removed");
    fs::create_dir(&project).expect("a folder can be made in its place");

    // Act
    shell.run(SET, &[("property", "nullable"), ("value", "disable")]);
    shell.wait_until(|waiting| waiting.page("/changes/0/state") == "failed" || waiting.page("/isBroken") == true);

    // Assert
    assert!(project.is_dir());
    assert_ne!(shell.page("/changes/0/state"), "succeeded");
    assert!(!shell.status().is_empty());
}

/// Covers PROJPROP-050: what does not exist or does not fit is refused, and the file stays as it is.
#[test]
fn set_when_the_input_is_wrong_should_refuse_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let inputs: [&[(&str, &str)]; 6] = [
        &[("property", "SignAssembly"), ("value", "true")],
        &[("property", "nullable"), ("value", "sometimes")],
        &[("property", "nullable"), ("value", "enable"), ("configuration", "Nowhere")],
        &[("property", "assembly-name"), ("value", "River"), ("configuration", "Debug")],
        &[("property", "documentation-file-path"), ("value", "a.xml")],
        &[("property", "nullable"), ("value", "enable"), ("project", "River.Nowhere")],
    ];

    // Act
    let outcomes = inputs.map(|arguments| shell.change(SET, arguments));

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!(shell.gate(), GATE);
}

/// Covers the edge case of several frameworks.
#[test]
fn set_when_there_are_several_frameworks_should_refuse_to_change_them() {
    // Arrange
    let text = GATE.replace("<TargetFramework>net9.0</TargetFramework>", "<TargetFrameworks>net8.0;net9.0</TargetFrameworks>");
    let shell = PropertiesShell::with_page(&text).expect("the page opens");

    // Act
    let outcome = shell.change(SET, &[("property", "target-framework"), ("value", "net10.0")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!((shell.gate(), shell.property("target-framework", "/values/0/written")), (text, json!("net8.0;net9.0")));
}

/// Covers PROJPROP-021: without a language host the page says that it shows only what the file says.
#[test]
fn evaluate_when_no_language_host_runs_should_say_so() {
    // Act
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Assert
    assert_ne!(shell.page("/evaluationProblem"), Value::Null);
    assert_eq!(shell.property("output-type", "/values/0/label"), "Console Application");
}
