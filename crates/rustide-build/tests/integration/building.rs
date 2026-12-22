//! Behavior tests for building the solution, with a host the test plays (specs/build/building.md and shared-behavior.md, the parts that need no window).

use gpui::AppContext as _;
use rustide_build::{BuildOptions, register_build};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_host_protocol::{BuildOutcome, BuildSeverity, MessageToHost, ProjectBuildOutcome, SkipReason};
use rustide_user_interface::{CommandDispatcher, DocumentWell, OutputService, SolutionService};
use rustide_workspace::{HostLaunchOptions, OutputEntry, fixtures::FakeLanguageHost};
use serde_json::{Value, json};

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL, plain, report};

/// Returns whether `message` asks the host to stop the build.
const fn is_cancellation(message: &MessageToHost) -> bool {
    matches!(message, MessageToHost::CancelRequestNotification(_))
}

/// Returns the results of the projects of the running or last build, in the order of their numbers.
fn project_results(shell: &BuildShell) -> Vec<Value> {
    let state = shell.state("build.projects");
    let projects = state.get("projects").and_then(Value::as_array);
    projects.into_iter().flatten().map(|project| project.get("result").cloned().unwrap_or_default()).collect()
}

/// Covers BUILD-010 and item 1 of "What the host has to deliver".
#[test]
fn build_solution_when_a_solution_is_open_should_ask_a_new_process_to_build_it() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let build = shell.start_build().expect("the build starts");

    // Assert
    let request = &build.request;
    assert_eq!(request.solution_path, shell.path_of("Shop.slnx").to_string_lossy());
    assert_eq!((request.configuration.as_deref(), request.platform.as_deref()), (Some("Debug"), Some("Any CPU")), "the build uses the active solution pair");
    let current = shell.current();
    assert_eq!((&current["number"], &current["kind"]), (&json!(1), &json!("build")));
    assert_eq!((&current["scope"], &current["state"]), (&json!("solution"), &json!("running")));
}

/// Covers BUILD-002 and BUILD-040: the shortcut that menus show, and the others that work.
#[test]
fn register_build_when_called_should_give_the_commands_their_shortcuts() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    let no_more: &[&str] = &[];
    for (id, label, shortcut, more_shortcuts) in [(BUILD_SOLUTION, "Build Solution", "F6", &["Ctrl+Shift+B"][..]), (CANCEL, "Cancel", "Ctrl+Break", no_more)] {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let command = command.expect("the command is registered");
        assert_eq!((command.label, command.shortcut, command.more_shortcuts), (label, Some(shortcut), more_shortcuts));
        assert_eq!(command.shortcut_context, None, "{id} works wherever the focus is");
        for text in command.shortcut.iter().chain(command.more_shortcuts) {
            assert!(shortcut_keystrokes(text).is_some(), "{text} is bound to no key");
        }
    }
}

#[test]
fn register_build_when_called_twice_should_return_an_error() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let launch = HostLaunchOptions::new("dotnet".into(), "Rustide.Host.dll".into());

    // Act
    let result = shell.context.update(|app| {
        let solution = app.new(|_| SolutionService::new(launch.clone()));
        let documents = app.new(|_| DocumentWell::new());
        register_build(app, &solution, &documents, &shell.docking, BuildOptions::new(launch))
    });

    // Assert
    assert!(result.is_err(), "the commands are registered twice");
}

/// Covers BUILD-004, and the edge case of cancelling with no build running: nothing happens, and no message appears.
#[test]
fn commands_when_there_is_nothing_to_do_should_be_disabled_and_change_nothing() {
    // Arrange
    let host = FakeLanguageHost::default();
    let options = BuildOptions::with_connection(host.connector());
    let shell = BuildShell::with_options(host, options, "<Solution />").expect("the shell can be set up");
    let status = shell.status_bar();

    // Act
    let outcomes = [BUILD_SOLUTION, CANCEL].map(|id| (shell.is_enabled(id), shell.run(id)));

    // Assert
    for (is_enabled, outcome) in outcomes {
        assert!(!is_enabled);
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "unexpected outcome: {outcome:?}");
    }
    assert_eq!(shell.status_bar(), status);
    assert_eq!(shell.state("build.status"), json!({ "isRunning": false, "current": null, "recent": [] }));
    shell.open_solution().expect("the solution can be opened");
    assert_eq!((shell.is_enabled(BUILD_SOLUTION), shell.is_enabled(CANCEL)), (true, false));
}

