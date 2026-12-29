use std::path::{Path, PathBuf};

use gpui::TestAppContext;

use super::*;

/// Covers PROJPROP-001.
#[test]
fn now_when_a_project_was_selected_should_return_it_until_something_else_is() {
    // Arrange
    let mut context = TestAppContext::single();
    let project = PathBuf::from("River.Gate.csproj");

    context.update(|app| {
        // Act
        let before = SelectedProject::now(app).map(Path::to_path_buf);
        SelectedProject::select(app, Some(project.clone()));
        let selected = SelectedProject::now(app).map(Path::to_path_buf);
        SelectedProject::select(app, None);

        // Assert
        assert_eq!(before, None);
        assert_eq!(selected, Some(project));
        assert_eq!(SelectedProject::now(app), None);
    });
}
