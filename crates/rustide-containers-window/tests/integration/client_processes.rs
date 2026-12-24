//! Hostile-input tests for [`rustide_containers_window::register_containers_window`]: what becomes of the programs that Rustide starts as the client of a
//! container engine. A client that is given up, that printed too much, that a newer read replaced or that an exit leaves behind is ended with everything
//! it started; a client that somebody else ends counts as one that failed; and an action is left to finish when Rustide exits
//! (specs/containers/containers-window.md, CONTAINERS-014, CONTAINERS-110, CONTAINERS-111, CONTAINERS-117 and CONTAINERS-118). Every test reads from the
//! fake client of [`ContainersShell`]; none can reach a real one.
//!
//! `main.rs` does not name this file yet. It needs five things that the fake client does not have: `FakeEngineAnswer::held`, for a client that prints
//! everything and then ends only when it is let; `FakeEngineProgram::held_runs`, the number of runs that have printed and wait; `FakeEngineProgram::release`,
//! which lets them end; `FakeEngineProgram::running`, the number of programs that still run for the fake client, with what its runs started; and
//! `FakeEngineProgram::end_running`, which ends them by force from outside.

use std::{
    thread,
    time::{Duration, Instant},
};

use rustide_commands::CommandOutcome;
use rustide_containers_window::{EngineLimits, fixtures::FakeEngineAnswer};
use serde_json::Value;

use crate::{
    containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE},
    engine_samples::{
        DATABASE_ID, LIST_CONTAINERS, OTHER_ID, Step, WEB_SHOP_IMAGE, begin_reading, calls_of, container_description, container_line, give, has_ended, listing,
        message, print, rows, rows_of_kind, sample_containers, sample_shell_with, selected_ids, show_details, show_window, status, text,
    },
    hostile_input::{FAR, NO_ANSWER, READ_TIMES, SMALL, TOO_LATE, TOO_MUCH, give_up_action, give_up_reads_after, limits_with_times, unhurried_shell},
};

/// How long to wait, without the application, for programs to end. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Ends what a test left running for the fake client when the test is over, also when it failed, so that no test leaves a program behind.
struct RunningClients<'shell> {
    /// The shell whose fake client the test uses.
    shell: &'shell ContainersShell,
}

impl Drop for RunningClients<'_> {
    fn drop(&mut self) {
        // A test that fails already must not fail a second time here, so what cannot be ended is left to the fake client's own end.
        self.shell.engine.end_running().unwrap_or_default();
    }
}

/// Returns how many programs still run for the fake client: its runs that have not ended, and what they started.
#[expect(clippy::panic, reason = "a test that cannot see what runs for the fake client must fail")]
#[track_caller]
fn running(shell: &ContainersShell) -> usize {
    match shell.engine.running() {
        Ok(count) => count,
        Err(error) => panic!("what runs for the fake client could not be counted: {error}"),
    }
}

/// Returns how many runs of the fake client have printed everything and wait to be let go. A test waits for this before it gives the client another
/// answer, so that the run that waits has printed the earlier one.
#[expect(clippy::panic, reason = "a test that cannot see what the fake client waits for must fail")]
#[track_caller]
fn held_runs(shell: &ContainersShell) -> usize {
    match shell.engine.held_runs() {
        Ok(count) => count,
        Err(error) => panic!("the runs of the fake client that wait could not be counted: {error}"),
    }
}

/// Ends every run of the fake client that has not ended, by force and from outside, as another program or the user does.
#[expect(clippy::panic, reason = "a test that cannot end the fake client must fail")]
#[track_caller]
fn end_from_outside(shell: &ContainersShell) {
    if let Err(error) = shell.engine.end_running() {
        panic!("the runs of the fake client could not be ended: {error}");
    }
}

/// Lets the runs of the fake client end that an answer holds.
#[expect(clippy::panic, reason = "a test that cannot let the fake client end must fail")]
#[track_caller]
fn release(shell: &ContainersShell) {
    if let Err(error) = shell.engine.release() {
        panic!("the runs of the fake client could not be let go: {error}");
    }
}

