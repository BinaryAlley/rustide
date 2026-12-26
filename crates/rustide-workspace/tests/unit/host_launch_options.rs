//! Unit tests for [`HostLaunchOptions`].

use std::{
    env,
    path::{Path, PathBuf},
};

use crate::{HostLaunchOptions, host_launch_options::from_every_folder};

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

/// Covers NEWPROJ-115: in each mode the host starts in its own folder, and not in the one in which Rustide was started, whose files would count for it.
#[test]
fn command_when_called_should_start_the_host_in_its_own_folder() {
    // Arrange
    let folder = env::temp_dir().join("Water").join("host");
    let options = HostLaunchOptions::new(PathBuf::from("dotnet"), folder.join("Rustide.Host.dll"));
    let relative = HostLaunchOptions::new(PathBuf::from("dotnet"), PathBuf::from("Rustide.Host.dll"));
    let started = env::current_dir().expect("the tests have a current folder");
    let cases = [
        (options.clone(), &folder),
        (options.clone().for_builds(), &folder),
        (options.clone().for_tests(), &folder),
        (options.for_projects(), &folder),
        (relative, &started),
    ];

    for (options, expected) in cases {
        // Act
        let command = options.command();

        // Assert
        assert_eq!(command.get_current_dir(), Some(expected.as_path()), "case: {options:?}");
    }
}

/// Covers NEWPROJ-115: a program that is named with a folder is the same one from every folder, and one without a folder is looked for in the `PATH`.
#[test]
fn from_every_folder_when_the_program_is_named_should_make_only_a_place_absolute() {
    // Arrange
    let started = env::current_dir().expect("the tests have a current folder");
    let absolute = env::temp_dir().join("dotnet");
    let place = PathBuf::from("tools").join("dotnet");
    let cases = [(PathBuf::from("dotnet"), PathBuf::from("dotnet")), (place.clone(), started.join(place)), (absolute.clone(), absolute)];

    for (program, expected) in cases {
        // Act
        let found = from_every_folder(program.clone());

        // Assert
        assert_eq!(found, expected, "case: {}", program.display());
    }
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
