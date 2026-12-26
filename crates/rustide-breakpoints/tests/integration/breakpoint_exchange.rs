//! Integration tests for exporting and importing breakpoints (BREAKPOINT-071 to BREAKPOINT-073). gpui's test platform answers the dialogs.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Evaluations, SolutionState};
use rustide_workspace::EvaluationWork;
use serde_json::Value;

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Returns the shell with breakpoints on the lines 5 and 7 in the solution, and one outside its folder.
fn shell_with_three() -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    let outside = shell.files.write("Outside/Safe.cs", CART);
    for (path, line) in [(shell.cart(), 5), (shell.cart(), 7), (outside, 5)] {
        shell.run_at("debug.set-breakpoint", &path, line);
    }
    Ok(shell)
}

/// Puts the breakpoint on line 5 of the file at `path` into the group `name`, which is made when there is none.
fn put_into_group(shell: &BreakpointsShell, path: &Path, name: &str) {
    shell.run_at("debug.add-to-new-breakpoint-group", path, 5);
    shell.run("breakpoints.set-dialog-text", &[("text", name)]);
    shell.run("breakpoints.confirm-dialog", &[]);
}

/// Covers BREAKPOINT-071 and BREAKPOINT-072: what was exported comes back when it is imported, with its labels. What lies outside the folder of the solution
/// is left out, and the status bar says so.
#[test]
fn export_and_import_when_the_breakpoints_were_deleted_should_bring_them_back() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.path("Kept.json");
    let argument = [("path", &*path.to_string_lossy())];
    shell.run_at("debug.edit-breakpoint-labels", &shell.cart(), 5);
    shell.run("breakpoints.set-dialog-text", &[("text", "slow")]);
    shell.run("breakpoints.confirm-dialog", &[]);

    // Act
    let exported = (shell.run("breakpoints.export-shown", &argument), shell.status());
    let written = fs::read_to_string(&path).unwrap_or_default();
    shell.run_at("debug.remove-breakpoint", &shell.cart(), 5);
    let imported = (shell.run("breakpoints.import", &argument), shell.status());

    // Assert
    assert_eq!((exported.0, imported.0), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(exported.1.contains("exported: 2") && exported.1.contains("solution: 1"), "{:?}", exported.1);
    assert!(imported.1.contains("imported: 1") && imported.1.contains("there: 1"), "{:?}", imported.1);
    assert!(!written.contains("Safe.cs") && !written.contains("Shop"), "the paths start in the folder of the solution: {written}");
    let labels = shell.breakpoints().iter().filter(|entry| entry.get("labels").is_some()).count();
    assert_eq!((shell.lines().len(), labels), (3, 1));
}

/// Covers BREAKPOINT-071: a group whose only breakpoint lies outside the folder of the solution is not named in the file that a person exports.
#[test]
fn export_when_a_group_holds_only_what_is_left_out_should_not_name_it() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    for (path, group) in [(shell.cart(), "Slow"), (shell.files.path("Outside/Safe.cs"), "Private")] {
        put_into_group(&shell, &path, group);
    }
    let path = shell.files.path("Kept.json");

    // Act
    let outcome = shell.run("breakpoints.export-shown", &[("path", &path.to_string_lossy())]);

    // Assert
    let written = fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(written.contains("Slow") && !written.contains("Private"), "{written}");
}

/// Covers BREAKPOINT-067 and BREAKPOINT-072: a breakpoint whose group is there already with other capitals comes into that group, which is opened so that it
/// can be seen.
#[test]
fn import_when_its_group_is_there_with_other_capitals_should_show_the_breakpoint_in_that_group() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.path("Kept.json");
    let argument = [("path", &*path.to_string_lossy())];
    put_into_group(&shell, &shell.cart(), "slow");
    shell.run("breakpoints.export-shown", &argument);
    shell.run_at("debug.remove-breakpoint", &shell.cart(), 5);
    shell.run("breakpoints.select-row", &[("group", "slow")]);
    shell.run("breakpoints.delete", &[]);
    put_into_group(&shell, &shell.files.path("Outside/Safe.cs"), "SLOW");
    shell.run("breakpoints.toggle-group", &[("group", "SLOW")]);

    // Act
    let outcome = shell.run("breakpoints.import", &argument);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let members = shell.rows().iter().filter(|row| row.starts_with("  ")).count();
    assert_eq!((members, shell.rows().len()), (2, 4), "{:?}", shell.rows());
}

