//! Integration tests for finding the tests of a solution with a host of their own (TESTEXP-010, TESTEXP-114, TESTEXP-121 to TESTEXP-123, TESTEXP-126 and
//! TESTEXP-127). A fake host plays the process: what it is asked and what the list shows of what it says.

use std::{slice, sync::Arc};

use rustide_commands::CommandOrigin;
use rustide_host_protocol::{DiscoverTestsResponse, MessageFromHost, TestOutputSeverity, TestRequestOutcome};
use rustide_user_interface::{CommandDispatcher, Evaluations, SolutionBuildEvent};
use rustide_workspace::{AgentChange, EvaluationWork, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};

use crate::{
    test_explorer_shell::{RUN_STATE, SAMPLE_ROWS, TestExplorerShell, sample_tests},
    test_host::{REQUEST, discover_request, discovered, finding_ended, output},
};

/// Returns the rows that [`SAMPLE_ROWS`] names.
fn sample_rows() -> Vec<(usize, String)> {
    SAMPLE_ROWS.map(|(level, name)| (level, name.to_owned())).to_vec()
}

/// Covers TESTEXP-010, TESTEXP-121, TESTEXP-122, TESTEXP-004 and TESTEXP-005: once a solution that a person opened has loaded, a host is asked for all its
/// tests, the list shows what the host names while it goes on, and the status line says how far that is.
#[test]
fn open_solution_when_a_person_opened_it_should_ask_a_host_for_all_tests_and_list_what_it_names() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    let (first, rest) = tests.split_at(2);

    // Act
    shell.open_solution();
    let (mut process, request) = shell.next_host();
    let asked = discover_request(&request).cloned();
    let at_first = (shell.run_state("isFinding"), shell.run_state("isRunning"), shell.window_state("statusLine"), shell.window_state("progressLine"));
    process.send(&discovered(first, false)).expect("the host is listened to");
    let has_some = shell.wait_until(|waiting| waiting.run_state("foundCount") == json!(2));
    let shown_meanwhile = shell.names();
    process.send(&discovered(rest, true)).expect("the host is listened to");
    let has_all = shell.wait_until(|waiting| waiting.run_state("foundCount") == json!(5));
    let status_meanwhile = shell.window_state("statusLine");
    process.send(&finding_ended()).expect("the host is listened to");
    let has_ended = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

    // Assert
    let asked = asked.expect("the host is asked to find tests");
    assert_eq!((asked.request_id, asked.project_paths), (REQUEST, None));
    assert_eq!(Some(asked.solution_path), shell.solution_path());
    assert_eq!(at_first, (json!(true), json!(false), json!("Looking for tests: 0 found"), json!("moving")));
    assert!(has_some && has_all && has_ended, "{}", shell.state(RUN_STATE));
    assert!(shown_meanwhile.iter().any(|name| name == "Removes_an_item"), "{shown_meanwhile:?}");
    assert_eq!(status_meanwhile, json!("Looking for tests: 5 found"));
    assert_eq!(shell.shown(), sample_rows());
    assert_eq!((shell.window_state("statusLine"), shell.window_state("progressLine")), (json!("Ready"), Value::Null));
    assert_eq!(shell.build_hold(), None);
}

/// Covers SECTX-058: the tests of a project that is unloaded are gone, those of the others stay, and what is looked for next goes without the project.
#[test]
fn unload_projects_when_a_project_has_tests_should_forget_them_and_leave_it_out_of_the_next_search() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let library = SampleSolutionLoad::new().project_path("Sample.Library");
    let (of_library, others): (Vec<_>, Vec<_>) = sample_tests().into_iter().partition(|test| test.name.starts_with("Counts"));
    let MessageFromHost::TestsDiscoveredNotification(mut found_in_library) = discovered(&of_library, true) else { panic!("these are tests that were found") };
    found_in_library.project_path = library.to_string_lossy().into_owned();
    shell.open_solution();
    let (mut process, _request) = shell.next_host();
    let messages = [discovered(&others, true), MessageFromHost::TestsDiscoveredNotification(found_in_library), finding_ended()];
    for message in &messages {
        process.send(message).expect("the host is listened to");
    }
    assert!(shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false)), "{}", shell.state(RUN_STATE));
    let before = shell.names();

    // Act
    shell.context.update(|app| shell.solution.update(app, |service, context| service.unload_projects(slice::from_ref(&library), context)));
    let has_forgotten = shell.wait_until(|waiting| !waiting.names().iter().any(|name| name.starts_with("Counts")));
    let after = shell.names();
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
    let (_process, request) = shell.next_host();

    // Assert
    assert!(before.iter().any(|name| name.starts_with("Counts")), "{before:?}");
    assert!(has_forgotten && after.iter().any(|name| name == "Adds_the_price"), "{after:?}");
    let named = discover_request(&request).and_then(|asked| asked.project_paths.clone()).expect("the projects to search are named");
    assert!(!named.is_empty() && !named.contains(&library.to_string_lossy().into_owned()), "{named:?}");
}

