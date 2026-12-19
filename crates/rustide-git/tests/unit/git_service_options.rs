//! Unit tests for [`GitServiceOptions`].

use std::path::PathBuf;

use crate::GitServiceOptions;

/// Every Rustide that is no test starts with these options, so nothing else would notice that one of them is missing.
#[test]
fn for_installed_git_when_called_should_change_repositories_and_keep_messages() {
    // Arrange
    let folder = PathBuf::from("configuration");

    // Act
    let options = [Some(folder.clone()), None].map(GitServiceOptions::for_installed_git);

    // Assert
    assert!(options.iter().all(|options| options.operation_runner.is_some()));
    assert_eq!(options.map(|options| options.message_folder), [Some(folder.join("commit-messages")), None]);
}