/// Covers BREAKPOINT-071 and BREAKPOINT-072: importing adds breakpoints with their groups, so that a group of which no breakpoint is new is not added.
#[test]
fn import_when_no_breakpoint_of_a_group_is_new_should_not_add_the_group() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.path("Kept.json");
    let argument = [("path", &*path.to_string_lossy())];
    put_into_group(&shell, &shell.cart(), "Slow");
    shell.run("breakpoints.export-shown", &argument);
    shell.run("breakpoints.select-row", &[("group", "Slow")]);
    shell.run("breakpoints.delete", &[]);
    let before = shell.rows();

    // Act
    let outcome = shell.run("breakpoints.import", &argument);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.status().contains("there: 2"), "{}", shell.status());
    assert_eq!((before.len(), shell.rows()), (3, before));
}

/// Covers BREAKPOINT-072 and BREAKPOINT-086: an imported breakpoint waits for the one that stands where the file says, also when that one was there before.
#[test]
fn import_when_the_awaited_breakpoint_is_there_already_should_have_the_new_one_wait_for_it() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let (path, cart) = (shell.files.path("Kept.json"), shell.cart().to_string_lossy().into_owned());
    let argument = [("path", &*path.to_string_lossy())];
    shell.run("debug.set-breakpoint-dependency", &[("file", &cart), ("line", "7"), ("awaitedFile", &cart), ("awaitedLine", "5")]);
    shell.run("breakpoints.export-shown", &argument);
    shell.run_at("debug.remove-breakpoint", &shell.cart(), 7);

    // Act
    let outcome = shell.run("breakpoints.import", &argument);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let waiting = shell.breakpoints().into_iter().find(|entry| entry.get("line").and_then(Value::as_u64) == Some(7));
    let awaited = waiting.as_ref().and_then(|entry| entry.pointer("/waitsFor/line")).and_then(Value::as_u64);
    assert_eq!(awaited, Some(5), "{waiting:?}");
}

/// Covers BREAKPOINT-071: a path given to the command never replaces a file, while the dialog has asked for that itself.
#[test]
fn export_when_the_file_exists_should_replace_it_only_from_the_dialog() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.write("Kept.json", "mine");
    let read = || fs::read_to_string(&path).unwrap_or_default();

    // Act
    shell.run("breakpoints.export-shown", &[("path", &path.to_string_lossy())]);
    let (kept, said) = (read(), shell.status());
    shell.run_at("debug.export-breakpoint", &shell.cart(), 7);
    let is_asked = shell.context.did_prompt_for_new_path();
    shell.context.simulate_new_path_selection(|_| Some(path.clone()));
    shell.context.run_until_parked();
    let written: Value = serde_json::from_str(&read()).unwrap_or_default();

    // Assert
    assert_eq!((kept.as_str(), is_asked), ("mine", true));
    assert!(said.contains("not exported") && said.contains("already"), "{said:?}");
    assert_eq!(written.pointer("/breakpoints/0/line").and_then(Value::as_u64), Some(7));
    assert_eq!(written.get("breakpoints").and_then(Value::as_array).map(Vec::len), Some(1));
}

/// Covers BREAKPOINT-071 and BREAKPOINT-062: Export selected writes the selected breakpoints and those in selected groups.
#[test]
fn export_selected_when_a_group_is_selected_should_write_its_breakpoints() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.path("Kept.json");
    let without = shell.run("breakpoints.export-selected", &[("path", &path.to_string_lossy())]);
    shell.run_at("debug.add-to-new-breakpoint-group", &shell.cart(), 7);
    shell.run("breakpoints.set-dialog-text", &[("text", "Slow")]);
    shell.run("breakpoints.confirm-dialog", &[]);
    shell.run("breakpoints.select-row", &[("group", "Slow")]);

    // Act
    let outcome = shell.run("breakpoints.export-selected", &[("path", &path.to_string_lossy())]);

    // Assert
    let written = fs::read_to_string(&path).unwrap_or_default();
    assert_ne!(without, CommandOutcome::Completed);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(written.contains("Slow") && written.contains("\"line\": 7") && !written.contains("\"line\": 5"), "{written}");
}