/// Covers TESTEXP-004: a test that the host names twice, in one message or in two, counts once among the tests found.
#[test]
fn status_line_when_the_host_names_a_test_twice_should_count_it_once() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    let (first, more) = (tests.get(..2).unwrap_or_default(), tests.get(..3).unwrap_or_default());
    shell.open_solution();
    let (mut process, _request) = shell.next_host();

    // Act
    process.send(&discovered(first, false)).expect("the host is listened to");
    process.send(&discovered(&[more, first].concat(), false)).expect("the host is listened to");
    let has_all = shell.wait_until(|waiting| waiting.run_state("foundCount").as_u64().is_some_and(|count| count > 2));

    // Assert
    assert!(has_all, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.run_state("foundCount"), shell.window_state("statusLine")), (json!(3), json!("Looking for tests: 3 found")));
}

/// Covers TESTEXP-114 as far as it is decided: after an agent opened a solution its tests are not looked for by itself. After a build they are, whoever
/// opened the solution (TESTEXP-010).
#[test]
fn open_solution_when_an_agent_opened_it_should_look_for_no_tests_until_a_build_has_ended() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");

    // Act
    shell.open_solution_as(CommandOrigin::Agent(None));
    let after_opening = (shell.run_state("isFinding"), shell.run_state("phase"), shell.window_state("statusLine"));
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
    let after_the_build = shell.run_state("isFinding");
    let (_process, request) = shell.next_host();

    // Assert
    assert_eq!(after_opening, (json!(false), Value::Null, json!("Ready")));
    assert_eq!(after_the_build, json!(true));
    assert!(discover_request(&request).is_some(), "{request:?}");
}

/// Covers TESTEXP-010: a build replaces the files that tests are found in, so finding them is given up when a build starts, its host is ended, and they
/// are found again when the build has ended. What the host that was given up still says is not taken.
#[test]
fn build_when_one_starts_while_tests_are_found_should_give_that_up_and_find_them_again_afterwards() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    shell.open_solution();
    let (mut given_up, _) = shell.next_host();

    // Act
    shell.report_build(SolutionBuildEvent::Started { number: 7 });
    let during_the_build = shell.run_state("isFinding");
    let is_closed = given_up.wait_until_closed();
    shell.report_build(SolutionBuildEvent::Ended { number: 7, has_succeeded: false, rebuilt_project_paths: Arc::default() });
    let (mut process, request) = shell.next_host();
    // The host that was given up may be gone for whoever listened to it.
    drop(given_up.send(&discovered(&tests, true)));
    process.send(&finding_ended()).expect("the host is listened to");
    let has_ended = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

    // Assert
    assert_eq!(during_the_build, json!(false));
    assert!(is_closed, "the host that was given up is ended");
    assert!(discover_request(&request).is_some(), "{request:?}");
    assert!(has_ended, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.rows(), Vec::<Value>::new());
}

/// Covers TESTEXP-123 and TESTEXP-127: when tests are found again, a test that the host no longer names for its project is gone, and the others stay.
#[test]
fn build_when_it_has_ended_should_find_the_tests_again_and_drop_those_that_are_gone() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    shell.open_solution_with(&tests);
    let kept: Vec<_> = tests.iter().filter(|test| test.name != "Starts_at_zero").cloned().collect();

    // Act
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() });
    let (mut process, _) = shell.next_host();
    process.send(&discovered(&kept, true)).expect("the host is listened to");
    process.send(&finding_ended()).expect("the host is listened to");
    let has_ended = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

    // Assert
    assert!(has_ended, "{}", shell.state(RUN_STATE));
    let names = shell.names();
    assert!(!names.iter().any(|name| name == "Starts_at_zero"), "{names:?}");
    assert!(names.iter().any(|name| name == "Counts(points: 1)"), "{names:?}");
    assert_eq!(names.len(), SAMPLE_ROWS.len().saturating_sub(1));
}

/// Covers TESTEXP-014: nothing of a solution stays when it is closed. Its tests are gone, and the host that was finding them is ended.
#[test]
fn close_when_tests_are_being_found_should_forget_the_tests_and_end_the_host() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution();
    let (mut process, _) = shell.next_host();
    process.send(&discovered(&sample_tests(), false)).expect("the host is listened to");
    let had_rows = shell.wait_until(|waiting| !waiting.rows().is_empty());

    // Act
    shell.close_solution();

    // Assert
    assert!(had_rows, "{}", shell.state(RUN_STATE));
    assert_eq!((shell.rows(), shell.run_state("isFinding"), shell.window_state("statusLine")), (Vec::new(), json!(false), json!("Ready")));
    assert!(process.wait_until_closed(), "the host is ended");
}

