//! Unit tests for [`GitService`].

use std::{path::PathBuf, sync::Arc};

use gpui::{AppContext as _, TestAppContext};
use rustide_platform::FolderWatch;
use rustide_user_interface::{DocumentWell, SolutionService, StatusMessage};
use rustide_workspace::HostLaunchOptions;

use crate::{
    GitService, GitServiceOptions,
    author_pictures::AuthorPictureCommit,
    fixtures::{FakeAuthorImageDownloader, FakeOperationRunner, FakeRepositoryReader},
};

#[test]
fn request_author_pictures_when_the_service_ends_before_the_picture_arrives_should_drop_it() {
    // Arrange
    let context = TestAppContext::single();
    let downloader = FakeAuthorImageDownloader::new();
    let (service, solution, documents) = context.update(|app| {
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::new(PathBuf::from("no-program"), PathBuf::from("Rustide.Host.dll"))));
        let documents = app.new(|_| DocumentWell::new());
        let (watch, events, _changes) = FolderWatch::with_reporter();
        let options = GitServiceOptions::new(Arc::new(FakeRepositoryReader::default()))
            .with_operation_runner(Arc::new(FakeOperationRunner::default()))
            .with_folder_watch(watch, events)
            .with_author_image_downloader(Arc::new(downloader.clone()));
        let service = GitService::create(options, &solution, &documents, app).expect("the service is created");
        (service, solution, documents)
    });
    let weak = service.downgrade();
    let commits = [AuthorPictureCommit {
        id: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        author_email: "ada@example.org".to_owned(),
        committer_email: "ada@example.org".to_owned(),
    }];
    context.update(|app| {
        service.update(app, |git, git_context| git.request_author_pictures(&commits, git_context));
    });

    // Act
    drop(documents);
    drop(solution);
    drop(service);
    context.run_until_parked();

    // Assert
    assert_eq!(downloader.finished_downloads(), 1, "the download ended after the service was gone");
    assert!(weak.upgrade().is_none(), "the service was dropped");
}
