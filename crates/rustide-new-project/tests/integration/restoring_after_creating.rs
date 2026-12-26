//! Integration tests for the restore that follows a created project (specs/shell/new-project.md, NEWPROJ-062, NEWPROJ-075 and NEWPROJ-099).

use std::{cell::RefCell, fs, rc::Rc, thread, time::Duration};

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandOrigin, PermissionNeed};
use rustide_host_protocol::CreateProjectOutcome;
use rustide_user_interface::{CommandDispatcher, RESTORE_PACKAGES, RUN_PROGRAMS, StateRegistry, fixtures::switch_agent_permissions_on};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, CREATIONS, CreationShell, last_of},
    new_project_shell::{AGENT, succeeded},
};

/// The field with the reason why the packages were not restored.
const REFUSAL: &str = "restoreRefusal";

/// A word in the reason of a refusal that an agent may not read of a project outside of its folders.
const SECRET: &str = "Zanzibar";

/// The most steps that a test lets a creation take.
const STEP_LIMIT: usize = 500;

/// What an agent needs to have the packages restored.
const NEEDS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// For whom the packages were restored, each time, with whether the open solution and its file had the project by then.
type Restores = Rc<RefCell<Vec<(CommandOrigin, bool)>>>;

/// Sets up the shell with a feature that restores packages, which answers with `answer`.
///
/// # Errors
///
/// Returns why that did not work.
fn shell_with_restores(answer: Result<(), String>) -> Result<(CreationShell, Restores), String> {
    let creation = CreationShell::new()?;
    let restores = Restores::default();
    let (noted, path, solution) = (Rc::clone(&restores), creation.shell.files.solution_path(), creation.shell.solution.clone());
    let restore = Rc::new(move |_: &CommandArguments, app: &mut App| {
        let is_in_the_file = fs::read_to_string(&path).is_ok_and(|text| text.contains("Gate.csproj"));
        let is_open =
            solution.read(app).session().is_some_and(|session| session.solution().project_paths().iter().any(|project| project.ends_with("Gate.csproj")));
        noted.borrow_mut().push((CommandDispatcher::origin(app), is_in_the_file && is_open));
        answer.clone()
    });
    let command = Command::new(RESTORE_PACKAGES, "Restore NuGet Packages").with_agent_access(NEEDS);
    creation.shell.context.update(|app| CommandDispatcher::register(app, command, Some(restore))).map_err(|error| error.to_string())?;
    Ok((creation, restores))
}

/// Creates `Gate` in `creation`, in a new solution or in the open one, and returns the creation at its end.
///
/// # Errors
///
/// Returns why the host was not asked to create.
fn create_gate(creation: &CreationShell, is_an_agents: bool, is_new_solution: bool) -> Result<Value, String> {
    creation.begin_gate(is_an_agents, is_new_solution)?;
    creation.creating_host()?.create();
    Ok(creation.ended())
}

