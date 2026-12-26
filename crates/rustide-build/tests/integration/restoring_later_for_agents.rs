//! Hostile-input tests for restores that are remembered while another restore or a build runs, with an agent at work (RESTORE-045, RESTORE-054 and RESTORE-055
//! in specs/packages/restore-on-open.md): what an agent asks for counts with its permissions at both moments, and never as something that a person asked for.

use std::fs;

use rustide_commands::{CommandArguments, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{BuildOutcome, RestoreChoice};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, RUN_PROGRAMS, StateRegistry, fixtures::switch_mcp, restore_packages};
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, CANCEL, PlayedBuild},
    restoring_for_agents::{MCP_IS_OFF, WAITING, allow, is_waiting, read_as_agent, run_as_agent, run_command, write_as_agent},
    restoring_later::{ask, ask_during_a_restore, change_references, take_next_restore},
    restoring_shell::{CANCEL_RESTORE, RESTORE, RestoringShell},
};

/// Something that happens before the turn of what is remembered.
type Change = fn(&RestoringShell);

/// What runs while a restore is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Running {
    /// The restore after opening.
    Restore,
    /// A build of a person.
    Build,
}

impl Running {
    /// Both.
    const ALL: [Self; 2] = [Self::Restore, Self::Build];

    /// Opens the solution and starts this.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn start(self) -> Result<(RestoringShell, PlayedBuild), String> {
        let restoring = RestoringShell::new(&["Shop.Web"])?;
        let running = match self {
            Self::Restore => restoring.open_and_restore()?,
            Self::Build => {
                restoring.write_all_results().map_err(|error| error.to_string())?;
                restoring.open()?;
                restoring.shell.settle();
                restoring.shell.start_build().map_err(|error| error.to_string())?
            }
        };
        Ok((restoring, running))
    }
}

/// Ends `running` with success, after which the packages are there.
///
/// # Errors
///
/// Returns what did not happen.
fn finish(restoring: &RestoringShell, running: &mut PlayedBuild) -> Result<(), String> {
    restoring.write_all_results().map_err(|error| error.to_string())?;
    running.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).map_err(|error| error.to_string())
}

/// Asks for the packages as a feature does for an agent that has the permissions called `names`.
///
/// # Errors
///
/// Returns why that was refused.
fn ask_as_agent(restoring: &RestoringShell, names: &[&'static str]) -> Result<(), String> {
    run_as_agent(restoring, names, restore_packages)
}

/// Takes the restore that follows, ends it, and checks that it was the only one.
///
/// # Errors
///
/// Returns that none followed, or more than one.
fn restore_once(restoring: &RestoringShell) -> Result<(), String> {
    let mut next = take_next_restore(restoring)?;
    restoring.succeed(&mut next)?;
    if restoring.starts_nothing() { Ok(()) } else { Err("something else followed".to_owned()) }
}

/// Has the package go missing, so that a restore is needed whatever the times of the files say, and a person go on. Takes the restore that follows, ends it,
/// and checks that it was the only one.
///
/// # Errors
///
/// Returns that none followed, or more than one.
fn restore_once_after_a_person_goes_on(restoring: &RestoringShell) -> Result<(), String> {
    fs::remove_file(restoring.package_file()).map_err(|error| error.to_string())?;
    go_on_as_a_person(restoring);
    let mut next = restoring.take_restore()?;
    restoring.succeed(&mut next)?;
    if restoring.starts_nothing() { Ok(()) } else { Err("something else followed".to_owned()) }
}

/// Has a person make another configuration active, for which the whole solution is read.
fn go_on_as_a_person(restoring: &RestoringShell) {
    restoring.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::User, |person_app| {
            restoring.shell.solution.update(person_app, |service, context| service.set_configuration_pair("Release", "Any CPU", context));
        });
    });
    restoring.shell.context.run_until_parked();
}

/// Switches MCP off, as the user does in the options window.
fn switch_mcp_off(restoring: &RestoringShell) {
    restoring.shell.context.update(|app| switch_mcp(app, false));
}

/// Returns whether `state` says that a restore is remembered.
fn says_remembered(state: &Value) -> bool {
    state.get("isAnotherRemembered") == Some(&json!(true))
}