/// Covers BUILD-045 to BUILD-047 and OUTPUT-044: the lines of our own, the numbers, and the tools' lines unchanged.
#[test]
fn output_when_a_build_runs_should_hold_our_lines_and_those_of_the_tools() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let failed_path = build.project(1, "Shop.Core").path;

    // Act
    build.send_started(4).expect("the engine reads");
    build.send_outputs(0, vec![plain(None, "  Restored everything.")]).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_outputs(0, vec![report(Some(1), BuildSeverity::Error, "broken", Some("/shop/a.cs")), plain(Some(1), "one\ntwo")]).expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Failed).expect("the engine reads");
    let dependency = SkipReason::DependencyFailed { project_path: failed_path };
    build.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::Skipped { reason: dependency }).expect("the engine reads");
    build.send_project_finished(3, "Shop.Tests", ProjectBuildOutcome::UpToDate).expect("the engine reads");
    build.send_project_finished(4, "Shop.Old", ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration }).expect("the engine reads");
    build.send_outputs(1_234, vec![plain(None, "after a gap")]).expect("the engine reads");
    build.send_response(BuildOutcome::Failed, [0, 1, 1, 2]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    let lines = shell.lines();
    let expected_start = [
        "Building solution Shop (Debug, Any CPU) at 14:03:27",
        "  Restored everything.",
        "1> --- Shop.Core: building (Debug, Any CPU)",
        "1>reported: broken",
        "1>one",
        "1>two",
        "2> --- Shop.Web: skipped, because Shop.Core failed",
        "3> --- Shop.Tests: up to date",
    ];
    assert_eq!(lines.get(..expected_start.len()), Some(expected_start.map(str::to_owned).as_slice()));
    let [not_in_configuration, gap, after_gap, end] = &lines[expected_start.len()..] else { panic!("unexpected lines: {lines:#?}") };
    assert!(not_in_configuration.starts_with("4> --- Shop.Old: skipped, because "), "unexpected line: {not_in_configuration}");
    assert!(gap.contains("1,234") || gap.contains("1234"), "the line does not say how many were left out: {gap}");
    assert_eq!(after_gap, "after a gap");
    assert_eq!(end, "=== Build finished in 12.4 seconds: 0 succeeded, 1 failed, 1 up to date, 2 skipped ===");
}

/// Covers BUILD-050 for the output: it is emptied and chosen as soon as a build starts, whichever was chosen before.
#[test]
fn output_when_the_next_build_starts_should_begin_again_and_be_chosen() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let other = shell.context.update(|app| OutputService::register(app, "Git")).expect("the name is new");
    other.append([OutputEntry { text: "fetched".to_owned(), project_number: None, message: None }]);
    let mut first = shell.start_build().expect("the build starts");
    first.send_started(1).expect("the engine reads");
    first.send_outputs(0, vec![plain(None, "of the first build")]).expect("the engine reads");
    first.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    let after_first = (shell.state("output.text")["selected"].clone(), shell.lines());
    shell.run_with("output.select-source", &CommandArguments::default().with("name", "Git"));
    let chosen_between = shell.lines();

    // Act
    let mut second = shell.start_build().expect("the next build starts");
    let at_start = (shell.state("output.text")["selected"].clone(), shell.lines());
    second.send_started(1).expect("the engine reads");
    let has_begun = shell.wait_until(|waiting| !waiting.lines().is_empty());

    // Assert
    assert_eq!(after_first.0, json!("Build"));
    assert!(after_first.1.contains(&"of the first build".to_owned()), "unexpected lines: {:?}", after_first.1);
    assert_eq!(chosen_between, ["fetched"]);
    assert_eq!(at_start, (json!("Build"), Vec::new()));
    assert!(has_begun);
    assert_eq!(shell.lines(), ["Building solution Shop (Debug, Any CPU) at 14:03:27"]);
}