/// Returns the states that tell an agent [`SECRET`].
fn telling_states(creation: &CreationShell) -> Vec<&'static str> {
    let states = creation.shell.context.read(StateRegistry::states);
    states.into_iter().map(|(id, _)| id).filter(|id| creation.shell.state_for_an_agent(id).to_string().contains(SECRET)).collect()
}
/// Covers NEWPROJ-062: after a person's creation in the open solution the packages are restored once, for the person, when the solution has the project.
/// Nothing says that the next build does it.
#[test]
fn add_new_project_when_a_person_does_it_should_restore_the_packages_once() {
    // Arrange
    let (creation, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");

    // Act
    let ended = create_gate(&creation, false, false).expect("the host is asked to create");

    // Assert
    assert_eq!(*restores.borrow(), [(CommandOrigin::User, true)], "{ended}");
    assert_eq!((&ended["result"], ended.get(REFUSAL)), (&succeeded(), None), "{ended}");
    assert_eq!(ended["message"], json!(creation.shell.status()));
    assert!(!creation.shell.status().contains("restore"), "{}", creation.shell.status());
}

/// Covers NEWPROJ-062: a restore that is refused is no failure of the creation. The state says why nothing was restored, and the status bar says it too, and
/// that the next build can fail without the packages.
#[test]
fn add_new_project_when_the_restore_is_refused_should_succeed_and_say_why() {
    // Arrange
    let reason = "Restoring packages is switched off.";
    let (creation, _) = shell_with_restores(Err(reason.to_owned())).expect("the shell can be set up");

    // Act
    let ended = create_gate(&creation, false, false).expect("the host is asked to create");

    // Assert
    assert_eq!((&ended["result"], &ended[REFUSAL]), (&succeeded(), &json!(reason)), "{ended}");
    assert_eq!(creation.shell.projects().len(), 2);
    let status = creation.shell.status();
    assert!(status.contains("Gate") && status.contains("build") && status.contains(reason), "{status}");
    assert_eq!(ended["message"], json!(status));
}

/// Covers NEWPROJ-062: an agent's creation restores for the agent, which is refused without Run Programs. The project is there all the same, the agent reads
/// what it lacks, and the status bar of the user says nothing of it.
#[test]
fn add_new_project_when_an_agent_does_it_should_restore_only_with_run_programs() {
    for is_permitted in [true, false] {
        // Arrange
        let (creation, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");
        if is_permitted {
            creation.shell.context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
        }

        // Act
        let ended = create_gate(&creation, true, false).expect("the host is asked to create");

        // Assert
        assert_eq!((&ended["result"], creation.shell.projects().len()), (&succeeded(), 2), "permitted: {is_permitted}: {ended}");
        assert_eq!(*restores.borrow(), if is_permitted { vec![(AGENT, true)] } else { Vec::new() }, "permitted: {is_permitted}");
        let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));
        let is_told = told.get(REFUSAL).is_some_and(|refusal| refusal.to_string().contains(RUN_PROGRAMS.name));
        assert_eq!((is_told, told.get(REFUSAL).is_some()), (!is_permitted, !is_permitted), "permitted: {is_permitted}: {told}");
        let status = creation.shell.status();
        assert!(!status.contains(RUN_PROGRAMS.name) && !status.contains("restore"), "permitted: {is_permitted}: {status}");
    }
}

/// Covers NEWPROJ-062 and NEWPROJ-099: an agent reads that the packages of a project outside its folders were not restored, but neither the reason nor the
/// name.
#[test]
fn creations_when_the_restore_after_one_outside_is_refused_should_not_tell_an_agent_the_reason() {
    // Arrange
    let (creation, _) = shell_with_restores(Err(format!("{SECRET} is in use."))).expect("the shell can be set up");
    let location = creation.path("Outside");

    // Act
    creation.begin(false, ADD_NEW, &[("kind", "console"), ("name", "Gate"), ("location", &location)]).expect("the creation starts");
    creation.creating_host().expect("the host is asked to create").create();
    let ended = creation.ended();

    // Assert
    assert_eq!((&ended["result"], &ended[REFUSAL]), (&succeeded(), &json!(format!("{SECRET} is in use."))), "{ended}");
    assert!(creation.shell.status().contains(SECRET), "a person reads it: {}", creation.shell.status());
    let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));
    assert_eq!(told[REFUSAL], json!("The packages were not restored."), "{told}");
    assert!(!told.to_string().contains("Gate"), "{told}");
    assert_eq!(telling_states(&creation), Vec::<&str>::new(), "no state tells an agent the reason");
}

