//! Behavior tests for the packages that are restored when a solution is opened (specs/packages/restore-on-open.md), with a host that the test plays. Nothing
//! here needs NuGet, a network or a .NET SDK.

use std::fs;

use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOutcome, PermissionNeed};
use rustide_host_protocol::{BuildOutcome, MessageToHost, ProjectEvaluationOutcome, RestoreChoice};
use rustide_user_interface::{CommandDispatcher, ExitProgress, RUN_PROGRAMS, exit_progress, exit_rustide};
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, CANCEL, plain},
    restoring_shell::{CANCEL_RESTORE, RESTORE, RESTORING, RestoringShell, is_cancellation},
    stand_in_windows::{ERROR_LIST, EXPLORER, OUTPUT, add_windows, is_in_sight, window_in_use},
};

/// Returns the state of a Rustide that has restored nothing yet.
fn idle_state() -> Value {
    json!({ "isRunning": false, "startedBy": null, "result": null, "failedProjects": [] })
}

/// Returns the field `name` of the restore's state.
fn field(restoring: &RestoringShell, name: &str) -> Value {
    restoring.state().get(name).cloned().unwrap_or_default()
}

/// Covers RESTORE-001, RESTORE-002, RESTORE-040 and RESTORE-042: nobody asks for the restore, there is no window, and at no moment does a restore run while the
/// tree still lacks a project. The order is looked at after each single step that the application takes.
#[test]
fn open_solution_when_packages_are_missing_should_restore_them_once_the_tree_is_complete() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web"]).expect("the shell can be set up");
    let before = restoring.state();
    restoring.start_opening().expect("the solution file can be read");
    restoring.evaluate("Shop.Core");
    let has_waited = restoring.starts_nothing();

    // Act
    restoring.evaluate("Shop.Web");
    restoring.finish_load();

    // Assert
    while restoring.shell.context.executor().tick() {
        assert!(!(restoring.is_restoring() && restoring.is_loading()), "the restore did not wait for the tree");
    }
    assert_eq!(before, idle_state());
    assert!(has_waited, "a restore was started before all projects were read");
    let restore = restoring.take_restore().expect("the packages are restored");
    assert_eq!(restore.request.solution_path, restoring.shell.path_of("Shop.slnx").to_string_lossy());
    assert_eq!(restoring.state(), json!({ "isRunning": true, "startedBy": "opening", "result": null, "failedProjects": [] }));
}

/// Covers RESTORE-002: the document on screen comes before the restore too.
#[test]
fn open_solution_when_the_document_on_screen_is_still_read_should_restore_afterwards() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.shell.open_changed_document("Customer.cs");
    restoring.shell.set_loading(true);

    // Act
    restoring.open().expect("the solution loads");

    // Assert
    assert!(restoring.starts_nothing(), "the restore did not wait for the document");
    restoring.shell.set_loading(false);
    assert!(restoring.take_restore().is_ok(), "no restore was started once the document could be used");
}

/// Covers RESTORE-003: when nothing is missing, nothing is started and nothing is shown.
#[test]
fn open_solution_when_nothing_is_missing_should_start_and_show_nothing() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");

    // Act
    restoring.open().expect("the solution loads");

    // Assert
    assert!(restoring.starts_nothing(), "a restore was started for nothing");
    assert_eq!(restoring.state(), idle_state());
    assert_eq!((restoring.shell.status_bar().as_str(), restoring.running_items()), ("Ready", Vec::new()));
}

/// Covers RESTORE-003: a project for which nothing is ever restored, one that could not be read and a solution without projects ask for nothing.
#[test]
fn open_solution_when_no_project_takes_part_should_start_nothing() {
    for names in [&[][..], &["Shop.Old", "Shop.Broken"][..]] {
        // Arrange
        let restoring = RestoringShell::new(names).expect("the shell can be set up");
        restoring.start_opening().expect("the solution file can be read");
        if !names.is_empty() {
            restoring.evaluate_with("Shop.Old", None);
            restoring.report("Shop.Broken", ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() });
        }

        // Act
        restoring.finish_load();

        // Assert
        assert!(restoring.starts_nothing(), "a restore was started for {names:?}");
        assert_eq!(restoring.state(), idle_state(), "{names:?}");
    }
}

