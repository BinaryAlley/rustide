//! Behavior tests for what restoring the packages makes of a project that comes into the open solution before, while or after a restore runs
//! (specs/packages/restore-on-open.md, NEWPROJ-062), and of a restore that a person has started while Rustide still looked at the files.

use std::{fs, io};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{
    BuildOutcome, EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluatedNotification, RequestId, RestoreChoice,
};
use rustide_user_interface::{CommandDispatcher, LanguageHost, restore_packages};
use rustide_workspace::{SolutionFile, fixtures::FakeHostProcess};
use serde_json::json;

use crate::{
    build_shell::BUILD_SOLUTION,
    restoring_shell::{RESTORE, RestoringShell},
};

/// The project that the tests add to the solution.
const ADDED: &str = "Shop.Added";

/// Adds the project [`ADDED`] to the open solution and to its file, as the feature that adds projects does, without asking for its packages.
fn add_project(restoring: &RestoringShell) -> Result<(), String> {
    let project = restoring.project_path(ADDED);
    fs::create_dir_all(project.parent().unwrap_or(&project)).map_err(|error| error.to_string())?;
    fs::write(&project, "<Project />").map_err(|error| error.to_string())?;
    let path = restoring.shell.path_of("Shop.slnx");
    let before = fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let text = before.replace("</Solution>", &format!("<Project Path=\"{ADDED}/{ADDED}.csproj\" /></Solution>"));
    fs::write(&path, &text).map_err(|error| error.to_string())?;
    let changed = SolutionFile::parse(&path, &text).map_err(|error| error.to_string())?;
    restoring.shell.context.update(|app| restoring.shell.solution.update(app, |service, context| service.take_changed_solution(changed, context)));
    restoring.shell.context.run_until_parked();
    Ok(())
}

/// Asks for the packages, as the features do that change which ones the solution needs (RESTORE-045).
fn ask_for_packages(restoring: &RestoringShell) -> Result<(), String> {
    let asked = restoring.shell.context.update(restore_packages);
    restoring.shell.context.run_until_parked();
    asked
}

/// Returns the language host, which is asked for the project [`ADDED`], and the identifier of that request.
fn host_asked_for_the_project(restoring: &RestoringShell) -> Option<(FakeHostProcess, RequestId)> {
    let mut host = restoring.languages.next_start()?;
    host.send_ready().ok()?;
    let message = host.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)))?;
    if let MessageToHost::EvaluateProjectsRequest(request) = message { Some((host, request.request_id)) } else { None }
}

/// Answers the request `request_id` of `host` with what is in the project [`ADDED`], and waits until Rustide knows it.
fn answer(restoring: &RestoringShell, host: &mut FakeHostProcess, request_id: RequestId) -> io::Result<()> {
    let project_path = restoring.project_path(ADDED).to_string_lossy().into_owned();
    let notification = ProjectEvaluatedNotification { request_id, project_path, outcome: restoring.evaluation(ADDED) };
    host.send(&MessageFromHost::ProjectEvaluatedNotification(notification))?;
    let response = EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::EvaluateProjectsResponse(response))?;
    let is_known = restoring.shell.wait_until_shown(|shell| shell.context.read(|app| !shell.solution.read(app).is_reading_projects()));
    if is_known { Ok(()) } else { Err(io::Error::other("the project was not taken in")) }
}

/// Lets everything settle, and returns how often `host` was asked to load the solution for the language services so far.
fn count_loads(restoring: &RestoringShell, host: &mut FakeHostProcess) -> Option<usize> {
    restoring.shell.settle();
    let client = restoring.shell.context.read(LanguageHost::client)?;
    host.told_changes(&client)?;
    Some(host.received().iter().filter(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).count())
}

