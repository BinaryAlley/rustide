//! Integration tests for the restore that follows an added project (specs/shell/new-project.md, NEWPROJ-062, NEWPROJ-067 and NEWPROJ-073).

use std::{cell::RefCell, fs, rc::Rc};

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandOrigin, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, RESTORE_PACKAGES, RUN_PROGRAMS, fixtures::switch_agent_permissions_on};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::new_project_shell::{AGENT, NewProjectShell, WITH_LIBRARY, succeeded};

/// The path of the project that the tests add.
const LIBRARY: &str = "Library/Library.csproj";

/// The state with the last additions.
const ADDITIONS: &str = "new-project.additions";

/// The field with the reason why the packages were not restored.
const REFUSAL: &str = "restoreRefusal";

/// What an agent needs to have the packages restored.
const NEEDS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// For whom the packages were restored, each time, with whether the solution file had the project by then.
type Restores = Rc<RefCell<Vec<(CommandOrigin, bool)>>>;

/// Sets up the shell with a feature that restores packages, which answers with `answer`.
///
/// # Errors
///
/// Returns why that did not work.
fn shell_with_restores(answer: Result<(), String>) -> Result<(NewProjectShell, Restores), String> {
    let shell = NewProjectShell::new()?;
    let restores = Restores::default();
    let (noted, path) = (Rc::clone(&restores), shell.files.solution_path());
    let restore = Rc::new(move |_: &CommandArguments, app: &mut App| {
        let has_project = fs::read_to_string(&path).is_ok_and(|text| text == WITH_LIBRARY);
        noted.borrow_mut().push((CommandDispatcher::origin(app), has_project));
        answer.clone()
    });
    let command = Command::new(RESTORE_PACKAGES, "Restore NuGet Packages").with_agent_access(NEEDS);
    shell.context.update(|app| CommandDispatcher::register(app, command, Some(restore))).map_err(|error| error.to_string())?;
    Ok((shell, restores))
}

/// Covers NEWPROJ-062 and NEWPROJ-067: after a person's addition the packages are restored once, for the person, and the status bar goes on saying that the
/// project was added.
#[test]
fn add_existing_project_when_a_person_does_it_should_restore_the_packages_once() {
    // Arrange
    let (shell, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");

    // Act
    shell.start_adding(false, LIBRARY);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(*restores.borrow(), [(CommandOrigin::User, true)]);
    assert_eq!((shell.last_addition("result"), shell.last_addition(REFUSAL)), (succeeded(), Value::Null));
    assert_eq!(shell.status(), "Library was added to the solution.");
    assert_eq!(shell.last_addition("message"), json!(shell.status()));
}

/// Covers NEWPROJ-062: a restore that is refused is no failure of the addition. The state and the status bar say why nothing was restored.
#[test]
fn add_existing_project_when_the_restore_is_refused_should_succeed_and_say_why() {
    // Arrange
    let reason = "Restoring packages is switched off.";
    let (shell, _) = shell_with_restores(Err(reason.to_owned())).expect("the shell can be set up");

    // Act
    shell.start_adding(false, LIBRARY);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((shell.last_addition("result"), shell.last_addition(REFUSAL)), (succeeded(), json!(reason)));
    assert_eq!(shell.projects(), ["App", "Library"]);
    let status = shell.status();
    assert!(status.starts_with("Library was added to the solution.") && status.ends_with(reason), "{status}");
    assert_eq!(shell.last_addition("message"), json!(status));
}

/// Covers NEWPROJ-062: an agent's addition restores for the agent, which is refused without Run Programs. The project is there all the same, and the status bar
/// of the user says nothing of the refusal.
#[test]
fn add_existing_project_when_an_agent_does_it_should_restore_only_with_run_programs() {
    for is_permitted in [true, false] {
        // Arrange
        let (shell, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");
        if is_permitted {
            shell.context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));
        }

        // Act
        shell.start_adding(true, LIBRARY);
        shell.context.run_until_parked();

        // Assert
        assert_eq!((shell.last_addition("result"), shell.projects().len()), (succeeded(), 2), "permitted: {is_permitted}");
        assert_eq!(*restores.borrow(), if is_permitted { vec![(AGENT, true)] } else { Vec::new() });
        let refusal = shell.state_for_an_agent(ADDITIONS).pointer("/additions/0/restoreRefusal").map(Value::to_string);
        assert_eq!(refusal.as_ref().is_some_and(|text| text.contains(RUN_PROGRAMS.name)), !is_permitted, "{refusal:?}");
        assert_eq!(shell.status(), "Library was added to the solution.", "permitted: {is_permitted}");
    }
}

/// Covers NEWPROJ-073: an agent reads that the packages of a project outside its folders were not restored, but not the reason, which can name something there.
#[test]
fn additions_when_the_restore_after_one_outside_is_refused_should_not_tell_an_agent_the_reason() {
    // Arrange
    let (shell, _) = shell_with_restores(Err("Zanzibar is in use.".to_owned())).expect("the shell can be set up");
    let path = shell.files.path("Outside/Shared/Shared.csproj");

    // Act
    shell.start_adding(false, &path.to_string_lossy());
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.last_addition(REFUSAL), json!("Zanzibar is in use."));
    assert!(shell.status().contains("Shared") && shell.status().contains("Zanzibar"), "a person reads it: {}", shell.status());
    let told = shell.state_for_an_agent(ADDITIONS);
    assert_eq!(told.pointer("/additions/0/restoreRefusal"), Some(&json!("The packages were not restored.")), "{told}");
    for state in [ADDITIONS, "shell.status-bar"] {
        let text = shell.state_for_an_agent(state).to_string();
        assert!(!text.contains("Zanzibar") && !text.contains("Shared"), "{state}: {text}");
    }
}

/// Covers NEWPROJ-062: what was not added needs no restore.
#[test]
fn add_existing_project_when_it_fails_should_restore_nothing() {
    // Arrange
    let (shell, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");

    // Act
    shell.start_adding(false, "App/App.csproj");
    shell.context.run_until_parked();

    // Assert
    assert_eq!((shell.last_addition("result"), shell.last_addition(REFUSAL)), (json!("failed"), Value::Null));
    assert!(restores.borrow().is_empty(), "packages were restored although nothing was added");
}

/// Covers NEWPROJ-062 and NEWPROJ-075: when another solution is opened at any moment of an addition, nothing is restored in that one because of it.
#[test]
fn add_existing_project_when_another_solution_is_opened_meanwhile_should_restore_nothing_in_it() {
    let (mut has_ended_before, mut steps) = (false, 0);
    while !has_ended_before {
        // Arrange
        let (shell, restores) = shell_with_restores(Ok(())).expect("the shell can be set up");
        let mut other = SolutionOnDisk::new();
        other.add_project("Other", &[]);
        shell.start_adding(false, LIBRARY);
        has_ended_before = !shell.take_steps(steps);
        let restored_before = restores.borrow().len();

        // Act
        shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(other.load(), context)));
        shell.context.run_until_parked();

        // Assert
        assert_eq!(restores.borrow().len(), restored_before, "after {steps} steps");
        steps += 1;
    }
    assert!(steps > 1, "the addition takes more than one step");
}
