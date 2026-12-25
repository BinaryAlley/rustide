//! Integration tests for what an agent may do when it exports and imports breakpoints (BREAKPOINT-078), beside those of the whole application.

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Exports the breakpoints that the search leaves.
const EXPORT: &str = "breakpoints.export-shown";

/// Adds the breakpoints of a file.
const IMPORT: &str = "breakpoints.import";

/// Returns the entry of a breakpoint on line 5 of `file`, with `more` fields.
fn entry(file: &str, more: &Value) -> Value {
    let mut entry = json!({ "file": file, "line": 5, "column": 9, "endLine": 5, "endColumn": 17 });
    if let (Some(fields), Some(others)) = (entry.as_object_mut(), more.as_object()) {
        fields.extend(others.clone());
    }
    entry
}

/// Writes a file with `breakpoints` into the folder of the solution, and returns its path.
fn write_file(shell: &BreakpointsShell, breakpoints: &[Value]) -> String {
    let content = json!({ "kind": "rustide-breakpoints", "format": 1, "breakpoints": breakpoints });
    shell.files.write("Shop/Kept.json", content.to_string()).to_string_lossy().into_owned()
}

/// Covers BREAKPOINT-078: an entry with an expression or a message needs Run Programs also when it would be left out or when the text makes no sense. Without
/// the permission nothing changes and the status bar says what is needed, without a word of the file. With it the others are added.
#[test]
fn import_when_an_entry_that_would_be_left_out_runs_code_should_need_run_programs() {
    let runs_code = json!({ "expression": "secret", "when": "isTrue" });
    let entries = [
        entry("../Till/Till.cs", &runs_code),
        entry("../Till/Till.cs", &json!({ "message": "secret" })),
        entry(".git/Till.cs", &runs_code),
        entry("Cart.cs", &json!({ "expression": "secret", "line": 0 })),
        entry("Cart.cs", &json!({ "expression": ["secret"], "endLine": 1 })),
        json!({ "message": "secret" }),
    ];
    for hostile in entries {
        // Arrange
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        let path = write_file(&shell, &[entry("Cart.cs", &json!({})), hostile.clone()]);

        // Act
        let without = shell.run_as_agent(&[], IMPORT, &[("path", &path)]);
        let (said, lines) = (shell.status(), shell.lines());
        let with = shell.run_as_agent(&["Run Programs"], IMPORT, &[("path", &path)]);

        // Assert
        assert!(said.contains("needs the permission Run Programs") && !said.contains("secret"), "{hostile}: {without:?}, {said}");
        assert_eq!(lines, [], "{hostile}");
        assert_eq!((with, shell.lines()), (CommandOutcome::Completed, vec![(5, true)]), "{hostile}: {}", shell.status());
    }
}

/// Covers BREAKPOINT-078: an entry for a file that is closed to agents is left out for one as an entry outside the folder of the solution is, in the same
/// words. A person gets it.
#[test]
fn import_when_a_file_is_closed_to_agents_should_leave_it_out_as_one_outside() {
    // Arrange
    let files = [".git/Cart.cs", ".rt/Cart.cs", "../Till/Till.cs"];

    // Act
    let said = files.map(|file| {
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        let path = write_file(&shell, &[entry("Cart.cs", &json!({})), entry(file, &json!({}))]);
        shell.run_as_agent(&[], IMPORT, &[("path", &path)]);
        let (status, for_an_agent) = (shell.status(), shell.lines().len());
        shell.run(IMPORT, &[("path", &path)]);
        (status, for_an_agent, shell.lines().len())
    });

    // Assert
    let [(in_git, git_count, git_count_of_person), (in_state, state_count, _), (outside, outside_count, outside_count_of_person)] = &said;
    assert!(in_git.contains("imported: 1") && in_git.ends_with(": 1."), "{in_git}");
    assert_eq!((in_git, in_state), (outside, outside));
    assert_eq!((git_count, state_count, outside_count), (&1, &1, &1));
    assert_eq!((git_count_of_person, outside_count_of_person), (&2, &1));
}

