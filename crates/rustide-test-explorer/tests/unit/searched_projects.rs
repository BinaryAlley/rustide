//! Unit tests for [`SearchedProjects`].

use std::path::Path;

use rustide_host_protocol::TestProjectSelection;

use super::SearchedProjects;

/// The project of the chosen tests.
const PROJECT: &str = "/shop/Shop.Tests/Shop.Tests.csproj";

/// Covers TESTEXP-010 and TESTEXP-122: a run of all tests searches every project, and one of chosen tests only their projects, each for the frameworks of
/// these tests. A project that was built for one more framework has not been searched whole.
#[test]
fn covers_when_tests_are_chosen_should_cover_their_projects_for_their_frameworks_only() {
    // Arrange
    let chosen =
        [TestProjectSelection { project_path: PROJECT.to_owned(), target_framework: Some("net11.0".to_owned()), test_identifiers: Some(vec!["a".to_owned()]) }];
    let (all, some) = (SearchedProjects::new(None), SearchedProjects::new(Some(&chosen)));
    let (one, two) = (["net11.0".to_owned()], ["net10.0".to_owned(), "net11.0".to_owned()]);
    let (project, other) = (Path::new(PROJECT), Path::new("/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj"));

    // Act
    let of_some = [some.covers(project, &one), some.covers(project, &[]), some.covers(project, &two), some.covers(other, &one), some.covers(other, &[])];
    let of_all = [all.covers(project, &two), all.covers(other, &[])];

    // Assert
    assert_eq!(of_some, [true, true, false, false, false]);
    assert_eq!(of_all, [true, true]);
}
