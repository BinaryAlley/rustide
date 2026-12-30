//! Hostile-input tests for restoring packages with an agent at work (RESTORE-048 to RESTORE-050 and RESTORE-052 in specs/packages/restore-on-open.md). A
//! project file that an agent has written may name packages, and restoring runs targets of packages and of the project, so every way to a restore is tried: by
//! itself, by a build, by the command and by the one call of features.

use std::{collections::BTreeSet, fs};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{BuildOutcome, RestoreChoice};
use rustide_user_interface::{
    CommandDispatcher, Evaluations, OPEN_SOLUTIONS, RUN_PROGRAMS, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    restore_packages,
};
use rustide_workspace::{AgentChange, EvaluationWork};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    build_shell::BUILD_SOLUTION,
    restoring_shell::{RESTORE, RestoringShell},
};

/// The beginning of what the status bar says while Rustide waits for a person (MCPOPTIONS-065).
pub(crate) const WAITING: &str = "Rustide has not read the projects again";

/// What the user is told to have done when MCP itself was switched off (MCPOPTIONS-043).
pub(crate) const MCP_IS_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// An agent that has said nothing about its folders.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Something of NuGet that nobody may read of a project in a closed folder.
const SECRET: &str = "secret7413";

/// A project in the folder `.rt` beside the solution, which is closed to agents. Its name is `Hidden`.
const CLOSED_PROJECT: &str = ".rt/Hidden";

/// A way to ask for a restore: it returns why it was refused, if it was.
type Request = fn(&mut App) -> Result<(), String>;

/// Every way in which an agent can ask for a restore, with its name.
const REQUESTS: [(&str, Request); 3] =
    [("the command", |app| run_command(app, RESTORE)), ("the call of features", restore_packages), ("a build", |app| run_command(app, BUILD_SOLUTION))];

/// Runs the command `id` for whoever is behind what runs right now.
///
/// # Errors
///
/// Returns why it was refused.
pub(crate) fn run_command(app: &mut App, id: &'static str) -> Result<(), String> {
    match CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app) {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err("the command is unknown".to_owned()),
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
    }
}

/// Switches MCP on, and of the permissions of agents only those called `names`, as the user does in the options window.
pub(crate) fn allow(restoring: &RestoringShell, names: &[&'static str]) {
    restoring.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name, RUN_PROGRAMS.name]);
        switch_agent_permissions_on(app, names);
    });
}

/// Runs `work` for an agent that has the permissions called `names`, which stay on for what is left for later, and lets what it started settle.
pub(crate) fn run_as_agent<T>(restoring: &RestoringShell, names: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
    allow(restoring, names);
    let names_on: BTreeSet<&'static str> = names.iter().copied().collect();
    let result = restoring.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, AGENT, names_on, work));
    restoring.shell.context.run_until_parked();
    result
}

/// Has an agent write the project `Shop.Web`.
pub(crate) fn write_as_agent(restoring: &RestoringShell) {
    let written = AgentChange::of_files([restoring.project_path("Shop.Web")]);
    restoring.shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| drop(Evaluations::note_writing(agent_app, written))));
    restoring.shell.context.run_until_parked();
}

/// Opens the solution, whose packages are missing and of which an agent writes the project `Shop.Web` before its tree is complete.
///
/// # Errors
///
/// Returns why it does not open, or that it was restored all the same.
pub(crate) fn open_with_a_project_of_an_agent() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    restoring.start_opening()?;
    restoring.evaluate("Shop.Web");
    write_as_agent(&restoring);
    restoring.finish_load();
    if restoring.starts_nothing() { Ok(restoring) } else { Err("it was restored without a person".to_owned()) }
}

/// Returns whether what an agent wrote still waits for a person.
pub(crate) fn is_waiting(restoring: &RestoringShell) -> bool {
    restoring.shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err())
}

/// Returns everything that is told about the newest build: its state, the output and the status bar.
fn told(restoring: &RestoringShell) -> String {
    format!("{} {:?} {}", restoring.shell.current(), restoring.shell.lines(), restoring.shell.status_bar())
}

/// Returns the state `id` as an agent without any permission reads it.
pub(crate) fn read_as_agent(restoring: &RestoringShell, id: &str) -> Value {
    run_as_agent(restoring, &[], |app| StateRegistry::read(app, id)).unwrap_or_default()
}

