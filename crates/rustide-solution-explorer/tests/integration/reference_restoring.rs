//! Behavior tests for the restore that follows a change of the references between projects (REFS-011 in specs/solution-explorer/references.md, RESTORE-045 and
//! RESTORE-051 in specs/packages/restore-on-open.md).

use std::{cell::RefCell, fs, rc::Rc};

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, RESTORE_PACKAGES, RUN_PROGRAMS};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::Value;

use crate::reference_shell::{ADD_PROJECT_REFERENCE, REMOVE, ReferenceShell};

/// What an agent needs to have the packages restored.
const NEEDS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// For whom the packages were restored, each time, with whether the project file had the reference by then.
type Restores = Rc<RefCell<Vec<(CommandOrigin, bool)>>>;

/// Sets up the shell with a feature that restores packages, which answers with `answer`, and in which `Sample.Library` references `referenced`.
///
/// # Errors
///
/// Returns why that did not work.
fn shell_with_restores(referenced: &[&str], answer: Result<(), String>) -> Result<(ReferenceShell, Restores), String> {
    let shell = ReferenceShell::new(0, &[("Sample.Library", referenced)])?;
    let restores = Restores::default();
    let (noted, path) = (Rc::clone(&restores), shell.files.files.project_path("Sample.Library"));
    let restore = Rc::new(move |_: &CommandArguments, app: &mut App| {
        let has_reference = fs::read_to_string(&path).is_ok_and(|text| text.contains("Sample.Standard.csproj"));
        noted.borrow_mut().push((CommandDispatcher::origin(app), has_reference));
        answer.clone()
    });
    let command = Command::new(RESTORE_PACKAGES, "Restore NuGet Packages").with_agent_access(NEEDS);
    shell.files.shell.context.update(|app| CommandDispatcher::register(app, command, Some(restore))).map_err(|error| error.to_string())?;
    Ok((shell, restores))
}

/// Returns why the packages were not restored after the last operation, as its state tells it.
fn restore_refusal(shell: &ReferenceShell) -> Option<String> {
    shell.files.operations().last()?.get("restoreRefusal").and_then(Value::as_str).map(str::to_owned)
}

/// Covers REFS-011 and RESTORE-045: after a person's change, in either direction, the packages are restored once for the person, with the file written.
#[test]
fn change_references_when_a_person_does_it_should_restore_the_packages_once() {
    for (referenced, has_reference_afterwards) in [(&[][..], true), (&["Sample.Standard"][..], false)] {
        // Arrange
        let (shell, restores) = shell_with_restores(referenced, Ok(())).expect("the shell can be set up");

        // Act
        if has_reference_afterwards {
            shell.add("Sample.Library", "Sample.Standard");
        } else {
            let reference = shell.reference_key("Sample.Library", "Sample.Standard");
            shell.run(REMOVE, &[("node", &reference)]);
        }

        // Assert
        assert_eq!(*restores.borrow(), [(CommandOrigin::User, has_reference_afterwards)]);
        assert_eq!((shell.files.results(), restore_refusal(&shell)), (vec!["succeeded".to_owned()], None));
    }
}

/// Covers REFS-011: a restore that is refused is no failure of the change. The state and the status bar say why nothing was restored.
#[test]
fn change_references_when_the_restore_is_refused_should_succeed_and_say_why() {
    // Arrange
    let reason = "Restoring packages is switched off.";
    let (shell, _) = shell_with_restores(&[], Err(reason.to_owned())).expect("the shell can be set up");

    // Act
    shell.add("Sample.Library", "Sample.Standard");

    // Assert
    assert_eq!((shell.files.results(), restore_refusal(&shell).as_deref()), (vec!["succeeded".to_owned()], Some(reason)));
    assert!(shell.text("Sample.Library").contains("Sample.Standard.csproj"));
    let status = shell.files.shell.status();
    assert!(status.contains("were not restored") && status.ends_with(reason), "{status}");
}

/// Covers REFS-011 and RESTORE-051: an agent's change asks for the agent, which is refused without the permission. The change has succeeded all the same, and
/// the status bar of the user says nothing of the refusal.
#[test]
fn change_references_when_an_agent_does_it_should_restore_only_with_the_permission() {
    for (names, is_restored) in [(&[RUN_PROGRAMS.name][..], true), (&[DELETE_FILES.name][..], false)] {
        // Arrange
        let (shell, restores) = shell_with_restores(&[], Ok(())).expect("the shell can be set up");
        let arguments = [("node", shell.files.key("Sample.Library")), ("projects", "Sample.Standard".to_owned())];
        let pairs = arguments.each_ref().map(|(name, value)| (*name, value.as_str()));

        // Act
        let outcome = shell.run_as_an_agent_with(names, ADD_PROJECT_REFERENCE, &pairs);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
        assert_eq!(shell.files.results(), ["succeeded"], "{names:?}");
        let asked_for: Vec<bool> = restores.borrow().iter().map(|(origin, _)| matches!(origin, CommandOrigin::Agent(_))).collect();
        assert_eq!(asked_for, if is_restored { vec![true] } else { Vec::new() }, "{names:?}");
        let refusal = restore_refusal(&shell);
        assert_eq!(refusal.as_ref().is_some_and(|text| text.contains(RUN_PROGRAMS.name)), !is_restored, "{refusal:?}");
        assert!(!shell.files.shell.status().contains("not restored"), "{}", shell.files.shell.status());
    }
}

/// Covers REFS-011 and REFS-057: when a person opens another solution at any moment of the operation, nothing is restored for the change in that one.
#[test]
fn change_references_when_another_solution_is_opened_meanwhile_should_restore_nothing_in_it() {
    let mut has_ended_before = false;
    let mut steps = 0;
    while !has_ended_before {
        // Arrange
        let (mut shell, restores) = shell_with_restores(&[], Ok(())).expect("the shell can be set up");
        let other = SampleSolutionFolder::new(0).expect("the files can be written");
        let key = shell.files.key("Sample.Library");
        shell.files.shell.start(ADD_PROJECT_REFERENCE, &[("node", key.as_str()), ("projects", "Sample.Standard")]);
        has_ended_before = !(0..steps).all(|_| shell.files.shell.context.executor().tick());
        let restored_before = restores.borrow().len();

        // Act
        let (load, solution) = (other.load(), shell.files.shell.solution.clone());
        solution.update(&mut shell.files.shell.context, |service, service_context| service.open_load(load, service_context));
        other.finish_everything();
        shell.files.shell.context.run_until_parked();

        // Assert
        assert_eq!(restores.borrow().len(), restored_before, "after {steps} steps");
        steps += 1;
    }
    assert!(steps > 1, "the operation had ended at once");
}

/// Covers REFS-011: what was not changed needs no restore.
#[test]
fn change_references_when_it_fails_should_restore_nothing() {
    // Arrange
    let (shell, restores) = shell_with_restores(&["Sample.Standard"], Ok(())).expect("the shell can be set up");

    // Act
    shell.add("Sample.Standard", "Sample.Library");

    // Assert
    assert_eq!(shell.files.results(), ["failed"]);
    assert!(restores.borrow().is_empty(), "packages were restored although nothing has changed");
}
