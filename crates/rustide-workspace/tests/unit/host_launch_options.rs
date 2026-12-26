//! Unit tests for [`HostLaunchOptions`].

use std::path::{Path, PathBuf};

use crate::HostLaunchOptions;

#[test]
fn command_when_called_should_run_the_host_assembly_with_dotnet() {
    // Arrange
    let options = HostLaunchOptions::new(PathBuf::from("custom-dotnet"), PathBuf::from("host/Rustide.Host.dll"));

    // Act
    let command = options.command();

    // Assert
    assert_eq!(command.get_program(), "custom-dotnet");
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll"]);
    let removed: Vec<_> = command.get_envs().filter(|(_, value)| value.is_none()).map(|(name, _)| name.to_os_string()).collect();
    assert!(removed.iter().any(|name| name == "DOTNET_ROOT"), "removed: {removed:?}");
}

#[test]
fn from_environment_when_called_should_name_a_dotnet_and_the_host_assembly() {
    // Act
    let options = HostLaunchOptions::from_environment();

    // Assert
    assert!(!options.dotnet_path().as_os_str().is_empty());
    assert!(options.host_assembly_path().extension().is_some_and(|extension| extension == "dll"));
}

#[test]
fn getters_when_created_should_return_the_given_paths() {
    // Arrange
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let paths = (options.dotnet_path(), options.host_assembly_path());

    // Assert
    assert_eq!(paths, (Path::new("dotnet"), Path::new("Rustide.Host.dll")));
}

/// A build runs in a process of its own, started by the same program in another mode (BUILDBASE-021).
#[test]
fn command_when_the_options_are_for_builds_should_add_the_mode() {
    // Arrange
    let options = HostLaunchOptions::new(PathBuf::from("custom-dotnet"), PathBuf::from("host/Rustide.Host.dll")).for_builds();

    // Act
    let command = options.command();

    // Assert
    assert_eq!(command.get_program(), "custom-dotnet");
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll", "build"]);
}

/// Covers TESTEXP-120: tests are found and run in a process of its own, started by the same program in a third mode.
#[test]
fn command_when_the_options_are_for_tests_should_add_the_mode() {
    // Arrange
    let options = HostLaunchOptions::new(PathBuf::from("custom-dotnet"), PathBuf::from("host/Rustide.Host.dll"));

    // Act
    let (for_tests, for_tests_after_builds) = (options.clone().for_tests().command(), options.for_builds().for_tests().command());

    // Assert
    assert_eq!(for_tests.get_program(), "custom-dotnet");
    assert_eq!(for_tests.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll", "test"]);
    assert_eq!(for_tests_after_builds.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll", "test"]);
}

/// Covers NEWPROJ-080: the kinds of projects are listed and a project is created in a process of its own, started by the same program in a fourth mode.
#[test]
fn command_when_the_options_are_for_projects_should_add_the_mode() {
    // Arrange
    let options = HostLaunchOptions::new(PathBuf::from("custom-dotnet"), PathBuf::from("host/Rustide.Host.dll"));

    // Act
    let (for_projects, for_projects_after_tests) = (options.clone().for_projects().command(), options.for_tests().for_projects().command());

    // Assert
    assert_eq!(for_projects.get_program(), "custom-dotnet");
    assert_eq!(for_projects.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll", "projects"]);
    assert_eq!(for_projects_after_tests.get_args().collect::<Vec<_>>(), ["host/Rustide.Host.dll", "projects"]);
}