/// Covers BUILD-020 and BUILD-030: changed files are saved before the host is asked to build, and the build counts as running from the first moment.
#[test]
fn build_solution_when_documents_have_changes_should_save_them_first() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    shell.run(BUILD_SOLUTION);

    // Assert
    assert!(shell.host.try_next_start().is_none(), "the build did not wait for the file");
    let second = shell.run(BUILD_SOLUTION);
    assert!(matches!(second, CommandOutcome::Failed { .. }), "another build started meanwhile: {second:?}");
    saved.try_send(Ok(())).expect("the document waits");
    shell.context.run_until_parked();
    assert!(shell.take_started_build().is_ok(), "the build does not start once the file is saved");
    assert_eq!(shell.is_dirty(), Some(false));
}

/// Covers BUILD-021 and BUILD-070: nothing starts, the reason is shown, what is shown of the last build stays, and the state and its list of builds say what
/// became of the number that the command has returned.
#[test]
fn build_solution_when_a_file_cannot_be_saved_should_not_start_and_keep_the_last_build() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut last = shell.start_build().expect("the build starts");
    last.send_started(1).expect("the engine reads");
    last.send_outputs(0, vec![report(None, BuildSeverity::Error, "of the last build", None)]).expect("the engine reads");
    last.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    let before = (shell.lines(), shell.entries());
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    shell.run(BUILD_SOLUTION);
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");

    // Assert
    assert!(shell.wait_until(|waiting| waiting.state("build.status")["isRunning"] == json!(false)));
    assert!(shell.host.try_next_start().is_none(), "a process was started");
    let status = shell.status_bar();
    assert!(status.contains("Customer.cs") && status.contains("the disk is full"), "unexpected status: {status}");
    assert_eq!((shell.lines(), shell.entries()), before);
    assert!(shell.is_enabled(BUILD_SOLUTION));
    let current = shell.current();
    assert_eq!((&current["number"], &current["state"]), (&json!(2), &json!("notStarted")));
    assert!(current["reason"].as_str().is_some_and(|reason| reason.contains("Customer.cs") && reason.contains("the disk is full")), "no reason: {current}");
    let recent = shell.state("build.status")["recent"].as_array().cloned().unwrap_or_default();
    let builds: Vec<_> = recent.iter().map(|build| (build["number"].clone(), build["state"].clone())).collect();
    assert_eq!(builds, [(json!(2), json!("notStarted")), (json!(1), json!("failed"))]);
}

/// Covers BUILD-070 and BUILD-071 while a build runs.
#[test]
fn states_when_a_build_runs_should_say_how_far_it_is() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    build.send_started(3).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_project_started(2, "Shop.Web").expect("the engine reads");

    // Assert
    assert!(shell.wait_until(|waiting| waiting.current()["lastStartedProject"] == json!("Shop.Web")), "unexpected state: {}", shell.current());
    let status = shell.state("build.status");
    let current = &status["current"];
    assert_eq!((&status["isRunning"], &current["state"], &status["recent"]), (&json!(true), &json!("running"), &json!([])));
    assert_eq!((&current["projectCount"], &current["succeededCount"], &current["failedCount"]), (&json!(3), &json!(1), &json!(0)));
    let projects = shell.state("build.projects");
    assert_eq!(project_results(&shell), [json!("succeeded"), json!("running")]);
    assert_eq!((&projects["projectCount"], &projects["firstProject"]), (&json!(2), &json!(0)));
}

/// Covers BUILD-070 and BUILD-071 after a build: every field.
#[test]
fn states_when_a_build_has_ended_should_describe_it() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(3).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");

    // Act
    build.send_response(BuildOutcome::Failed, [1, 1, 0, 1]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    let mut status = shell.state("build.status");
    assert!(status["current"]["startedAt"].is_string(), "no start time: {status}");
    status["current"]["startedAt"] = Value::Null;
    let expected = json!({
        "isRunning": false,
        "current": {
            "number": 1, "kind": "build", "scope": "solution", "configuration": "Debug", "platform": "Any CPU", "state": "failed", "reason": null, "startedAt": null,
            "durationMilliseconds": 12_400, "projectCount": 3, "succeededCount": 1, "failedCount": 1, "upToDateCount": 0, "skippedCount": 1,
            "errorCount": 2, "warningCount": 1, "lastStartedProject": "Shop.Core",
        },
        "recent": [{ "number": 1, "kind": "build", "state": "failed", "durationMilliseconds": 12_400 }],
    });
    assert_eq!(status, expected);
    let path = build.project(1, "Shop.Core").path;
    let project = json!({
        "number": 1, "name": "Shop.Core", "path": path, "configuration": "Debug", "platform": "Any CPU", "result": "succeeded", "durationMilliseconds": 1_500,
    });
    assert_eq!(shell.state("build.projects")["projects"], json!([project]));
}

