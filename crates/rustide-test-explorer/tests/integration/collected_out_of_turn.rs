//! Integration tests for what a host says was collected when it is not the turn of that, or not of this run (TESTEXP-100).

use std::{cell::RefCell, rc::Rc};

use gpui::Task;
use rustide_host_protocol::{MessageFromHost, RequestId, TestCollector, TestOutcome, TestRequestOutcome, TestsCollectedNotification};
use rustide_user_interface::{TestRunEnd, TestRunEnding, TestRunParticipant, TestRuns};

use crate::{
    running_tests::{has_ended, shell_with_found_tests},
    test_explorer_shell::{PROJECT, RUN_STATE, TestExplorerShell},
    test_host::{FRAMEWORK, REQUEST, result_of, results, run_ended, run_started},
};

/// The command that runs all tests.
const RUN_ALL: &str = "test.run-all";

/// Has a feature with one collector take part in the runs of `shell`, and returns where it notes how each run ended.
fn ends_of_a_participant(shell: &TestExplorerShell) -> Rc<RefCell<Vec<TestRunEnd>>> {
    let ends: Rc<RefCell<Vec<TestRunEnd>>> = Rc::default();
    let noted = Rc::clone(&ends);
    let collector = TestCollector {
        name: "Counter".to_owned(),
        in_process_type_name: "Counting.InProcess".to_owned(),
        assembly_path: "/tools/counting.dll".to_owned(),
        dotnet_framework_assembly_path: None,
        settings: Vec::new(),
        files_folder: "/results/files".to_owned(),
        kept_folder: "/results/kept".to_owned(),
        kept_assembly_names: Vec::new(),
    };
    let participant = TestRunParticipant {
        name: "Counting",
        prepare: Rc::new(move |_, _| Task::ready(vec![collector.clone()])),
        finish: Rc::new(move |end, _| {
            noted.borrow_mut().push(end);
            Task::ready(())
        }),
    };
    shell.context.update(|app| TestRuns::register(app, participant));
    ends
}

/// Returns the message of the request `request_id` that says that the file `file` was collected.
fn collected(request_id: RequestId, file: &str) -> MessageFromHost {
    MessageFromHost::TestsCollectedNotification(TestsCollectedNotification {
        request_id,
        collector_name: "Counter".to_owned(),
        project_path: PROJECT.to_owned(),
        target_framework: FRAMEWORK.to_owned(),
        file_paths: vec![file.to_owned()],
        messages: Vec::new(),
    })
}

/// Returns the files that the feature was told of with `end`.
fn files_of(end: &TestRunEnd) -> Vec<&str> {
    end.collected.iter().flat_map(|left| &left.file_paths).map(String::as_str).collect()
}

/// Covers TESTEXP-100: what was collected for another request is not given to the feature as something of this run.
#[test]
fn run_when_something_was_collected_for_another_request_should_not_tell_the_feature() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let ends = ends_of_a_participant(&shell);
    shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();

    // Act
    for message in [
        collected(RequestId::new(u64::MAX), "/results/files/of-another.json"),
        run_started(5),
        results(&[], all),
        collected(RequestId::new(0), "/results/files/of-none.json"),
        collected(REQUEST, "/results/files/of-this.json"),
        run_ended(TestRequestOutcome::Completed),
    ] {
        process.send(&message).expect("the host is listened to");
    }

    // Assert
    assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    assert_eq!(ends.borrow().iter().map(files_of).collect::<Vec<_>>(), [["/results/files/of-this.json"]]);
}

/// Covers TESTEXP-100: a message about collected files that comes when the run was cancelled does not make it a completed one, and the feature is told once.
#[test]
fn cancel_when_something_is_collected_afterwards_should_still_end_as_cancelled() {
    // Arrange
    let (shell, _) = shell_with_found_tests();
    let ends = ends_of_a_participant(&shell);
    shell.run(RUN_ALL, &[]);
    let (mut process, _) = shell.next_host();
    process.send(&run_started(5)).expect("the host is listened to");

    // Act
    shell.run("test.cancel", &[]);
    // The host may be gone already, which is as good.
    let _is_sent = process.send(&collected(REQUEST, "/results/files/late.json")).is_ok();
    process.exit();

    // Assert
    assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    assert_eq!(ends.borrow().iter().map(|end| end.ending).collect::<Vec<_>>(), [TestRunEnding::Cancelled]);
}

/// Covers TESTEXP-100: what one run collected is not given to the feature with the next one.
#[test]
fn run_when_the_run_before_collected_something_should_not_tell_of_it_again() {
    // Arrange
    let (shell, tests) = shell_with_found_tests();
    let ends = ends_of_a_participant(&shell);

    // Act
    for file in ["/results/files/first.json", "/results/files/second.json"] {
        shell.run(RUN_ALL, &[]);
        let (mut process, _) = shell.next_host();
        let all = tests.iter().map(|test| result_of(test, TestOutcome::Passed, None)).collect();
        for message in [run_started(5), results(&[], all), collected(REQUEST, file), run_ended(TestRequestOutcome::Completed)] {
            process.send(&message).expect("the host is listened to");
        }
        assert!(has_ended(&shell), "{}", shell.state(RUN_STATE));
    }

    // Assert
    assert_eq!(ends.borrow().iter().map(files_of).collect::<Vec<_>>(), [["/results/files/first.json"], ["/results/files/second.json"]]);
}