/// Covers NEWPROJ-062 and NEWPROJ-099: a person's creation inside the agent's folders. The agent reads the project and that its packages were not restored, but
/// in no state the reason, which can name any open document. The person reads the reason.
#[test]
fn creations_when_the_restore_after_a_persons_one_inside_is_refused_should_not_tell_an_agent_the_reason() {
    // Arrange
    let (creation, _) = shell_with_restores(Err(format!("{SECRET} is in use."))).expect("the shell can be set up");

    // Act
    let ended = create_gate(&creation, false, false).expect("the host is asked to create");

    // Assert
    assert_eq!((&ended["result"], &ended[REFUSAL]), (&succeeded(), &json!(format!("{SECRET} is in use."))), "{ended}");
    assert!(creation.shell.status().contains(SECRET), "a person reads it: {}", creation.shell.status());
    let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));
    assert_eq!((&told["name"], &told[REFUSAL]), (&json!("Gate"), &json!("The packages were not restored.")), "{told}");
    assert_eq!(telling_states(&creation), Vec::<&str>::new(), "no state tells an agent the reason");
}
/// Covers NEWPROJ-062: what was not created needs no restore.
#[test]
fn add_new_project_when_it_fails_should_restore_nothing() {
    // Arrange
    let (creation, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");
    creation.begin_gate(false, false).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");

    // Act
    host.plan_honestly();
    host.write();
    host.respond(CreateProjectOutcome::Failed { message: "the disk is full".to_owned() });
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!((&ended["result"], ended.get(REFUSAL)), (&json!("failed"), None), "{ended}");
    assert!(restores.borrow().is_empty(), "packages were restored although nothing was created");
}

/// Covers NEWPROJ-062: a new solution is restored by what restores after every opening (RESTORE-001). The creation makes no second call, whoever began it, so
/// that there is exactly one restore, and has no reason to tell.
#[test]
fn new_project_when_it_is_created_should_leave_the_restore_to_the_opening() {
    for is_an_agents in [false, true] {
        // Arrange
        let (creation, restores) = shell_with_restores(Err(format!("{SECRET} is in use."))).expect("the shell can be set up");
        creation.shell.context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));

        // Act
        let ended = create_gate(&creation, is_an_agents, true).expect("the host is asked to create");

        // Assert
        assert_eq!((&ended["result"], ended.get(REFUSAL)), (&succeeded(), None), "an agent's: {is_an_agents}: {ended}");
        assert_eq!(creation.shell.projects(), ["Gate"], "an agent's: {is_an_agents}");
        assert_eq!(*restores.borrow(), [], "an agent's: {is_an_agents}: the opening restores already");
        assert!(!ended["message"].as_str().unwrap_or_default().contains("restore"), "an agent's: {is_an_agents}: {ended}");
    }
}

/// Covers NEWPROJ-062 and NEWPROJ-075: when another solution is opened at any moment after the host has created the project, nothing is restored in that one
/// because of it.
#[test]
fn add_new_project_when_another_solution_is_opened_meanwhile_should_restore_nothing_in_it() {
    let (mut has_ended_before, mut steps) = (false, 0);
    let mut has_restored = false;
    while !has_ended_before && steps < STEP_LIMIT {
        // Arrange
        let (creation, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");
        let mut other = SolutionOnDisk::new();
        other.add_project("Other", &[]);
        creation.begin_gate(false, false).expect("the creation starts");
        creation.creating_host().expect("the host is asked to create").create();
        for _ in 0..steps {
            if !creation.shell.take_steps(1) {
                // Nothing is ready, so the creation waits for the thread that reads what the host says, or for a timer.
                thread::park_timeout(Duration::from_millis(5));
                creation.shell.context.executor().advance_clock(Duration::from_millis(5));
            }
        }
        has_ended_before = creation.last("result") != "running";
        let restored_before = restores.borrow().len();
        has_restored |= restored_before > 0;

        // Act
        creation.shell.context.update(|app| creation.shell.solution.update(app, |service, context| service.open_load(other.load(), context)));
        creation.settle();

        // Assert
        assert_eq!(restores.borrow().len(), restored_before, "after {steps} steps");
        steps += 1;
    }
    assert!(has_ended_before && has_restored, "a creation that nobody disturbs comes to its end and restores: {steps} steps, restored: {has_restored}");
}