/// Covers BUILD-070: the last 20 builds, the newest first.
#[test]
fn status_when_many_builds_ran_should_list_the_last_twenty() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    for _ in 0..22 {
        // Act
        shell.start_build().expect("the build starts").send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
        assert_eq!(shell.wait_for_end(), "succeeded");
    }

    // Assert
    let recent = shell.state("build.status")["recent"].as_array().cloned().unwrap_or_default();
    let numbers: Vec<_> = recent.iter().filter_map(|build| build["number"].as_u64()).collect();
    assert!(numbers.iter().copied().eq((3..=22).rev()), "unexpected builds: {numbers:?}");
}

/// Covers ERRORLIST-031, ERRORLIST-034, ERRORLIST-035 and BUILDBASE-052: entries come from the data, never from text, replace those of the project unless it
/// was skipped, and are there when the build has ended.
#[test]
fn entries_when_the_next_build_reports_should_replace_those_of_the_projects_it_compiled() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let file = shell.path_of("Customer.cs").to_string_lossy().into_owned();
    let mut first = shell.start_build().expect("the build starts");
    first.send_started(3).expect("the engine reads");
    let outputs = vec![
        report(None, BuildSeverity::Error, "no project", None),
        report(Some(1), BuildSeverity::Error, "broken", Some(&file)),
        report(Some(1), BuildSeverity::Error, "broken", Some(&file)),
        plain(Some(1), "/shop/Customer.cs(1,1): error CS0001: this is only text"),
        report(Some(2), BuildSeverity::Warning, "unused", Some(&file)),
        report(Some(3), BuildSeverity::Error, "old", Some(&file)),
    ];
    first.send_project_started(1, "Shop.Core").expect("the engine reads");
    first.send_project_started(2, "Shop.Web").expect("the engine reads");
    first.send_project_started(3, "Shop.Old").expect("the engine reads");
    first.send_outputs(0, outputs).expect("the engine reads");
    first.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Failed).expect("the engine reads");
    first.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    first.send_project_finished(3, "Shop.Old", ProjectBuildOutcome::Failed).expect("the engine reads");
    first.send_response(BuildOutcome::Failed, [1, 2, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    let after_first = shell.entries();

    // Act
    let mut second = shell.start_build().expect("the next build starts");
    second.send_started(3).expect("the engine reads");
    second.send_project_started(1, "Shop.Core").expect("the engine reads");
    second.send_outputs(0, vec![report(Some(1), BuildSeverity::Message, "a hint", None)]).expect("the engine reads");
    second.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    second.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::UpToDate).expect("the engine reads");
    let not_taking_part = ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration };
    second.send_project_finished(3, "Shop.Old", not_taking_part).expect("the engine reads");
    second.send_response(BuildOutcome::Succeeded, [1, 0, 1, 1]).expect("the engine reads");
    let ended_as = shell.wait_for_end();

    // Assert
    let no_project = json!(["error", "no project", null, null, null]);
    let warning = json!(["warning", "unused", "Shop.Web", file, 3]);
    let of_skipped = json!(["error", "old", "Shop.Old", file, 3]);
    assert_eq!(after_first, [no_project, json!(["error", "broken", "Shop.Core", file, 3]), of_skipped.clone(), warning.clone()]);
    assert_eq!(ended_as, "succeeded");
    assert_eq!(shell.entries(), [of_skipped, warning, json!(["message", "a hint", "Shop.Core", null, null])]);
    assert_eq!(shell.state("error-list.entries")["buildNumber"], json!(2));
}