/// Covers RESTORE-003: one project that lacks something is enough, and the others do not keep it from being restored.
#[test]
fn open_solution_when_one_project_lacks_packages_should_restore() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Core", "Shop.Web", "Shop.Old"]).expect("the shell can be set up");
    restoring.write_results("Shop.Core").expect("the files can be written");
    restoring.start_opening().expect("the solution file can be read");
    restoring.evaluate("Shop.Core");
    restoring.evaluate("Shop.Web");
    restoring.evaluate_with("Shop.Old", None);

    // Act
    restoring.finish_load();

    // Assert
    restoring.shell.settle();
    assert!(restoring.take_restore().is_ok(), "nothing was restored");
}

/// Covers RESTORE-010: the text, a progress bar without a known end, and a cross that cancels, for as long as the restore runs.
#[test]
fn status_bar_when_a_restore_runs_should_say_so_and_offer_to_cancel_it() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");

    // Act
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Assert
    assert_eq!(restoring.shell.status_bar(), RESTORING);
    let items = restoring.running_items();
    let [progress, cross] = items.as_slice() else { panic!("unexpected items: {items:?}") };
    assert_eq!(progress["progress"], json!({ "completed": null, "total": null }));
    assert_eq!((&cross["command"], &cross["isEnabled"]), (&json!(CANCEL_RESTORE), &json!(true)));
    assert!(cross["tooltip"].as_str().is_some_and(|tooltip| !tooltip.is_empty()), "the cross has no tooltip: {cross}");
    restoring.succeed(&mut restore).expect("the restore ends");
    assert_eq!((restoring.shell.status_bar().as_str(), restoring.running_items()), ("Ready", Vec::new()));
    assert_eq!(restoring.state(), json!({ "isRunning": false, "startedBy": "opening", "result": "succeeded", "failedProjects": [] }));
}

/// Covers RESTORE-011: the output has a name of its own, and neither window comes forward, also not when the restore fails.
#[test]
fn output_when_packages_are_restored_should_have_its_own_source_and_bring_no_window_forward() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    add_windows(&restoring.shell).expect("the windows can be added");
    let in_sight = || [OUTPUT, ERROR_LIST, EXPLORER].map(|window| is_in_sight(&restoring.shell, window));
    let before = (in_sight(), window_in_use(&restoring.shell));
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    let outputs = vec![plain(None, "Determining projects to restore..."), restoring.package_error("Shop.Web", "not found")];
    restore.send_outputs(0, outputs).expect("the engine reads");
    restoring.end(&mut restore, BuildOutcome::Failed).expect("the restore ends");

    // Assert
    restoring.shell.settle();
    assert_eq!((in_sight(), window_in_use(&restoring.shell)), before);
    let arguments = CommandArguments::default().with("name", "Packages");
    assert_eq!(restoring.shell.run_with("output.select-source", &arguments), CommandOutcome::Completed);
    let lines = restoring.shell.lines();
    for expected in ["Determining projects to restore...", "reported: not found"] {
        assert!(lines.iter().any(|line| line.ends_with(expected)), "{expected} is not among {lines:?}");
    }
}

/// Covers RESTORE-012: once the packages are there, the solution is loaded again for the language services, without anybody asking.
#[test]
fn restore_when_packages_came_should_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    let was_asked_before = restoring.languages.try_next_start().is_some();

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    restoring.shell.settle();
    assert!(!was_asked_before, "nothing is loaded again while the restore still runs");
    let mut host = restoring.languages.next_start().expect("the language host is asked");
    host.send_ready().expect("the client reads");
    let Some(MessageToHost::OpenWorkspaceRequest(load)) = host.receive() else { panic!("the solution is not loaded again") };
    assert_eq!(load.solution_path, restoring.shell.path_of("Shop.slnx").to_string_lossy());
}

