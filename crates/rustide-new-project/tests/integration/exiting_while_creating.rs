//! Integration tests for [`rustide_new_project::register_project_creation`]: Rustide exits while a project is created (NEWPROJ-045 and NEWPROJ-095 in
//! specs/shell/new-project.md, EXITING-001 and EXITING-010 in specs/shell/exiting.md).

use rustide_host_protocol::CreateProjectOutcome;
use rustide_user_interface::{ExitProgress, exit_progress, exit_rustide, exit_works};

use crate::creation_shell::CreationShell;

/// Covers NEWPROJ-095 and EXITING-010: Rustide exits when the host has written some of what it planned. Nobody tells the host, and Rustide does not wait, so a
/// half project stays on the disk without a word, and the next attempt with the same name fails because its folder is not empty.
#[test]
fn exit_rustide_when_a_project_is_being_created_should_stop_it_and_leave_nothing() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let before = creation.shell.files.everything_below("Shop");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();
    creation.settle();

    // Act
    creation.shell.context.update(exit_rustide);
    creation.settle();
    let is_told = host.is_cancelled();
    if is_told {
        host.respond(CreateProjectOutcome::Cancelled);
    }
    drop(host);
    creation.settle();

    // Assert
    let works = creation.shell.context.read(exit_works);
    assert!(is_told, "the host is told to stop; what is waited for: {works:?}");
    assert_eq!(creation.shell.files.everything_below("Shop"), before);
}

/// Covers NEWPROJ-095 and EXITING-010: Rustide waits for a host that has not ended yet, because it can still write, and ends once what it left is gone.
#[test]
fn exit_rustide_when_the_host_has_not_ended_should_wait_for_it_and_then_take_away() {
    // Arrange
    let creation = CreationShell::with_patience().expect("the shell can be set up");
    let before = creation.shell.files.everything_below("Shop");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.plan_honestly();
    host.write();
    creation.settle();

    // Act
    creation.shell.context.update(exit_rustide);
    creation.settle();
    let while_it_runs = (creation.shell.context.read(exit_progress), creation.shell.files.everything_below("Shop"));
    drop(host);
    let has_ended = creation.wait_until(|| creation.shell.context.read(exit_progress) == ExitProgress::Ended);

    // Assert
    assert_eq!(while_it_runs.0, ExitProgress::Finishing);
    assert_ne!(while_it_runs.1, before, "nothing is taken away while the host can write");
    assert!(has_ended, "Rustide ends when the host has");
    assert_eq!(creation.shell.files.everything_below("Shop"), before);
}

/// Covers EXITING-010: a creation that is over, and one that never was, keep nobody waiting.
#[test]
fn exit_rustide_when_no_project_is_being_created_should_end_at_once() {
    for has_created in [false, true] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        if has_created {
            creation.begin_gate(false, true).expect("the creation starts");
            let mut host = creation.creating_host().expect("the host is asked to create");
            host.create();
            drop(host);
            assert_eq!(creation.ended()["result"], "succeeded");
        }
        let created = creation.shell.files.everything_below("Shop");

        // Act
        creation.shell.context.update(exit_rustide);
        let has_ended = creation.wait_until(|| creation.shell.context.read(exit_progress) == ExitProgress::Ended);

        // Assert
        assert!(has_ended, "after a creation: {has_created}");
        assert_eq!(creation.shell.files.everything_below("Shop"), created, "after a creation: {has_created}");
    }
}
