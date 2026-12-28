//! Unit tests for [`ProjectUsedLast`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;

use crate::ProjectUsedLast;

/// Covers ERRORLIST-019: the project of an item counts until a document is used, and an item of no project does not count.
#[test]
fn of_selected_item_when_a_document_is_used_later_should_be_none() {
    // Arrange
    let context = TestAppContext::single();
    let selected = |shown: &TestAppContext| shown.read(|app| ProjectUsedLast::of_selected_item(app).map(Path::to_path_buf));
    let project = PathBuf::from("Shop.csproj");

    // Act
    let at_first = selected(&context);
    context.update(|app| ProjectUsedLast::select(app, Some(project.clone())));
    let after_item = selected(&context);
    context.update(ProjectUsedLast::use_document);
    let after_document = selected(&context);
    context.update(|app| ProjectUsedLast::select(app, None));

    // Assert
    assert_eq!((at_first, after_item, after_document, selected(&context)), (None, Some(project), None, None));
}