/// Covers RESTORE-012: what the restore wrote decides. A package that was missing counts as a change even if NuGet leaves its other files as they were.
#[test]
fn restore_when_only_the_package_was_missing_should_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    fs::remove_file(restoring.package_file()).expect("the package can be removed");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    assert!(restoring.languages.next_start().is_some(), "the language services were not loaded again");
}

/// Covers RESTORE-012: a restore that changed nothing loads nothing again, although the files it left have a new time (RESTORE-003).
#[test]
fn restore_when_nothing_changed_should_not_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    assert_eq!(restoring.shell.run(RESTORE), CommandOutcome::Completed);
    let mut restore = restoring.take_restore().expect("the packages are restored");

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    restoring.shell.settle();
    assert!(restoring.languages.try_next_start().is_none(), "the language services were loaded again for nothing");
}

/// Covers RESTORE-014, RESTORE-015 and RESTORE-040: NuGet's errors with their projects, what the status bar says, and the reasons for agents. The solution
/// stays usable, and nothing is tried again by itself.
#[test]
fn restore_when_it_fails_should_name_the_projects_and_not_try_again() {
    let cases = [
        (&["Shop.Web"][..], "The packages of Shop.Web could not be restored."),
        (&["Shop.Core", "Shop.Tests", "Shop.Web"][..], "The packages of 3 projects could not be restored."),
    ];
    for (failed, expected) in cases {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Core", "Shop.Tests", "Shop.Web", "Shop.Tools"]).expect("the shell can be set up");
        let mut restore = restoring.open_and_restore().expect("the packages are restored");
        let texts = ["Unable to find package Tiny", "Unable to find package Small"];
        let errors = failed.iter().flat_map(|name| texts.map(|text| restoring.package_error(name, text)));

        // Act
        restore.send_outputs(0, errors.collect()).expect("the engine reads");
        restoring.end(&mut restore, BuildOutcome::Failed).expect("the restore ends");

        // Assert
        assert!(restoring.shell.wait_until_shown(|shell| shell.status_bar() == expected), "the status bar says: {}", restoring.shell.status_bar());
        assert!(restoring.shell.wait_until_shown(|shell| shell.entries().len() == failed.len() * 2), "the entries are {:?}", restoring.shell.entries());
        let entries = restoring.shell.entries();
        for name in failed {
            let entry = json!(["error", texts[0], name, restoring.project_path(name), null]);
            assert!(entries.contains(&entry), "{entry} is not among {entries:?}");
        }
        let projects: Vec<Value> = failed.iter().map(|name| json!({ "name": name, "path": restoring.project_path(name), "reasons": texts })).collect();
        assert_eq!(restoring.state(), json!({ "isRunning": false, "startedBy": "opening", "result": "failed", "failedProjects": projects }));
        assert!(restoring.starts_nothing(), "it was tried again");
        assert!(restoring.shell.is_enabled(BUILD_SOLUTION) && restoring.shell.is_enabled(RESTORE), "the solution cannot be used");
    }
}

/// Covers RESTORE-014 and AGENTS.md rule 30: a process that stops without a word is a failure too, and no project is blamed for it.
#[test]
fn restore_when_its_process_stops_should_say_that_it_failed() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    restore.process.exit();

    // Assert
    assert!(restoring.shell.wait_until_shown(|_| !restoring.is_restoring()), "the restore still counts as running");
    assert_eq!((field(&restoring, "result"), field(&restoring, "failedProjects")), (json!("failed"), json!([])));
    let says_so = restoring.shell.wait_until_shown(|shell| shell.status_bar().contains("could not be restored"));
    assert!(says_so, "the status bar says: {}", restoring.shell.status_bar());
    assert!(restoring.starts_nothing(), "it was tried again");
}