/// Covers RESTORE-048: what an agent has written needs Open Solutions beside Run Programs, whichever way it takes, and the refusal names what is missing and no
/// other permission.
#[test]
fn restore_when_an_agent_wrote_a_project_and_lacks_one_permission_should_name_that_one() {
    for (way, request) in REQUESTS {
        for (given, missing) in [(RUN_PROGRAMS.name, OPEN_SOLUTIONS.name), (OPEN_SOLUTIONS.name, RUN_PROGRAMS.name)] {
            // Arrange
            let restoring = open_with_a_project_of_an_agent().expect("the solution opens");

            // Act
            let refusal = run_as_agent(&restoring, &[given], request);

            // Assert
            let has_waited = restoring.starts_nothing();
            let message = refusal.err().unwrap_or_else(|| told(&restoring));
            assert!(has_waited, "{way} with {given} started something");
            assert!(message.contains("This did not run.") && message.contains(missing) && !message.contains(given), "{way} with {given}: {message}");
            assert!(is_waiting(&restoring), "{way} with {given} counts as a person who goes on");
        }
    }
}

/// Covers RESTORE-048 and MCPOPTIONS-043: with two permissions missing, the refusal names both.
#[test]
fn restore_when_an_agent_wrote_a_project_and_lacks_both_permissions_should_name_both() {
    for (way, request) in REQUESTS {
        // Arrange
        let restoring = open_with_a_project_of_an_agent().expect("the solution opens");

        // Act
        let refusal = run_as_agent(&restoring, &[], request);

        // Assert
        let message = refusal.expect_err("an agent without permissions restores nothing");
        assert!(restoring.starts_nothing(), "{way} started something");
        assert!([RUN_PROGRAMS.name, OPEN_SOLUTIONS.name].iter().all(|name| message.contains(name)), "{way} does not name both: {message}");
    }
}

/// Covers RESTORE-048: an agent with both permissions restores and builds, but is no person who goes on. What waits goes on waiting.
#[test]
fn restore_when_an_agent_has_both_permissions_should_not_end_the_waiting() {
    for (way, request) in REQUESTS {
        // Arrange
        let restoring = open_with_a_project_of_an_agent().expect("the solution opens");

        // Act
        let asked = run_as_agent(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name], request);

        // Assert
        assert_eq!(asked, Ok(()), "{way}");
        let mut started = restoring.shell.take_started_build().expect("the process starts");
        assert_ne!(started.request.restore, RestoreChoice::LeaveOut, "{way}");
        restoring.write_all_results().expect("the files can be written");
        started.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        assert!(restoring.shell.wait_until_shown(|shell| !restoring.is_restoring() && shell.state("build.status")["isRunning"] == json!(false)), "{way}");
        assert!(restoring.starts_nothing(), "{way}: something was started once more");
        assert!(is_waiting(&restoring), "{way} counts as a person who goes on");
    }
}

/// Has an agent with Run Programs build while packages are restored, makes `change`, and ends the restore.
///
/// # Errors
///
/// Returns what did not happen, or why the agent could not ask for the build.
fn end_restore_before_the_build_of_an_agent(change: impl FnOnce(&RestoringShell)) -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    let mut restore = restoring.open_and_restore()?;
    run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, BUILD_SOLUTION))?;
    change(&restoring);
    restoring.succeed(&mut restore)?;
    Ok(restoring)
}

/// Checks that the build that waited in `restoring` has ended as failed without having started, with `expected` in what is told about it.
fn assert_build_is_refused(restoring: &RestoringShell, expected: &str) {
    assert!(restoring.starts_nothing(), "the build was started");
    assert_eq!(restoring.shell.wait_for_end(), "failed");
    let told = told(restoring);
    assert!(told.contains("This did not run.") && told.contains(expected), "{told}");
}

/// Covers RESTORE-049, MCPOPTIONS-041 and MCPOPTIONS-066: an agent's build that waits for a restore is asked again when its turn comes.
#[test]
fn build_solution_when_run_programs_is_off_after_the_restore_should_end_the_build_of_an_agent() {
    // Act
    let restoring = end_restore_before_the_build_of_an_agent(|waiting| allow(waiting, &[])).expect("the build waits for the restore");

    // Assert
    assert_build_is_refused(&restoring, RUN_PROGRAMS.name);
}

