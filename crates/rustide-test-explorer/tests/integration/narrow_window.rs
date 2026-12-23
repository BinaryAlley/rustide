//! Integration tests for where the Test Explorer puts its details: beside the list, and below it in a narrow window (TESTEXP-001).

use gpui::{px, size};
use rustide_test_explorer::fixtures::TestItemFixture;

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, test_of};

/// The link to the source of the selected test, which is the first line of the details that leads somewhere.
const SOURCE_LINK: &str = "test-explorer-details-source";

/// Covers TESTEXP-001: the details stand at the right of the list, and in a window narrower than about 700 px they are below the list. This fails: the
/// details stay beside the list however narrow the window is.
#[test]
fn window_when_it_is_narrower_than_700_px_should_show_the_details_below_the_list() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let test = test_of(&mut fixture, "ScoreTests", "Starts_at_zero", "Starts_at_zero", 40);
    let mut shell = TestExplorerShell::with_tests(vec![test]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select("Starts_at_zero", "only");
    window.run_until_parked();
    let first_row = shell.row_of("Shop.Tests (1)");
    let in_a_wide_window = (bounds_of(&mut window, first_row), bounds_of(&mut window, SOURCE_LINK));

    // Act
    window.simulate_resize(size(px(600.0), px(1600.0)));
    window.run_until_parked();
    let in_a_narrow_window = (bounds_of(&mut window, first_row), bounds_of(&mut window, SOURCE_LINK));

    // Assert
    let (wide_row, wide_link) = in_a_wide_window;
    assert!(wide_link.left() >= wide_row.right(), "in a wide window the details are beside the list: the row {wide_row:?}, the link {wide_link:?}");
    let (row, link) = in_a_narrow_window;
    assert!(link.top() >= row.bottom() && link.left() < row.right(), "in a narrow window the details are below the list: the row {row:?}, the link {link:?}");
}