/// Covers RESTORE-014: the next restore takes away what the last one said, and opening the solution again tries again.
#[test]
fn open_solution_when_the_last_restore_failed_should_try_again_and_take_its_errors_away() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut failed = restoring.open_and_restore().expect("the packages are restored");
    failed.send_outputs(0, vec![restoring.package_error("Shop.Web", "not found")]).expect("the engine reads");
    restoring.end(&mut failed, BuildOutcome::Failed).expect("the restore ends");
    let had_error = restoring.shell.wait_until_shown(|shell| !shell.entries().is_empty());

    // Act
    let mut next = restoring.open_and_restore().expect("the packages are restored again");

    // Assert
    restoring.succeed(&mut next).expect("the restore ends");
    restoring.shell.settle();
    assert!(had_error, "the error was never shown");
    assert_eq!((restoring.shell.entries(), field(&restoring, "failedProjects")), (Vec::new(), json!([])));
}

/// Covers RESTORE-010, RESTORE-021 and RESTORE-041: the cross and an agent run the same command, the process is asked to stop, and what was not finished is
/// restored at the next opening.
#[test]
fn cancel_restore_when_a_restore_runs_should_stop_it_until_the_next_opening() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let could_cancel_before = restoring.shell.is_enabled(CANCEL_RESTORE);
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    let outcome = restoring.shell.run(CANCEL_RESTORE);

    // Assert
    assert_eq!((could_cancel_before, outcome), (false, CommandOutcome::Completed));
    assert!(restore.process.receive_until(is_cancellation).is_some(), "the process was not asked to stop");
    assert!(!restoring.shell.is_enabled(CANCEL_RESTORE), "it can be cancelled twice");
    restoring.end(&mut restore, BuildOutcome::Cancelled).expect("the restore ends");
    assert_eq!((field(&restoring, "result"), field(&restoring, "failedProjects")), (json!("cancelled"), json!([])));
    assert_eq!((restoring.shell.entries(), restoring.running_items()), (Vec::new(), Vec::new()));
    assert!(restoring.starts_nothing(), "it was tried again by itself");
    assert!(restoring.open_and_restore().is_ok(), "what was not finished is believed");
}

/// Covers RESTORE-022: the command restores whether it seems needed or not.
#[test]
fn restore_command_when_nothing_is_missing_should_restore_anyway() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    assert!(restoring.starts_nothing(), "a restore was started for nothing");

    // Act
    let outcome = restoring.shell.run(RESTORE);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(restoring.take_restore().is_ok(), "nothing was restored");
    assert_eq!(field(&restoring, "startedBy"), json!("command"));
}

/// Covers RESTORE-022: what the menus and the command search call it.
#[test]
fn restore_command_when_registered_should_be_called_as_the_spec_says() {
    // Arrange
    let restoring = RestoringShell::new(&[]).expect("the shell can be set up");

    // Act
    let command = restoring.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(RESTORE)));

    // Assert
    assert_eq!(command.map(|registered| registered.label), Some("Restore NuGet Packages"));
}

/// Covers RESTORE-022: without a solution and while a restore or a build runs, the command is disabled and does nothing.
#[test]
fn restore_command_when_it_cannot_run_should_be_disabled() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let cannot_run = |moment: &str| {
        assert!(!restoring.shell.is_enabled(RESTORE), "{moment}: it is enabled");
        let outcome = restoring.shell.run(RESTORE);
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{moment}: {outcome:?}");
        assert!(restoring.starts_nothing(), "{moment}: something was started");
    };

    // Act and assert
    cannot_run("without a solution");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    cannot_run("during a restore");
    restoring.succeed(&mut restore).expect("the restore ends");
    assert!(restoring.shell.is_enabled(RESTORE), "it is disabled after the restore");
    let mut build = restoring.shell.start_build().expect("the build starts");
    cannot_run("during a build");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    restoring.shell.wait_for_end();
    assert!(restoring.shell.is_enabled(RESTORE), "it is disabled after the build");
}

/// Covers RESTORE-041 and ADR 0006.
#[test]
fn register_build_when_called_should_say_what_the_commands_for_packages_need_from_an_agent() {
    // Arrange
    let restoring = RestoringShell::new(&[]).expect("the shell can be set up");
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

    for (id, expected) in [(RESTORE, runs_programs), (CANCEL_RESTORE, AgentAccess::Harmless)] {
        // Act
        let command = restoring.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.map(|registered| registered.agent_access), Some(expected), "command: {id}");
    }
}