/// Waits until nothing runs for the fake client any more, and returns whether that happened. It does not let the application work, which has exited
/// when this is used: what Rustide leaves for later at its exit never happens.
#[track_caller]
fn nothing_runs_any_more(shell: &ContainersShell) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        if running(shell) == 0 {
            return true;
        }
        thread::park_timeout(Duration::from_millis(20));
    }
    false
}

/// Returns the actions that the window's state lists as failed.
fn failed_actions(shell: &ContainersShell) -> Vec<Value> {
    let state = shell.state(WINDOW_STATE);
    state.get("operations").and_then(Value::as_array).into_iter().flatten().filter(|action| text(action, "/state") == "failed").cloned().collect()
}

/// Covers CONTAINERS-110: when a list, a description or a log is given up because its client never ends, the client is ended by force with everything
/// that it started.
#[test]
fn reads_when_the_client_never_ends_should_end_it_with_everything_it_started() {
    // Arrange
    let cases: [(&str, &str, &[Step]); 3] = [
        (LIST_CONTAINERS, WINDOW_STATE, &[]),
        ("container inspect", DETAILS_STATE, &[("containers.select-container", &[("container", "web-shop")])]),
        ("container logs", DETAILS_STATE, &[("containers.select-container", &[("container", "web-shop")]), ("containers.show-logs", &[])]),
    ];

    for (read, state, steps) in cases {
        // On a busy machine the client may not have begun when its time is over; then it gets more time in another shell.
        let was_run = READ_TIMES.into_iter().any(|patience| {
            let shell = unhurried_shell();
            let _clients = RunningClients { shell: &shell };
            give(&shell, read, FakeEngineAnswer::hanging());
            let reads = calls_of(&shell, read).len();

            // Act
            // The last thing that is done starts the read that never ends; what is read before it has to succeed.
            if steps.is_empty() {
                give_up_reads_after(&shell, patience);
                begin_reading(&shell);
            } else {
                show_window(&shell);
            }
            for (index, (command, arguments)) in steps.iter().enumerate() {
                if index + 1 == steps.len() {
                    give_up_reads_after(&shell, patience);
                }
                show_details(&shell, command, arguments);
            }

            // Assert
            assert!(shell.wait_until(|waiting| message(waiting, state) == TOO_LATE), "{read}: {}", shell.state(state));
            assert!(shell.wait_until(|waiting| running(waiting) == 0), "{read}: the client or what it started still runs");
            calls_of(&shell, read).len() > reads
        });
        assert!(was_run, "{read}: the client was run");
    }
}

/// Covers CONTAINERS-110: an action whose client never ends fails when its time is over, and the client is ended by force with everything that it
/// started.
#[test]
fn stop_when_the_client_never_ends_should_end_it_with_everything_it_started() {
    // Arrange
    let shell = unhurried_shell();
    let _clients = RunningClients { shell: &shell };
    show_window(&shell);

    // Act
    give_up_action(&shell, "container stop", ("containers.stop", &[("container", "web-shop")]), |time| limits_with_times(FAR, time, FAR));

    // Assert
    assert!(shell.wait_until(|waiting| running(waiting) == 0), "the client or what it started still runs");
}