/// Covers BREAKPOINT-078: what is wrong with the path is told before anything about the breakpoints, so that a refusal does not tell whether there are any. The
/// agent has to give one, and no dialog opens.
#[test]
fn exchange_when_the_path_of_an_agent_cannot_be_used_should_tell_only_of_the_path() {
    // Arrange
    let [empty, full] = [false, true].map(|has_one| {
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        if has_one {
            shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
        }
        shell
    });
    let outside = |shell: &BreakpointsShell| shell.files.path("Till/Kept.json").to_string_lossy().into_owned();

    for command in [EXPORT, "breakpoints.export-selected", IMPORT] {
        // Act
        let without_a_path = [&empty, &full].map(|shell| shell.run_as_agent(&["Run Programs"], command, &[("path", "")]));
        let to_the_outside = [&empty, &full].map(|shell| shell.run_as_agent(&["Run Programs"], command, &[("path", &outside(shell))]));

        // Assert
        for [first, second] in [&without_a_path, &to_the_outside] {
            assert!(matches!(first, CommandOutcome::Failed { .. }) && first == second, "{command}: {first:?} {second:?}");
        }
        assert!(!full.context.did_prompt_for_paths() && !full.context.did_prompt_for_new_path(), "{command}");
        assert!(!full.files.path("Till").exists(), "{command}");
    }
}

/// Covers BREAKPOINT-078: a name that Windows takes for a stream of a file adds nothing to a file that exists.
#[cfg(windows)]
#[test]
fn export_when_an_agent_names_a_stream_of_a_file_should_write_nothing() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    let stream = format!("{}:kept", shell.cart().to_string_lossy());

    // Act
    let outcome = shell.run_as_agent(&["Run Programs"], EXPORT, &[("path", &stream)]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(fs::metadata(&stream).is_err(), "there is a stream now");
    assert_eq!(fs::read_to_string(shell.cart()).ok().as_deref(), Some(CART));
}

/// Covers BREAKPOINT-067, BREAKPOINT-076 and BREAKPOINT-078: an agent that imports a breakpoint into a group reads the same whether there was a group of that
/// name that it is not given, also when the user has closed that one. A group of the file without a new breakpoint is not added, since its absence afterwards
/// would tell that there was one.
#[test]
fn import_when_a_hidden_group_has_the_name_should_read_the_same_to_an_agent() {
    // Arrange
    let results = [false, true].map(|is_there| {
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        if is_there {
            let outside = shell.files.write("Till/Till.cs", CART);
            for (line, group) in [(5, "Tide"), (7, "Empty")] {
                shell.run_at("debug.set-breakpoint", &outside, line);
                shell.run_at("debug.add-to-new-breakpoint-group", &outside, line);
                shell.run("breakpoints.set-dialog-text", &[("text", group)]);
                shell.run("breakpoints.confirm-dialog", &[]);
                shell.run("breakpoints.toggle-group", &[("group", group)]);
            }
        }
        let content = json!({
            "kind": "rustide-breakpoints",
            "format": 1,
            "groups": ["Tide", "Empty"],
            "breakpoints": [entry("Cart.cs", &json!({ "group": "Tide" }))],
        });
        let path = shell.files.write("Shop/Kept.json", content.to_string()).to_string_lossy().into_owned();

        // Act
        let outcome = shell.run_as_agent(&[], IMPORT, &[("path", &path)]);
        let window = shell.state_for_agent("breakpoints.window");
        let rows = window.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        (outcome, shell.status(), rows.iter().map(|row| (row.get("group").cloned(), row.get("isExpanded").cloned())).collect::<Vec<_>>())
    });

    // Assert
    assert_eq!(results[0], results[1]);
    assert_eq!((&results[0].0, results[0].2.len()), (&CommandOutcome::Completed, 2), "{results:?}");
}