/// Covers RESTORE-020: a build waits for the restore, says what it waits for, and does not restore a second time after one that succeeded. After one that did
/// not, it tries itself.
#[test]
fn build_solution_when_a_restore_runs_should_wait_for_it() {
    let cases = [(BuildOutcome::Succeeded, RestoreChoice::LeaveOut), (BuildOutcome::Failed, RestoreChoice::Run), (BuildOutcome::Cancelled, RestoreChoice::Run)];
    for (outcome, expected) in cases {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
        let mut restore = restoring.open_and_restore().expect("the packages are restored");

        // Act
        let started = restoring.shell.run(BUILD_SOLUTION);

        // Assert
        assert!(!matches!(started, CommandOutcome::Failed { .. }), "{outcome:?}: the build was refused: {started:?}");
        assert!(restoring.starts_nothing(), "{outcome:?}: the build did not wait");
        assert_eq!((restoring.shell.status_bar().as_str(), &restoring.shell.current()["state"]), (RESTORING, &json!("running")), "{outcome:?}");
        if outcome == BuildOutcome::Succeeded {
            restoring.write_all_results().expect("the files can be written");
        }
        restoring.end(&mut restore, outcome).expect("the restore ends");
        restoring.shell.context.run_until_parked();
        let build = restoring.shell.take_started_build().expect("the build starts after the restore");
        assert_eq!(build.request.restore, expected, "{outcome:?}");
    }
}

/// Covers RESTORE-020: each has its own cancelling.
#[test]
fn cancel_when_a_build_waits_for_a_restore_should_end_the_build_only() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.shell.run(CANCEL);

    // Assert
    assert_eq!(restoring.shell.wait_for_end(), "cancelled");
    assert!(restoring.is_restoring(), "the restore was cancelled too");
    restoring.succeed(&mut restore).expect("the restore goes on and ends");
    assert_eq!(field(&restoring, "result"), json!("succeeded"));
    assert!(restore.process.wait_until_closed(), "the process is still there");
    assert!(!restore.process.received().iter().any(is_cancellation), "the process was asked to stop");
    assert!(restoring.starts_nothing(), "the cancelled build was started");
}

/// Covers RESTORE-021: closing the solution ends the restore at once, with nothing left of it, and nothing starts afterwards.
#[test]
fn close_solution_when_a_restore_runs_should_end_it_at_once() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    restoring.shell.close_solution();

    // Assert
    assert!(restore.process.wait_until_closed(), "the process is still there");
    assert!(restoring.shell.wait_until_shown(|_| !restoring.is_restoring()), "the restore still counts as running");
    assert_eq!((restoring.shell.status_bar().as_str(), restoring.running_items()), ("Ready", Vec::new()));
    assert!(restoring.starts_nothing(), "something went on after the solution was closed");
}

/// Covers RESTORE-021: the solution that is opened instead gets its own restore, and the old one says nothing any more.
#[test]
fn open_solution_when_a_restore_of_another_runs_should_end_that_and_start_its_own() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut old = restoring.open_and_restore().expect("the packages are restored");

    // Act
    restoring.open().expect("the next solution loads");

    // Assert
    assert!(old.process.wait_until_closed(), "the process is still there");
    let mut next = restoring.take_restore().expect("the next solution is restored");
    restoring.succeed(&mut next).expect("the restore ends");
    assert_eq!(field(&restoring, "result"), json!("succeeded"));
}

/// Covers RESTORE-021 and EXITING-004: Rustide ends without a pause and takes the process with it.
#[test]
fn exit_rustide_when_a_restore_runs_should_end_it_at_once() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    restoring.shell.context.update(exit_rustide);

    // Assert
    restoring.shell.context.run_until_parked();
    assert!(restore.process.wait_until_closed(), "the process is still there");
    let has_ended = restoring.shell.wait_until_shown(|shell| shell.context.read(exit_progress) == ExitProgress::Ended);
    assert!(has_ended, "Rustide does not end");
}