/// Covers item 9 of "What the host has to deliver": every batch is acknowledged, so that the host goes on sending, and no line is lost.
#[test]
fn output_when_batches_arrive_should_tell_the_host_that_they_were_taken() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let batch_count = 200_u32;

    // Act
    for batch in 0..batch_count {
        build.send_outputs(0, (0..1_000).map(|line| plain(None, &format!("{batch}:{line}"))).collect()).expect("the engine reads");
    }

    // Assert
    let mut taken = 0;
    while taken < batch_count {
        let message = build.process.receive();
        let Some(MessageToHost::BuildOutputTakenNotification(notification)) = message else { panic!("only {taken} batches were taken: {message:?}") };
        assert_eq!(notification.request_id, build.request.request_id);
        taken += notification.batch_count.get();
    }
    assert_eq!(taken, batch_count);
    assert!(shell.wait_until(|waiting| waiting.state("output.text")["lineCount"] == json!(200_000)), "lines are missing");
}

/// Covers BUILD-040 to BUILD-042: the host is asked to stop, and what ended and arrived stays.
#[test]
fn cancel_when_a_build_runs_should_ask_the_host_to_stop_and_end_as_cancelled() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(3).expect("the engine reads");
    build.send_outputs(0, vec![report(None, BuildSeverity::Error, "arrived", None)]).expect("the engine reads");
    assert!(shell.wait_until(|waiting| waiting.current()["projectCount"] == json!(3)));

    // Act
    let is_enabled = shell.is_enabled(CANCEL);
    let outcome = shell.run(CANCEL);
    let meanwhile = (shell.current()["state"].clone(), shell.is_enabled(CANCEL), shell.is_enabled(BUILD_SOLUTION));
    let request = build.process.receive_until(is_cancellation);
    build.send_response(BuildOutcome::Cancelled, [1, 0, 0, 2]).expect("the engine reads");

    // Assert
    assert!(is_enabled);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(meanwhile, (json!("cancelling"), false, false));
    let Some(MessageToHost::CancelRequestNotification(cancellation)) = request else { panic!("the host was not asked to stop") };
    assert_eq!(cancellation.request_id, build.request.request_id);
    assert_eq!(shell.wait_for_end(), "cancelled");
    assert_eq!(shell.lines().last().map(String::as_str), Some("=== Build cancelled after 12.4 seconds: 1 succeeded, 0 failed, 0 up to date, 2 skipped ==="));
    assert_eq!(shell.entries(), [json!(["error", "arrived", null, null, null])]);
}

/// Covers BUILD-041: what has not ended after the limit is ended by force, and the projects that had not ended count as skipped.
#[test]
fn cancel_when_the_host_does_not_react_should_end_it_by_force() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(3).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_project_started(2, "Shop.Web").expect("the engine reads");
    assert!(shell.wait_until(|waiting| waiting.current()["lastStartedProject"] == json!("Shop.Web")));

    // Act
    shell.run(CANCEL);

    // Assert
    assert_eq!(shell.wait_for_end(), "cancelled");
    assert!(build.process.wait_until_closed(), "the connection to the host is still open");
    let current = shell.current();
    assert_eq!((&current["succeededCount"], &current["failedCount"], &current["skippedCount"]), (&json!(1), &json!(0), &json!(2)));
    assert_eq!(project_results(&shell), [json!("succeeded"), json!("skipped")]);
    let end = shell.lines().last().cloned().unwrap_or_default();
    assert!(end.starts_with("=== Build cancelled after ") && end.ends_with(": 1 succeeded, 0 failed, 0 up to date, 2 skipped ==="), "unexpected line: {end}");
    assert!(shell.start_build().is_ok(), "the next build does not start");
}

/// Covers BUILD-021 and BUILD-041 while files are still being saved: nothing new is started, and the build ends as cancelled.
#[test]
fn cancel_when_files_are_being_saved_should_start_no_process() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (_path, saved) = shell.open_changed_document("Customer.cs");
    shell.run(BUILD_SOLUTION);

    // Act
    let outcome = shell.run(CANCEL);
    // The document may have stopped waiting already, which is fine.
    drop(saved.try_send(Ok(())));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.wait_until(|waiting| waiting.state("build.status")["isRunning"] == json!(false)), "the build is still running");
    assert!(shell.host.try_next_start().is_none(), "a process was started after the build was cancelled");
    let current = shell.current();
    assert_eq!((&current["number"], &current["state"]), (&json!(1), &json!("cancelled")));
}

