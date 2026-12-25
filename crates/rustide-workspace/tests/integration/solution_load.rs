//! Integration tests for [`SolutionLoad`].

use std::{fs, path::PathBuf};

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_workspace::{HostLaunchOptions, SolutionLoad, SolutionLoadEvent, WorkspaceError};

/// Returns every event of `load`, in order, until its last one.
fn collect_events(load: &SolutionLoad) -> Vec<SolutionLoadEvent> {
    let mut events = Vec::new();
    while let Ok(event) = load.events().recv_blocking() {
        let is_last = matches!(event, SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_));
        events.push(event);
        if is_last {
            break;
        }
    }
    events
}

#[test]
fn start_when_solution_has_no_projects_should_read_it_and_finish_without_a_host() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(path, options);

    // Assert
    let events = collect_events(&load);
    assert!(matches!(events.as_slice(), [SolutionLoadEvent::SolutionRead(_), SolutionLoadEvent::Finished]), "events: {events:?}");
}

#[test]
fn start_when_solution_file_is_missing_should_fail_at_once() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(folder.path().join("Missing.slnx"), options);

    // Assert
    let events = collect_events(&load);
    assert!(matches!(events.as_slice(), [SolutionLoadEvent::Failed(WorkspaceError::SolutionFileUnreadable { .. })]), "events: {events:?}");
}

/// Covers RECENTSLN-010: whether a solution can be opened is known without opening it, with the reason that opening it gives.
#[test]
fn check_when_the_solution_file_is_there_missing_or_damaged_should_say_whether_it_can_be_opened() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let [good, missing, damaged] = ["Good.slnx", "Missing.slnx", "Damaged.slnx"].map(|name| folder.path().join(name));
    fs::write(&good, "<Solution><Project Path=\"Gone/Gone.csproj\" /></Solution>").expect("the solution file can be written");
    fs::write(&damaged, "<Solution").expect("the solution file can be written");

    // Act
    let checked = [&good, &missing, &damaged].map(|path| SolutionLoad::check(path));

    // Assert
    assert!(checked[0].is_ok(), "a project that is gone does not keep the solution from opening: {:?}", checked[0]);
    assert!(matches!(checked[1], Err(WorkspaceError::SolutionFileUnreadable { .. })), "{:?}", checked[1]);
    assert!(checked[2].is_err());
}

#[test]
fn start_when_host_cannot_start_should_read_the_solution_then_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let load = SolutionLoad::start(path, options);

    // Assert
    let events = collect_events(&load);
    assert!(
        matches!(events.as_slice(), [SolutionLoadEvent::SolutionRead(_), SolutionLoadEvent::Failed(WorkspaceError::HostStartFailed { .. })]),
        "events: {events:?}"
    );
}

#[test]
fn with_events_when_events_are_sent_should_hand_them_on_in_order_without_a_host() {
    // Arrange
    let (sender, receiver) = async_channel::unbounded();
    let stopped = SolutionLoadEvent::Failed(WorkspaceError::HostStartFailed { reason: "the host is gone".to_owned() });
    let project_path = PathBuf::from("A.csproj");
    let evaluated =
        SolutionLoadEvent::ProjectEvaluated { project_path, outcome: ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() } };
    for event in [&evaluated, &stopped] {
        sender.try_send(event.clone()).expect("the receiver is open");
    }

    // Act
    let load = SolutionLoad::with_events(receiver);

    // Assert
    assert_eq!(collect_events(&load), [evaluated, stopped]);
}