/// Covers RESTORE-045, RESTORE-048 and MCPOPTIONS-042: an agent that lacks a permission is refused, and nothing comes later, also when it has the permission
/// by then.
#[test]
fn restore_packages_when_an_agent_lacks_a_permission_should_be_refused_and_not_remembered() {
    let cases: [(bool, &[&'static str], &str); 3] =
        [(false, &[], RUN_PROGRAMS.name), (true, &[RUN_PROGRAMS.name], OPEN_SOLUTIONS.name), (true, &[OPEN_SOLUTIONS.name], RUN_PROGRAMS.name)];
    for running in Running::ALL {
        for (has_written, given, missing) in cases {
            // Arrange
            let (restoring, mut played) = running.start().expect("something runs");
            if has_written {
                write_as_agent(&restoring);
            }

            // Act
            let refusal = ask_as_agent(&restoring, given);
            let state = restoring.state();
            allow(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]);
            finish(&restoring, &mut played).expect("it can end");

            // Assert
            let message = refusal.expect_err("the agent lacks a permission");
            assert!(message.contains("This did not run.") && message.contains(missing), "{running:?} with {given:?}: {message}");
            assert!(!says_remembered(&state), "{running:?} with {given:?}: {state}");
            assert!(restoring.starts_nothing(), "{running:?} with {given:?}: it was remembered");
        }
    }
}

/// Covers RESTORE-045: an agent that has what it needs at both moments gets one restore, also when it asks twice.
#[test]
fn restore_packages_when_an_agent_may_at_both_moments_should_restore_once() {
    for running in Running::ALL {
        for has_written in [false, true] {
            // Arrange
            let (restoring, mut played) = running.start().expect("something runs");
            if has_written {
                write_as_agent(&restoring);
            }
            let asked = [(); 2].map(|()| ask_as_agent(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]));

            // Act
            finish(&restoring, &mut played).expect("it can end");

            // Assert
            assert_eq!(asked, [Ok(()), Ok(())], "{running:?}");
            assert_eq!(restore_once(&restoring), Ok(()), "{running:?}, written: {has_written}");
            assert_eq!(is_waiting(&restoring), has_written, "{running:?}: the agent counts as a person who goes on");
        }
    }
}

/// Has an agent with Run Programs ask during `running`, makes `change`, and ends `running`.
///
/// # Errors
///
/// Returns what did not happen, or why the agent was refused at once.
fn come_to_the_turn_of_an_agent(running: Running, change: impl FnOnce(&RestoringShell)) -> Result<RestoringShell, String> {
    let (restoring, mut played) = running.start()?;
    ask_as_agent(&restoring, &[RUN_PROGRAMS.name])?;
    change(&restoring);
    finish(&restoring, &mut played)?;
    Ok(restoring)
}

/// Checks that nothing is restored after `running` in `restoring`, that `expected` is said, and that nothing of it is done for a person who goes on.
fn assert_refused_at_its_turn(running: Running, restoring: &RestoringShell, expected: &str) {
    assert!(restoring.starts_nothing(), "{running:?}: it was restored for the agent");
    let state = restoring.state();
    restoring.shell.run_with("output.select-source", &CommandArguments::default().with("name", "Packages"));
    let told = format!("{state} {:?} {}", restoring.shell.lines(), restoring.shell.status_bar());
    assert_eq!(state.get("result"), Some(&json!("failed")), "{running:?}: {told}");
    assert!(told.contains("This did not run.") && told.contains(expected), "{running:?}: {told}");
    go_on_as_a_person(restoring);
    assert!(restoring.starts_nothing(), "{running:?}: what an agent asked for ran for a person");
}

/// Covers RESTORE-045, RESTORE-049 and MCPOPTIONS-043: Run Programs is off when the turn comes.
#[test]
fn restore_packages_when_run_programs_is_off_at_the_turn_of_an_agent_should_fail() {
    for running in Running::ALL {
        // Act
        let restoring = come_to_the_turn_of_an_agent(running, |waiting| allow(waiting, &[])).expect("the agent's call is remembered");

        // Assert
        assert_refused_at_its_turn(running, &restoring, RUN_PROGRAMS.name);
    }
}

/// Covers RESTORE-045, RESTORE-049 and MCPOPTIONS-043: MCP is off when the turn comes.
#[test]
fn restore_packages_when_mcp_is_off_at_the_turn_of_an_agent_should_fail() {
    for running in Running::ALL {
        // Act
        let restoring = come_to_the_turn_of_an_agent(running, switch_mcp_off).expect("the agent's call is remembered");

        // Assert
        assert_refused_at_its_turn(running, &restoring, MCP_IS_OFF);
    }
}

/// Covers RESTORE-045, RESTORE-048 and RESTORE-049: an agent has written a project by then, so the one that asked needs Open Solutions too.
#[test]
fn restore_packages_when_an_agent_has_written_before_the_turn_of_an_agent_should_fail() {
    for running in Running::ALL {
        // Act
        let restoring = come_to_the_turn_of_an_agent(running, write_as_agent).expect("the agent's call is remembered");

        // Assert
        assert_refused_at_its_turn(running, &restoring, OPEN_SOLUTIONS.name);
    }
}

/// Covers RESTORE-045: a person and an agent ask, in both orders. One restore runs, also when the agent may not have it any more: it is the person's.
#[test]
fn restore_packages_when_a_person_and_an_agent_ask_should_restore_once_whatever_the_agent_may() {
    let changes: [(&str, Change); 3] =
        [("nothing has changed", |_| ()), ("Run Programs is off", |restoring| allow(restoring, &[])), ("MCP is off", switch_mcp_off)];
    for running in Running::ALL {
        for (case, change) in changes {
            for is_person_first in [true, false] {
                // Arrange
                let (restoring, mut played) = running.start().expect("something runs");
                let by_agent = || ask_as_agent(&restoring, &[RUN_PROGRAMS.name]);
                let asked = if is_person_first { [ask(&restoring), by_agent()] } else { [by_agent(), ask(&restoring)] };

                // Act
                change(&restoring);
                finish(&restoring, &mut played).expect("it can end");

                // Assert
                assert_eq!(asked, [Ok(()), Ok(())], "{running:?}, {case}");
                assert_eq!(restore_once(&restoring), Ok(()), "{running:?}, {case}, the person first: {is_person_first}");
                assert_eq!(restoring.state().get("result"), Some(&json!("succeeded")), "{running:?}, {case}");
            }
        }
    }
}

/// Covers RESTORE-045: an agent that is refused takes nothing away from what a person has asked for.
#[test]
fn restore_packages_when_an_agent_is_refused_after_a_person_asked_should_restore_for_the_person() {
    for running in Running::ALL {
        // Arrange
        let (restoring, mut played) = running.start().expect("something runs");
        ask(&restoring).expect("the person's call is remembered");

        // Act
        let refusal = ask_as_agent(&restoring, &[]);
        finish(&restoring, &mut played).expect("it can end");

        // Assert
        assert!(refusal.is_err(), "{running:?}: the agent was not refused");
        assert_eq!(restore_once(&restoring), Ok(()), "{running:?}");
    }
}

/// Covers RESTORE-045: whoever cancels the running restore does not want the next one either, but an agent leaves what a person has asked for.
#[test]
fn cancel_restore_when_an_agent_or_a_person_cancels_should_leave_only_the_persons_from_an_agent() {
    let cases = [
        ("an agent cancels what both asked for", true, true, true),
        ("an agent cancels what a person asked for", true, false, true),
        ("an agent cancels what an agent asked for", false, true, true),
        ("a person cancels what both asked for", true, true, false),
        ("a person cancels what an agent asked for", false, true, false),
    ];
    for (case, asks_person, asks_agent, cancels_agent) in cases {
        // Arrange
        let (restoring, mut restore) = Running::Restore.start().expect("something runs");
        if asks_person {
            ask(&restoring).expect("the person's call is remembered");
        }
        if asks_agent {
            ask_as_agent(&restoring, &[RUN_PROGRAMS.name]).expect("the agent's call is remembered");
        }

        // Act
        let cancelled = if cancels_agent {
            run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, CANCEL_RESTORE))
        } else {
            restoring.shell.context.update(|app| run_command(app, CANCEL_RESTORE))
        };
        restore.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the restore can end");

        // Assert
        assert_eq!(cancelled, Ok(()), "{case}");
        if asks_person && cancels_agent {
            assert_eq!(restore_once(&restoring), Ok(()), "{case}");
        } else {
            assert!(restoring.starts_nothing(), "{case}: another restore followed");
        }
    }
}