/// Covers RESTORE-049 and MCPOPTIONS-043: when MCP itself was switched off, that is what is said.
#[test]
fn build_solution_when_mcp_is_off_after_the_restore_should_end_the_build_of_an_agent() {
    // Act
    let switch_off = |waiting: &RestoringShell| waiting.shell.context.update(|app| switch_mcp(app, false));
    let restoring = end_restore_before_the_build_of_an_agent(switch_off).expect("the build waits for the restore");

    // Assert
    assert_build_is_refused(&restoring, MCP_IS_OFF);
}

/// Covers RESTORE-049 and MCPOPTIONS-061: what an agent writes meanwhile makes the build need Open Solutions too.
#[test]
fn build_solution_when_an_agent_has_written_before_the_restore_ends_should_end_the_build_of_an_agent() {
    // Act
    let restoring = end_restore_before_the_build_of_an_agent(write_as_agent).expect("the build waits for the restore");

    // Assert
    assert_build_is_refused(&restoring, OPEN_SOLUTIONS.name);
}

/// Covers RESTORE-049: with Open Solutions an agent's build goes on after a restore, although an agent has written meanwhile.
#[test]
fn build_solution_when_an_agent_may_still_build_after_the_restore_should_start() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    let asked = run_as_agent(&restoring, &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name], |app| run_command(app, BUILD_SOLUTION));

    // Act
    write_as_agent(&restoring);
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    assert_eq!(asked, Ok(()));
    assert!(restoring.shell.take_started_build().is_ok(), "the build did not start: {}", told(&restoring));
    assert!(is_waiting(&restoring), "the agent's build counts as a person who goes on");
}

/// Covers RESTORE-049 and MCPOPTIONS-041: a restore that runs already goes on when the permission is switched off, and what it brought is used.
#[test]
fn restore_when_run_programs_is_switched_off_while_it_runs_should_go_on() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    assert!(restoring.starts_nothing(), "something was restored for nothing");
    fs::remove_file(restoring.package_file()).expect("the package can be removed");
    let asked = run_as_agent(&restoring, &[RUN_PROGRAMS.name], |app| run_command(app, RESTORE));
    let mut restore = restoring.take_restore().expect("the packages are restored");

    // Act
    allow(&restoring, &[]);

    // Assert
    assert_eq!(asked, Ok(()));
    restoring.shell.settle();
    assert!(restoring.is_restoring(), "the restore was stopped");
    restoring.succeed(&mut restore).expect("the restore ends");
    assert_eq!(restoring.state()["result"], json!("succeeded"));
    assert!(restoring.languages.next_start().is_some(), "the language services were not loaded again");
}

/// Covers RESTORE-049 and MCPOPTIONS-065: what an agent writes while a restore runs keeps the language services from loading until a person goes on.
#[test]
fn restore_when_an_agent_writes_while_it_runs_should_load_nothing_until_a_person_goes_on() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");

    // Act
    write_as_agent(&restoring);
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    restoring.shell.settle();
    assert_eq!(restoring.state()["result"], json!("succeeded"));
    assert!(restoring.languages.try_next_start().is_none(), "the language services loaded what an agent wrote");
    let mut build = restoring.shell.start_build().expect("a person can build");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    assert_eq!(restoring.shell.wait_for_end(), "succeeded");
    assert!(restoring.languages.next_start().is_some(), "the language services were not loaded after the build of a person");
}

/// Covers RESTORE-049: the last moment before a restore counts, not the one when the tree was complete.
#[test]
fn open_solution_when_an_agent_writes_right_before_the_restore_should_wait_for_a_person() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.shell.open_changed_document("Customer.cs");
    restoring.shell.set_loading(true);
    restoring.open().expect("the solution loads");
    let has_waited = restoring.starts_nothing();

    // Act
    write_as_agent(&restoring);
    restoring.shell.set_loading(false);

    // Assert
    assert!(has_waited, "the restore did not wait for the document");
    assert!(restoring.starts_nothing(), "it was restored without a person");
    assert!(restoring.shell.status_bar().starts_with(WAITING), "the status bar says: {}", restoring.shell.status_bar());
}

