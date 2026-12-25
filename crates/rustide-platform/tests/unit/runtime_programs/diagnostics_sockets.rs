//! Unit tests for the sockets at which .NET runtimes listen.

use std::{
    collections::BTreeSet,
    fs,
    os::unix::{fs::symlink, net::UnixListener},
};

use tempfile::TempDir;

use crate::runtime_programs::diagnostics_sockets::listening_processes;

/// Covers MEMPROF-011.
#[test]
fn listening_processes_when_others_pretend_should_return_only_real_sockets() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let place = |name: &str| folder.path().join(name);
    let _listener = UnixListener::bind(place("dotnet-diagnostic-42-7-socket")).expect("the socket can be created");
    let _other = UnixListener::bind(place("other-43-7-socket")).expect("the socket can be created");
    symlink(place("dotnet-diagnostic-42-7-socket"), place("dotnet-diagnostic-44-7-socket")).expect("the link can be created");
    fs::write(place("dotnet-diagnostic-45-7-socket"), "").expect("the file can be written");
    fs::create_dir_all(place("dotnet-diagnostic-46-7-socket")).expect("the folder can be created");

    // Act
    let found = listening_processes(folder.path()).expect("the folder can be read");

    // Assert
    assert_eq!(found, BTreeSet::from([(42, 7)]));
}

#[test]
fn listening_processes_when_the_folder_is_missing_should_return_none() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let found = listening_processes(&folder.path().join("missing")).expect("a missing folder is no failure");

    // Assert
    assert_eq!(found, BTreeSet::new());
}