/// Covers TESTEXP-128 and TESTEXP-004: when no host can be started, the status line and the "Tests" output say so in a sentence, and nothing goes on.
#[test]
fn open_solution_when_no_host_can_be_started_should_say_so_in_the_status_line_and_the_output() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.host.fail_next_starts(1);

    // Act
    shell.open_solution();
    let has_ended = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

    // Assert
    assert!(has_ended, "{}", shell.state(RUN_STATE));
    let status_line = shell.window_state("statusLine").as_str().unwrap_or_default().to_owned();
    assert!(status_line.starts_with("The test process could not be started"), "{status_line}");
    assert_eq!(shell.output_lines().last(), Some(&status_line));
    assert_eq!(shell.window_state("progressLine"), Value::Null);
}

/// Covers TESTEXP-037: the name of the output is taken when something is first written to it. Where no tests were looked for or run, there is no output
/// named "Tests", and the name is free for whatever asks for it.
#[test]
fn open_solution_when_no_tests_were_looked_for_or_run_should_leave_the_name_of_the_output_free() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");

    // Act
    shell.open_solution_as(CommandOrigin::Agent(None));
    let taken = shell.take_output_name();

    // Assert
    assert_eq!(shell.run_state("isFinding"), json!(false));
    assert_eq!(taken.err(), None, "the Test Explorer has taken the name of an output that it has written nothing to");
}

/// Covers TESTEXP-037: from the moment when tests are looked for, the output named "Tests" is that of the Test Explorer.
#[test]
fn open_solution_when_its_tests_are_looked_for_should_take_the_name_of_the_output() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");

    // Act
    shell.open_solution();
    let (_process, request) = shell.next_host();
    let taken = shell.take_output_name();

    // Assert
    assert!(discover_request(&request).is_some(), "{request:?}");
    assert_eq!(taken.err(), Some("Tests"));
}

/// Covers TESTEXP-126, TESTEXP-037 and TESTEXP-004: what a host writes goes to the "Tests" output, its warnings and errors are counted at the right end of
/// the status line, and when it says that the tests could not be found, the status line points to the output.
#[test]
fn open_solution_when_the_host_cannot_find_the_tests_should_show_its_texts_and_count_its_errors() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let failed = DiscoverTestsResponse {
        request_id: REQUEST,
        outcome: TestRequestOutcome::Failed,
        test_project_count: 1,
        not_built_project_paths: Vec::new(),
        duration_milliseconds: 3,
    };
    shell.open_solution();
    let (mut process, _) = shell.next_host();
    let counts_before = shell.window_state("statusCounts");

    // Act
    process.send(&output(TestOutputSeverity::Information, "Looking into Shop.Tests.")).expect("the host is listened to");
    process.send(&output(TestOutputSeverity::Error, "Shop.Tests.dll could not be read.")).expect("the host is listened to");
    process.send(&MessageFromHost::DiscoverTestsResponse(failed)).expect("the host is listened to");
    let has_ended = shell.wait_until(|waiting| waiting.run_state("isFinding") == json!(false));

    // Assert
    assert!(has_ended, "{}", shell.state(RUN_STATE));
    assert_eq!(counts_before, json!(["0 Warnings", "0 Errors"]));
    assert_eq!(shell.window_state("statusCounts"), json!(["0 Warnings", "1 Error"]));
    assert_eq!((shell.run_state("warningCount"), shell.run_state("errorCount")), (json!(0), json!(1)));
    assert_eq!(shell.output_lines(), ["Looking into Shop.Tests.", "Shop.Tests.dll could not be read."]);
    assert_eq!(shell.window_state("statusLine"), json!("The tests could not be looked for. The Tests output says why."));
}

/// Covers MCPOPTIONS-065: Rustide looks for no tests by itself while what an agent has written stands in the way, also after a build of that agent, and does
/// again after a build that a person started.
#[test]
fn report_build_when_an_agent_has_written_a_project_file_should_look_for_tests_only_after_a_build_of_a_person() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution_as(CommandOrigin::Agent(None));
    let ended = |number| SolutionBuildEvent::Ended { number, has_succeeded: true, rebuilt_project_paths: Arc::default() };
    shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            drop(Evaluations::note_writing(agent_app, AgentChange::of_files(["App.csproj".into()])));
        });
    });

    // Act
    shell.report_build(ended(1));
    let after_the_agent = (shell.run_state("isFinding"), shell.status_bar());
    let cleared = shell
        .context
        .update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| Evaluations::clear(user_app, EvaluationWork::Build).map(drop)));
    shell.report_build(ended(2));

    // Assert
    assert_eq!(after_the_agent.0, json!(false));
    assert!(after_the_agent.1.contains("AI agent changed files"), "{}", after_the_agent.1);
    assert_eq!((cleared, shell.run_state("isFinding")), (Ok(()), json!(true)));
}