/// Covers RESTORE-043 and RESTORE-048: a person's build ends the waiting. When it restores, that is all; when it does not, the restore follows it.
#[test]
fn build_solution_when_a_person_goes_on_should_restore_once() {
    for (restores_before_build, expected) in [(true, RestoreChoice::Run), (false, RestoreChoice::LeaveOut)] {
        // Arrange
        let restoring = open_with_a_project_of_an_agent().expect("the solution opens");
        restoring.choose("packages.restore-before-build", restores_before_build);

        // Act
        let mut build = restoring.shell.start_build().expect("a person can build");

        // Assert
        assert_eq!(build.request.restore, expected);
        if restores_before_build {
            restoring.write_all_results().expect("the files can be written");
        }
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        assert_eq!(restoring.shell.wait_for_end(), "succeeded");
        assert!(!is_waiting(&restoring), "a person's build does not count");
        if restores_before_build {
            assert!(restoring.starts_nothing(), "it was restored twice");
        } else {
            assert!(restoring.take_restore().is_ok(), "nothing was restored after the build");
        }
    }
}

/// Covers RESTORE-043 and RESTORE-049: a person's build has not shown them what an agent writes while it runs, so no restore follows by itself.
#[test]
fn build_solution_when_an_agent_writes_while_a_person_builds_should_restore_nothing_afterwards() {
    // Arrange
    let restoring = open_with_a_project_of_an_agent().expect("the solution opens");
    restoring.choose("packages.restore-before-build", false);
    let mut build = restoring.shell.start_build().expect("a person can build");

    // Act
    write_as_agent(&restoring);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert_eq!(restoring.shell.wait_for_end(), "succeeded");
    assert!(restoring.starts_nothing(), "what the agent wrote was restored by itself");
    assert!(is_waiting(&restoring), "what the agent wrote counts as seen");
}

/// Has an agent with Open Solutions open the solution, whose packages are missing, and makes `change` before the tree is complete.
///
/// # Errors
///
/// Returns why it does not open.
fn open_as_agent(change: impl FnOnce(&RestoringShell)) -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web"])?;
    allow(&restoring, &[OPEN_SOLUTIONS.name]);
    restoring.start_opening_for(AGENT, &[OPEN_SOLUTIONS.name])?;
    restoring.evaluate("Shop.Web");
    restoring.shell.context.run_until_parked();
    change(&restoring);
    restoring.finish_load();
    Ok(restoring)
}

/// Checks that nothing is restored by itself in `restoring`, which an agent has opened, and that a person can have it done.
fn assert_only_a_person_restores(restoring: &RestoringShell) {
    assert!(restoring.starts_nothing(), "it was restored for the agent");
    assert_eq!(restoring.state().get("isRunning"), Some(&json!(false)));
    assert_eq!(restoring.shell.run(RESTORE), CommandOutcome::Completed);
    assert!(restoring.take_restore().is_ok(), "nothing was restored for a person");
}

/// Covers RESTORE-041: opening is all that an agent needs a permission for.
#[test]
fn open_solution_when_an_agent_opens_it_should_restore_without_another_permission() {
    // Act
    let restoring = open_as_agent(|_| ()).expect("the solution opens");

    // Assert
    assert!(restoring.take_restore().is_ok(), "nothing was restored");
}

/// Covers RESTORE-050: the restore after an agent's opening is the agent's until it has started. A person can always have it done.
#[test]
fn open_solution_when_open_solutions_is_off_before_the_restore_of_an_agent_should_not_restore() {
    // Act
    let restoring = open_as_agent(|opened| allow(opened, &[])).expect("the solution opens");

    // Assert
    assert_only_a_person_restores(&restoring);
}

/// Covers RESTORE-050: the same when MCP itself was switched off.
#[test]
fn open_solution_when_mcp_is_off_before_the_restore_of_an_agent_should_not_restore() {
    // Act
    let restoring = open_as_agent(|opened| opened.shell.context.update(|app| switch_mcp(app, false))).expect("the solution opens");

    // Assert
    assert_only_a_person_restores(&restoring);
}