/// Covers CONTAINERS-111: a client that prints more than Rustide reads, or writes more errors, is ended by force. Rustide does not wait for it to end by
/// itself, however far away the end of the time for reads is.
#[test]
fn view_containers_when_the_client_prints_more_than_the_limit_should_end_it() {
    // Arrange
    let lines: Vec<String> = (0..400).map(|index| container_line(&format!("{index:064x}"), &format!("shop-{index}"), WEB_SHOP_IMAGE, "running")).collect();
    let noisy = FakeEngineAnswer::printing(sample_containers()).with_error_output("a warning of the sample client\n".repeat(4_096));
    let cases = [
        ("output", EngineLimits { output_bytes: SMALL, read_time: FAR, ..EngineLimits::default() }, FakeEngineAnswer::printing(listing(&lines))),
        ("error output", EngineLimits { error_bytes: 1_024, read_time: FAR, ..EngineLimits::default() }, noisy),
    ];

    for (case, limits, answer) in cases {
        let shell = sample_shell_with(limits);
        let _clients = RunningClients { shell: &shell };
        give(&shell, LIST_CONTAINERS, answer.held());

        // Act
        begin_reading(&shell);

        // Assert
        assert!(shell.wait_until(|waiting| message(waiting, WINDOW_STATE) == TOO_MUCH), "case: {case}: {}", shell.state(WINDOW_STATE));
        assert_eq!(rows(&shell, WINDOW_STATE), Vec::<Value>::new(), "case: {case}");
        assert!(shell.wait_until(|waiting| running(waiting) == 0), "case: {case}: the client still runs");
    }
}

/// Covers CONTAINERS-117 (with CONTAINERS-116 and CONTAINERS-016): a client that somebody else ends while Rustide reads from it counts as one that failed.
/// The window says that the engine did not answer, although the time for reads is far from over, and shows no list.
#[test]
fn view_containers_when_the_client_is_ended_from_outside_should_say_that_the_engine_did_not_answer() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    give(&shell, LIST_CONTAINERS, FakeEngineAnswer::hanging());
    let reads = calls_of(&shell, LIST_CONTAINERS).len();
    begin_reading(&shell);
    assert!(shell.wait_until(|waiting| calls_of(waiting, LIST_CONTAINERS).len() > reads && running(waiting) > 0), "the client runs");

    // Act
    end_from_outside(&shell);

    // Assert
    assert!(shell.wait_until(|waiting| status(waiting, WINDOW_STATE) == "failed"), "the read goes on: {}", shell.state(WINDOW_STATE));
    assert_eq!(message(&shell, WINDOW_STATE), NO_ANSWER);
    assert_eq!(rows(&shell, WINDOW_STATE), Vec::<Value>::new());
}

/// Covers CONTAINERS-117 (with CONTAINERS-116 and CONTAINERS-071): an action whose client somebody else ends fails as one whose client failed. It is not
/// said to have taken too long, and the status bar names the action that failed.
#[test]
fn stop_when_the_client_is_ended_from_outside_should_fail() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    give(&shell, "container stop", FakeEngineAnswer::hanging());
    show_window(&shell);
    let outcome = shell.run("containers.stop", &[("container", "web-shop")]);
    assert!(shell.wait_until(|waiting| calls_of(waiting, "container stop").len() == 1 && running(waiting) > 0), "the client runs: {outcome:?}");
    assert_eq!(failed_actions(&shell), Vec::<Value>::new());

    // Act
    end_from_outside(&shell);

    // Assert
    assert!(shell.wait_until(|waiting| !failed_actions(waiting).is_empty()), "the action goes on: {}", shell.state(WINDOW_STATE));
    let failed = failed_actions(&shell);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed.iter().all(|action| text(action, "/message") != TOO_LATE), "{failed:?}");
    assert_eq!(shell.status_bar(), "Could not stop web-shop.");
}

