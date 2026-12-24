//! Integration tests for the toolbar of [`rustide_solution_explorer::SolutionExplorer`]: how its buttons are drawn, and which are there for what is selected
//! (specs/solution-explorer/toolbar.md).

use crate::search_shell::{SearchShell, bounds_of};

/// Covers SETOOL-021 and SETOOL-009: every button is higher than it is wide, and the box of File Nesting, which is on, is around its icon and not its arrow.
#[test]
fn render_when_a_solution_is_open_should_draw_buttons_of_one_height_and_a_checked_box_around_the_icon() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let collapse_all = bounds_of(&mut window, "solution-explorer.collapse-all-button");
    let file_nesting = bounds_of(&mut window, "solution-explorer.file-nesting-button");
    let checked_box = bounds_of(&mut window, "solution-explorer.file-nesting-checked-box");
    assert!(collapse_all.size.height > collapse_all.size.width, "{collapse_all:?}");
    assert_eq!((checked_box.origin, checked_box.size), (file_nesting.origin, collapse_all.size), "the box is as large as a button without an arrow");
    assert!(checked_box.right() < file_nesting.right(), "the arrow is outside: {checked_box:?}, {file_nesting:?}");
}