/// Covers RESTORE-050 and RESTORE-043: what an agent has written waits for a person, also with Open Solutions on.
#[test]
fn open_solution_when_an_agent_opened_and_wrote_it_should_not_restore() {
    // Act
    let restoring = open_as_agent(write_as_agent).expect("the solution opens");

    // Assert
    assert_only_a_person_restores(&restoring);
}
/// Covers RESTORE-052 and BUILDBASE-053: what NuGet says of a project outside the agent's folders is read as the messages of a build are.
#[test]
fn restore_state_when_a_project_is_outside_the_folders_of_an_agent_should_be_read_in_full() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let outside = TempDir::new().expect("a folder can be made").path().join("Tools").join("Tools.csproj");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    let mut error = restoring.package_error("Shop.Web", "Unable to find package Tiny");
    if let Some(diagnostic) = &mut error.diagnostic {
        diagnostic.file = Some(outside.to_string_lossy().into_owned());
    }

    // Act
    restore.send_outputs(0, vec![error]).expect("the engine reads");
    restoring.end(&mut restore, BuildOutcome::Failed).expect("the restore ends");

    // Assert
    assert!(restoring.shell.wait_until_shown(|shell| !shell.entries().is_empty()), "the error was never shown");
    for id in ["packages.restore", "shell.status-bar"] {
        let by_agent = read_as_agent(&restoring, id);
        assert_eq!(by_agent, restoring.shell.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default(), "{id}");
    }
    assert!(read_as_agent(&restoring, "packages.restore").to_string().contains("Tools.csproj"), "the state does not name the project");
    assert!(read_as_agent(&restoring, "error-list.entries").to_string().contains("Unable to find package Tiny"), "the Error List keeps the error back");
}

/// Has the restore of a project in a closed folder fail, and returns the state `id` as a person and as an agent read it.
///
/// # Errors
///
/// Returns what did not happen.
fn read_after_a_failure_in_a_closed_folder(id: &str) -> Result<[String; 2], String> {
    let restoring = RestoringShell::new(&["Shop.Web", CLOSED_PROJECT])?;
    let mut restore = restoring.open_and_restore()?;
    let error = restoring.package_error(CLOSED_PROJECT, SECRET);
    restore.send_outputs(0, vec![error]).map_err(|failure| failure.to_string())?;
    restoring.end(&mut restore, BuildOutcome::Failed)?;
    if !restoring.shell.wait_until_shown(|shell| !shell.entries().is_empty()) {
        return Err("the error was never shown".to_owned());
    }
    let by_person = restoring.shell.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default();
    Ok([by_person.to_string(), read_as_agent(&restoring, id).to_string()])
}

/// Covers RESTORE-052 and MCPOPTIONS-054: the Error List keeps words about a project in a closed folder from an agent.
#[test]
fn error_list_when_a_project_in_a_closed_folder_is_not_restored_should_be_withheld_from_an_agent() {
    // Act
    let [by_person, by_agent] = read_after_a_failure_in_a_closed_folder("error-list.entries").expect("the restore fails");

    // Assert
    assert!(by_person.contains(SECRET), "a person does not read it: {by_person}");
    assert!(!by_agent.contains(SECRET), "an agent reads it: {by_agent}");
}

/// Covers RESTORE-052 and MCPOPTIONS-054: so does the state of the restore.
#[test]
fn restore_state_when_a_project_in_a_closed_folder_is_not_restored_should_be_withheld_from_an_agent() {
    // Act
    let [by_person, by_agent] = read_after_a_failure_in_a_closed_folder("packages.restore").expect("the restore fails");

    // Assert
    assert!(by_person.contains(SECRET), "a person does not read it: {by_person}");
    assert!(!by_agent.contains(SECRET), "an agent reads it: {by_agent}");
}

/// Covers RESTORE-052 and MCPOPTIONS-054: so does the status bar, which names the project.
#[test]
fn status_bar_when_a_project_in_a_closed_folder_is_not_restored_should_be_withheld_from_an_agent() {
    // Act
    let [by_person, by_agent] = read_after_a_failure_in_a_closed_folder("shell.status-bar").expect("the restore fails");

    // Assert
    let sentence = "The packages of Hidden";
    assert!(by_person.contains(sentence), "a person does not read it: {by_person}");
    assert!(!by_agent.contains(sentence), "an agent reads it: {by_agent}");
}