/// A build that had ended when the request to stop arrived keeps its result (AGENTS.md rule 30).
#[test]
fn cancel_when_the_build_ends_by_itself_should_keep_its_result() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(1).expect("the engine reads");

    // Act
    shell.run(CANCEL);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "succeeded");
}

/// Covers BUILDBASE-022 and BUILDBASE-057: the build fails, says so in our own words, keeps what arrived, the project that was being built counts as failed and
/// the one that had not started as skipped, and the next build starts a new process.
#[test]
fn build_solution_when_the_process_ends_unexpectedly_should_fail_and_say_so() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(3).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_outputs(0, vec![plain(Some(1), "arrived"), report(Some(1), BuildSeverity::Warning, "unused", None)]).expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_project_started(2, "Shop.Web").expect("the engine reads");

    // Act
    build.process.exit();

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    let lines = shell.lines();
    assert!(lines.contains(&"1>arrived".to_owned()), "unexpected lines: {lines:?}");
    assert!(lines.iter().any(|line| line.contains("build process")), "the output does not say what happened: {lines:?}");
    let entries = shell.entries();
    let [stopped, warning] = entries.as_slice() else { panic!("unexpected entries: {entries:?}") };
    assert_eq!((&stopped[0], &stopped[2], &stopped[3]), (&json!("error"), &Value::Null, &Value::Null));
    assert!(stopped[1].as_str().is_some_and(|text| text.contains("build process")), "unexpected entry: {stopped}");
    assert_eq!(warning[1], json!("unused"));
    let current = shell.current();
    assert_eq!((&current["succeededCount"], &current["failedCount"], &current["skippedCount"]), (&json!(1), &json!(1), &json!(1)));
    assert_eq!((&current["errorCount"], &current["warningCount"]), (&json!(1), &json!(1)), "the message that the process stopped is an error");
    assert_eq!(project_results(&shell), [json!("succeeded"), json!("failed")]);
    let mut next = shell.start_build().expect("the next build starts a new process");
    next.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
}

/// Covers BUILDBASE-022 for a process that cannot even be started.
#[test]
fn build_solution_when_the_process_cannot_be_started_should_fail_and_say_why() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.host.fail_next_starts(1);

    // Act
    shell.run(BUILD_SOLUTION);

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    let entries = shell.entries();
    assert!(entries.len() == 1 && entries[0][1].as_str().is_some_and(|text| text.contains("told to fail")), "unexpected entries: {entries:?}");
    assert!(shell.start_build().is_ok(), "the next build does not start");
}

/// Covers BUILD-043: closing the solution stops the build, nothing of it appears later, and the next solution can be built at once.
#[test]
fn close_when_a_build_runs_should_cancel_it_and_show_nothing_of_it_later() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(1).expect("the engine reads");
    assert!(shell.wait_until(|waiting| !waiting.lines().is_empty()));

    // Act
    shell.close_solution();

    // Assert
    assert_eq!((shell.lines(), shell.entries()), (Vec::new(), Vec::new()));
    assert!(build.process.receive_until(is_cancellation).is_some(), "the host was not asked to stop");
    shell.open_solution().expect("a solution can be opened");
    let mut next = shell.start_build().expect("the next build starts while the other one is being stopped");
    // Whether the engine still reads what the stopped build says is up to it.
    drop(build.send_outputs(0, vec![report(None, BuildSeverity::Error, "late", None)]));
    drop(build.send_response(BuildOutcome::Cancelled, [0, 0, 0, 1]));
    next.send_started(1).expect("the engine reads");
    next.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
    assert_eq!(shell.lines().len(), 2, "unexpected lines: {:?}", shell.lines());
    assert_eq!(shell.entries(), Vec::<Value>::new());
    assert!(shell.wait_until(|_| true) && build.process.wait_until_closed(), "the process of the closed solution was not ended");
}

/// Covers BUILD-043 and BUILDBASE-026: the process of the build does not stay behind when Rustide exits.
#[test]
fn quit_when_a_build_runs_should_end_its_process() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    build.send_started(1).expect("the engine reads");
    assert!(shell.wait_until(|waiting| !waiting.lines().is_empty()));

    // Act
    shell.context.quit();

    // Assert
    assert!(build.process.wait_until_closed(), "the connection to the host is still open");
}
