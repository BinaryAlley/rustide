//! Unit tests for [`GitServiceOptions`].

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    GitServiceOptions,
    fixtures::{FakeAuthorImageDownloader, FakeRepositoryReader},
};

/// Every Rustide that is no test starts with these options, so nothing else would notice that one of them is missing.
#[test]
fn for_installed_git_when_called_should_change_repositories_and_keep_messages() {
    // Arrange
    let folder = PathBuf::from("configuration");

    // Act
    let options = [Some(folder.clone()), None].map(GitServiceOptions::for_installed_git);

    // Assert
    assert!(options.iter().all(|options| options.operation_runner.is_some()));
    assert!(options.iter().all(|options| options.author_image_downloader.is_some()), "the installed Git downloads author pictures");
    assert!(options.iter().all(|options| format!("{:?}", options.program_starter) == "SystemProgramStarter"), "it opens folders with the system's programs");
    assert_eq!(options.map(|options| options.message_folder), [Some(folder.join("commit-messages")), None]);
}

/// A test that runs every command once opened windows of the file manager on the desktop of whoever ran it.
#[test]
fn new_when_no_starter_is_given_should_start_no_program() {
    // Arrange
    let options = GitServiceOptions::new(Arc::new(FakeRepositoryReader::default()));
    let (starter, nowhere) = (options.program_starter, Path::new("this-folder-does-not-exist-anywhere"));

    // Act
    let outcomes = [starter.open_in_file_manager(nowhere), starter.open_in_terminal(nowhere), starter.open_in_browser("https://example.invalid")];

    // Assert
    assert!(outcomes.iter().all(|outcome| outcome.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::Unsupported)), "{outcomes:?}");
}

#[test]
fn with_author_image_downloader_when_called_should_keep_the_downloader() {
    // Arrange
    let downloader = Arc::new(FakeAuthorImageDownloader::new());
    let options = GitServiceOptions::new(Arc::new(FakeRepositoryReader::default()));

    // Act
    let options = options.with_author_image_downloader(downloader);

    // Assert
    assert!(options.author_image_downloader.is_some());
}