/// Covers RESTORE-045: an agent that cancels a build takes nothing away from what a person has asked for meanwhile.
#[test]
fn cancel_when_an_agent_cancels_the_build_should_restore_for_the_person_afterwards() {
    // Arrange
    let (restoring, mut build) = Running::Build.start().expect("something runs");
    ask(&restoring).expect("the person's call is remembered");

    // Act
    let cancelled = run_as_agent(&restoring, &[], |app| run_command(app, CANCEL));
    build.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the build can end");

    // Assert
    assert_eq!(cancelled, Ok(()));
    assert_eq!(restore_once(&restoring), Ok(()));
}

/// Covers RESTORE-045 and RESTORE-043: what an agent writes after a person has asked is not restored with it. It waits until the person goes on.
#[test]
fn restore_packages_when_an_agent_writes_after_a_person_asked_should_wait_for_the_person() {
    for running in Running::ALL {
        // Arrange
        let (restoring, mut played) = running.start().expect("something runs");
        ask(&restoring).expect("the person's call is remembered");
        write_as_agent(&restoring);

        // Act
        finish(&restoring, &mut played).expect("it can end");
        let has_waited = restoring.starts_nothing();
        let said = restoring.shell.status_bar();

        // Assert
        assert!(has_waited, "{running:?}: what the agent wrote was restored for the person");
        assert!(said.starts_with(WAITING), "{running:?}: the status bar says: {said}");
        assert_eq!(restore_once_after_a_person_goes_on(&restoring), Ok(()), "{running:?}: after the person went on");
    }
}

