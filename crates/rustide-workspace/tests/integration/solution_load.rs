//! Integration tests for [`SolutionLoad`].

use std::{fs, path::PathBuf};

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
