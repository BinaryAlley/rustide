//! Unit tests for [`TestProgress`].

use crate::test_progress::TestProgress;

/// Covers TESTEXP-033 and TESTEXP-112: each progress has a name of its own for the states and an icon of its own for the list.
#[test]
fn name_when_asked_for_each_progress_should_give_each_a_name_and_an_icon_of_its_own() {
    // Arrange
    let all = [TestProgress::Waiting, TestProgress::Running];

    // Act
    let names = all.map(TestProgress::name);
    let icons = all.map(TestProgress::icon);

    // Assert
    assert_eq!(names, ["waiting", "running"]);
    assert_eq!(icons, ["test-waiting", "test-running"]);
}