/// Covers RESTORE-045 and RESTORE-043: the command of the person who has waited does it too, once.
#[test]
fn restore_command_when_a_remembered_restore_waits_for_the_person_should_restore_once() {
    for running in Running::ALL {
        // Arrange
        let (restoring, mut played) = running.start().expect("something runs");
        ask(&restoring).expect("the person's call is remembered");
        write_as_agent(&restoring);
        finish(&restoring, &mut played).expect("it can end");
        assert!(restoring.starts_nothing(), "{running:?}: what the agent wrote was restored for the person");

        // Act
        let outcome = restoring.shell.run(RESTORE);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{running:?}");
        assert_eq!(restore_once(&restoring), Ok(()), "{running:?}");
        assert!(!is_waiting(&restoring), "{running:?}: the person's command does not count");
    }
}

/// Covers RESTORE-045 and RESTORE-043: the request of an agent without Open Solutions opens no way for what an agent wrote after a person asked. The person's
/// goes on waiting, and is there once the person goes on.
#[test]
fn restore_packages_when_an_agent_without_open_solutions_asked_too_should_still_wait_for_the_person() {
    for running in Running::ALL {
        for is_written_first in [true, false] {
            // Arrange
            let (restoring, mut played) = running.start().expect("something runs");
            ask(&restoring).expect("the person's call is remembered");
            if is_written_first {
                write_as_agent(&restoring);
            }
            let by_agent = ask_as_agent(&restoring, &[RUN_PROGRAMS.name]);
            if !is_written_first {
                write_as_agent(&restoring);
            }

            // Act
            finish(&restoring, &mut played).expect("it can end");
            let has_waited = restoring.starts_nothing();

            // Assert
            assert_eq!(by_agent.is_err(), is_written_first, "{running:?}: {by_agent:?}");
            assert!(has_waited, "{running:?}, written first: {is_written_first}: the agent opened the way");
            assert_eq!(restore_once_after_a_person_goes_on(&restoring), Ok(()), "{running:?}, written first: {is_written_first}: after the person went on");
        }
    }
}

/// Covers RESTORE-045 and RESTORE-048: an agent with both permissions may have it done itself. It is no person who goes on, so the rest goes on waiting.
#[test]
fn restore_packages_when_an_agent_with_both_permissions_asked_too_should_restore_for_the_agent() {
    for running in Running::ALL {
        // Arrange
        let (restoring, mut played) = running.start().expect("something runs");
        ask(&restoring).expect("the person's call is remembered");
        write_as_agent(&restoring);
        ask_as_agent(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]).expect("the agent's call is remembered");

        // Act
        finish(&restoring, &mut played).expect("it can end");

        // Assert
        assert_eq!(restore_once(&restoring), Ok(()), "{running:?}");
        assert!(is_waiting(&restoring), "{running:?}: the agent counts as a person who goes on");
    }
}

