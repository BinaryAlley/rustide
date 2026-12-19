//! Unit tests for [`ClosedFolders`].

use gpui::TestAppContext;

use crate::{ClosedFolder, ClosedFolders};

#[test]
fn close_when_folders_are_closed_again_should_keep_each_once() {
    // Arrange
    let context = TestAppContext::single();
    let first = ClosedFolder::new("first", "refused");
    let second = ClosedFolder::new("second", "refused");
    let before = context.read(ClosedFolders::all);

    // Act
    context.update(|app| {
        for folder in [&first, &second, &first] {
            ClosedFolders::close(app, folder.clone());
        }
    });

    // Assert
    assert!(before.is_empty());
    assert_eq!(*context.read(ClosedFolders::all), [first, second]);
}
