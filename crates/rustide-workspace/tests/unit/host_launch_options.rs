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