/// Covers RESTORE-045, RESTORE-049 and RESTORE-054: an agent's build that may not start any more does not take a person's remembered restore with it.
#[test]
fn build_solution_when_the_build_of_an_agent_is_refused_should_restore_for_the_person() {
    let changes: [(&str, Change); 2] = [("Run Programs is off", |restoring| allow(restoring, &[])), ("MCP is off", switch_mcp_off)];
    for (case, change) in changes {
        // Arrange
        let (restoring, mut restore) = ask_during_a_restore().expect("the person's call is remembered");
        change_references(&restoring);
        run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, BUILD_SOLUTION)).expect("the build waits");

        // Act
        change(&restoring);
        finish(&restoring, &mut restore).expect("the restore can end");

        // Assert
        assert_eq!(restore_once(&restoring), Ok(()), "{case}");
        assert_eq!(restoring.shell.wait_for_end(), "failed", "{case}");
    }
}

/// Covers RESTORE-045 and RESTORE-054: an agent's build that was cancelled has not restored in the place of what a person has asked for.
#[test]
fn cancel_when_the_build_of_an_agent_restores_in_the_place_of_a_persons_should_restore_afterwards() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the person's call is remembered");
    change_references(&restoring);
    run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, BUILD_SOLUTION)).expect("the build waits");

    // Act
    let cancelled = run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, CANCEL));
    finish(&restoring, &mut restore).expect("the restore can end");

    // Assert
    assert_eq!(cancelled, Ok(()));
    assert_eq!(restoring.shell.wait_for_end(), "cancelled");
    assert_eq!(restore_once(&restoring), Ok(()));
}

/// Covers RESTORE-045 and RESTORE-054: an agent's build and a person's remembered restore bring the packages once between them, whichever does it.
#[test]
fn build_solution_when_an_agent_builds_with_a_restore_of_a_person_remembered_should_restore_once() {
    // Arrange
    let (restoring, mut restore) = ask_during_a_restore().expect("the person's call is remembered");
    change_references(&restoring);
    run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, BUILD_SOLUTION)).expect("the build waits");

    // Act
    finish(&restoring, &mut restore).expect("the restore can end");

    // Assert
    restoring.shell.settle();
    let mut first = restoring.shell.take_started_build().expect("something starts");
    first.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("it can end");
    restoring.shell.settle();
    if first.request.restore == RestoreChoice::Only {
        let mut build = restoring.shell.take_started_build().expect("the build starts after the restore");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("it can end");
        assert_eq!(build.request.restore, RestoreChoice::LeaveOut);
    } else {
        assert_eq!(first.request.restore, RestoreChoice::Run);
    }
    assert_eq!(restoring.shell.wait_for_end(), "succeeded");
    assert!(restoring.starts_nothing(), "it was restored more than once");
}

/// Covers RESTORE-055: a person and an agent read that a restore is remembered, whoever has asked, and neither who that was. Once it runs, none is remembered.
#[test]
fn restore_state_when_a_restore_is_remembered_should_say_so_to_everybody() {
    for running in Running::ALL {
        for asks_agent in [false, true] {
            // Arrange
            let (restoring, mut played) = running.start().expect("something runs");
            let before = restoring.state();
            let asked = if asks_agent { ask_as_agent(&restoring, &[RUN_PROGRAMS.name]) } else { ask(&restoring) };

            // Act
            let by_person = restoring.state();
            let by_agent = run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| StateRegistry::read(app, "packages.restore"));

            // Assert
            let case = format!("{running:?}, asked by an agent: {asks_agent}");
            assert_eq!(asked, Ok(()), "{case}");
            assert!(!says_remembered(&before), "{case}: before: {before}");
            assert!(says_remembered(&by_person), "{case}: a person reads: {by_person}");
            assert_eq!(by_agent, Some(by_person), "{case}");
            finish(&restoring, &mut played).expect("it can end");
            let mut next = take_next_restore(&restoring).expect("a restore follows");
            assert!(!says_remembered(&restoring.state()), "{case}: while it runs itself: {}", restoring.state());
            restoring.succeed(&mut next).expect("the restore ends");
            assert!(!says_remembered(&read_as_agent(&restoring, "packages.restore")), "{case}: afterwards");
        }
    }
}