/// Covers BREAKPOINT-072 and BREAKPOINT-073: the file is chosen in the dialog, and one that is no such file changes nothing and is not quoted.
#[test]
fn import_when_the_file_makes_no_sense_should_change_nothing_and_say_so() {
    // Arrange
    let shell = shell_with_three().expect("the shell can be set up");
    let path = shell.files.write("Hostile.json", "{\"kind\":\"SECRET\"}");
    let relative = shell.run("breakpoints.import", &[("path", "Hostile.json")]);

    // Act
    let outcome = shell.run("breakpoints.import", &[]);
    let is_asked = shell.context.did_prompt_for_paths();
    shell.context.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    shell.context.run_until_parked();

    // Assert
    assert!(matches!(relative, CommandOutcome::Failed { .. }), "{relative:?}");
    assert_eq!((outcome, is_asked, shell.lines().len()), (CommandOutcome::Completed, true, 3));
    assert!(!shell.status().is_empty() && !shell.status().contains("SECRET"), "{:?}", shell.status());
}

/// Covers BREAKPOINT-071 and BREAKPOINT-072: without breakpoints there is nothing to export, and without a solution nothing to import into.
#[test]
fn exchange_when_there_is_nothing_to_work_on_should_not_be_offered() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let offers = || ["breakpoints.export-shown", "breakpoints.import"].map(|id| shell.offers(id).0);

    // Act
    let empty = offers();
    shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!((empty, offers()), ([false, true], [false, false]));
}

/// Covers MCPOPTIONS-061: a file that an agent exports to counts as written by it when the build reads a file of that name, and one that a person exports to
/// does not.
#[test]
fn export_when_the_file_is_one_that_the_build_reads_should_count_only_for_an_agent() {
    for (is_agent, name, is_noted) in [(true, "Directory.Build.json", true), (true, "Kept.json", false), (false, "Directory.Build.json", false)] {
        // Arrange
        let shell = shell_with_three().expect("the shell can be set up");
        let path = shell.files.path("Shop").join(name).to_string_lossy().into_owned();
        let argument = [("path", path.as_str())];

        // Act
        let outcome = if is_agent { shell.run_as_agent(&[], "breakpoints.export-shown", &argument) } else { shell.run("breakpoints.export-shown", &argument) };

        // Assert
        let is_waiting = shell.context.update(|app| Evaluations::clear(app, EvaluationWork::Build).is_err());
        assert_eq!(outcome, CommandOutcome::Completed, "case: {name}, by an agent: {is_agent}");
        assert_eq!(is_waiting, is_noted, "case: {name}, by an agent: {is_agent}");
    }
}

/// Covers MCPOPTIONS-067, "Notes that cannot be written": an agent's export to a file that the build reads fails and leaves no file, and nothing else does.
#[test]
fn export_when_it_cannot_be_noted_should_fail_only_for_an_agent_and_a_file_of_the_build() {
    for (is_agent, name, is_refused) in [(true, "Directory.Build.json", true), (true, "Kept.json", false), (false, "Directory.Build.json", false)] {
        // Arrange
        let shell = shell_with_three().expect("the shell can be set up");
        let blocked = shell.files.write("Computer", "a file where the folder should be");
        shell.context.update(|app| SolutionState::start(app, Some(blocked.join("Rustide"))));
        let path = shell.files.path("Shop").join(name);
        let text = path.to_string_lossy();
        let argument = [("path", &*text)];

        // Act
        let outcome = if is_agent { shell.run_as_agent(&[], "breakpoints.export-shown", &argument) } else { shell.run("breakpoints.export-shown", &argument) };

        // Assert
        assert_eq!(path.is_file(), !is_refused, "case: {name}, by an agent: {is_agent}: {outcome:?}");
        assert_eq!(shell.status().contains("could not note"), is_refused, "case: {name}, by an agent: {is_agent}: {}", shell.status());
    }
}