/// Covers RESTORE-012 and NEWPROJ-062: a project is added, its packages come, and only then does the language host say what is in it. The language services
/// have to load the solution once more, since they loaded it for the addition while the packages were missing.
#[test]
fn restore_when_an_added_project_is_read_after_it_should_load_the_language_services_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    restoring.shell.settle();
    add_project(&restoring).expect("the project can be added");
    ask_for_packages(&restoring).expect("nothing keeps the packages from being restored");
    let mut restore = restoring.take_restore().expect("the packages are restored");
    let (mut host, request_id) = host_asked_for_the_project(&restoring).expect("the project is read");
    restoring.write_results(ADDED).expect("the files can be written");
    restoring.end(&mut restore, BuildOutcome::Succeeded).expect("the restore ends");
    let before = count_loads(&restoring, &mut host);

    // Act
    answer(&restoring, &mut host, request_id).expect("the project is taken in");

    // Assert
    let after = count_loads(&restoring, &mut host);
    assert!(after > Some(1), "the packages came, and the language services were asked to load the solution {before:?} and then {after:?} times in all");
}

/// Covers RESTORE-012 and NEWPROJ-062: the packages of an added project are there already, and the project is read while the restore still runs. The restore
/// changed nothing, so nothing is loaded again after it, which in a large solution would read every project once more.
#[test]
fn restore_when_an_added_project_is_read_meanwhile_and_nothing_came_should_not_load_again() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    restoring.shell.settle();
    restoring.write_results(ADDED).expect("the files can be written");
    add_project(&restoring).expect("the project can be added");
    ask_for_packages(&restoring).expect("nothing keeps the packages from being restored");
    let mut restore = restoring.take_restore().expect("the packages are restored");
    let (mut host, request_id) = host_asked_for_the_project(&restoring).expect("the project is read");
    answer(&restoring, &mut host, request_id).expect("the project is taken in");

    // Act
    restoring.end(&mut restore, BuildOutcome::Succeeded).expect("the restore ends");

    // Assert
    assert_eq!(count_loads(&restoring, &mut host), Some(1), "only the addition itself has the solution loaded");
}

/// Covers RESTORE-020 and NEWPROJ-062: a project is added while the packages are restored, and that restore does not know it. A build that waits for the
/// restore has to restore once more, since that is not for nothing.
#[test]
fn build_solution_when_a_project_was_added_during_the_restore_should_restore_its_packages() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    add_project(&restoring).expect("the project can be added");
    drop(ask_for_packages(&restoring));
    let started = restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    restoring.shell.context.run_until_parked();
    let next = restoring.shell.take_started_build().expect("something starts after the restore").request.restore;
    assert!(!matches!(started, CommandOutcome::Failed { .. }), "{started:?}");
    assert_ne!(next, RestoreChoice::LeaveOut, "the build goes without the packages of the added project");
}

/// Covers RESTORE-014: a restore fails that a person has started while Rustide still looked whether packages are missing. Nothing is tried again by itself,
/// whichever step Rustide was at.
#[test]
fn restore_command_when_rustide_still_looks_and_it_fails_should_not_try_again() {
    let mut step_count = 0;
    loop {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
        restoring.start_opening().expect("the solution file can be read");
        restoring.evaluate("Shop.Web");
        restoring.finish_load();
        let has_more = (0..step_count).all(|_| restoring.shell.context.executor().tick());
        let run = |app: &mut _| CommandDispatcher::run(CommandId::new(RESTORE), &CommandArguments::default(), app);
        let outcome = restoring.shell.context.update(run);
        let mut restore = restoring.take_restore().expect("the packages are restored");

        // Act
        restore.send_response(BuildOutcome::Failed, [0; 4]).expect("the restore can end");

        // Assert
        let is_quiet = restoring.starts_nothing();
        assert!(is_quiet, "after {step_count} steps, {outcome:?}: it was tried again by itself: {}", restoring.state());
        assert_eq!(restoring.state()["result"], json!("failed"), "after {step_count} steps");
        if !has_more {
            break;
        }
        step_count += 1;
    }
}
