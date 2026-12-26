//! Integration tests for [`rustide_new_project::register_project_creation`]: Rustide exits while a project is created (NEWPROJ-045 and NEWPROJ-095 in
//! specs/shell/new-project.md, EXITING-001 and EXITING-010 in specs/shell/exiting.md).

use rustide_host_protocol::CreateProjectOutcome;
use rustide_user_interface::{exit_rustide, exit_works};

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