/// Covers CONTAINERS-118 and CONTAINERS-014: the client of a list that a newer read replaces is ended by force as soon as the newer read starts, although
/// its time is far from over; and what it had printed by then is dropped, so the list is that of the newer read.
#[test]
fn refresh_when_an_earlier_read_still_runs_should_end_its_client_and_drop_what_it_printed() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    let earlier = listing(&[container_line(OTHER_ID, "ghost", WEB_SHOP_IMAGE, "running")]);
    give(&shell, LIST_CONTAINERS, FakeEngineAnswer::printing(earlier).held());
    let reads = calls_of(&shell, LIST_CONTAINERS).len();
    begin_reading(&shell);
    assert!(shell.wait_until(|waiting| calls_of(waiting, LIST_CONTAINERS).len() > reads && held_runs(waiting) == 1), "the earlier read has printed");
    print(&shell, LIST_CONTAINERS, sample_containers());

    // Act
    let outcome = shell.run("containers.refresh", &[]);

    // Assert
    let is_read_again = |waiting: &ContainersShell| calls_of(waiting, LIST_CONTAINERS).len() > reads + 1 && has_ended(waiting, WINDOW_STATE);
    assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(shell.wait_until(is_read_again), "the newer read does not end: {}", shell.state(WINDOW_STATE));
    assert!(shell.wait_until(|waiting| running(waiting) == 0), "the client of the read that was replaced still runs");
    let names: Vec<String> = rows_of_kind(&shell, "container").iter().map(|row| text(row, "/name")).collect();
    assert_eq!(status(&shell, WINDOW_STATE), "read");
    assert_eq!(names, ["database", "web-shop"]);
}

/// Covers CONTAINERS-118 and CONTAINERS-014 (and the edge case of a selection that changes while its details are read): the client that reads the
/// description of a container is ended by force as soon as another container is selected, and the details are those of the selected one.
#[test]
fn select_container_when_the_read_for_another_container_still_runs_should_end_its_client() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    show_window(&shell);
    give(&shell, "container inspect", FakeEngineAnswer::printing(container_description(&["SHOP_MODE=earlier"])).held());
    assert_eq!(shell.run("containers.select-container", &[("container", "web-shop")]), CommandOutcome::Completed);
    assert!(shell.wait_until(|waiting| calls_of(waiting, "container inspect").len() == 1 && held_runs(waiting) == 1), "the earlier read has printed");
    print(&shell, "container inspect", container_description(&["SHOP_MODE=sample"]));

    // Act
    show_details(&shell, "containers.select-container", &[("container", "database")]);

    // Assert
    assert!(shell.wait_until(|waiting| running(waiting) == 0), "the client of the read that was replaced still runs");
    assert_eq!(selected_ids(&shell), [DATABASE_ID]);
    assert_eq!(status(&shell, DETAILS_STATE), "read");
    assert_eq!(calls_of(&shell, "container inspect").last(), Some(&format!("container inspect {DATABASE_ID}")));
}

/// Covers CONTAINERS-118: a client that still runs for a read when Rustide exits is ended by force, with everything that it started.
#[test]
fn quit_when_a_read_still_runs_should_end_its_client() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    give(&shell, LIST_CONTAINERS, FakeEngineAnswer::hanging());
    let reads = calls_of(&shell, LIST_CONTAINERS).len();
    begin_reading(&shell);
    assert!(shell.wait_until(|waiting| calls_of(waiting, LIST_CONTAINERS).len() > reads && running(waiting) > 0), "the client runs");

    // Act
    shell.context.quit();

    // Assert
    assert!(nothing_runs_any_more(&shell), "the client of the read is left behind");
}

/// Covers CONTAINERS-118: an action that runs when Rustide exits is not ended. Its client goes on, and ends by itself when it has done its work.
#[test]
fn quit_when_an_action_still_runs_should_leave_its_client_to_finish() {
    // Arrange
    let shell = sample_shell_with(limits_with_times(FAR, FAR, FAR));
    let _clients = RunningClients { shell: &shell };
    give(&shell, "container stop", FakeEngineAnswer::printing("").held());
    show_window(&shell);
    let outcome = shell.run("containers.stop", &[("container", "web-shop")]);
    assert!(shell.wait_until(|waiting| calls_of(waiting, "container stop").len() == 1 && held_runs(waiting) == 1), "the client runs: {outcome:?}");

    // Act
    shell.context.quit();

    // Assert
    assert!(running(&shell) > 0, "the client of the action was ended with Rustide");
    release(&shell);
    assert!(nothing_runs_any_more(&shell), "the client did not end by itself");
}
