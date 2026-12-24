//! Integration tests for the Test Explorer's toolbar in a window that is too narrow for it (TESTEXP-002, SETOOL-022).

use gpui::{VisualTestContext, px, size};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, click, press};

/// The mark at the right end, which opens the bar.
const OVERFLOW_MARK: &str = "test.toolbar-overflow-button";

/// The bar with what does not fit.
const OVERFLOW_BAR: &str = "test.toolbar-overflow-bar";

/// The search box.
const SEARCH_BOX: &str = "test.search-button";

/// What can be left out, left to right, each with its command and its debug selector. Run is not among them, because the details have a button of the same
/// name.
const CONTROLS: [(&str, &str); 10] = [
    ("test.repeat-last-run", "test.repeat-last-run-button"),
    ("test.run-failed", "test.run-failed-button"),
    ("test.clear-all-filters", "test.clear-all-filters-button"),
    ("test.filter-by-state", "test-counter-all"),
    ("test.open-playlist-menu", "test.open-playlist-menu-button"),
    ("test.group-by", "test.group-by-button"),
    ("test.expand-all", "test.expand-all-button"),
    ("test.collapse-all", "test.collapse-all-button"),
    ("test.open-options-menu", "test.open-options-menu-button"),
    ("test.search", SEARCH_BOX),
];

/// Makes the main window `width` pixels wide and lets it draw.
fn make_window_wide(window: &VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(1600.0)));
    window.run_until_parked();
}

/// Returns the commands of what the state says does not fit, left to right.
fn left_out(shell: &TestExplorerShell) -> Vec<String> {
    let overflow = shell.window_state("toolbarOverflow");
    overflow.get("leftOut").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Returns whether the state says that the bar is open.
fn is_bar_open(shell: &TestExplorerShell) -> Option<bool> {
    shell.window_state("toolbarOverflow").get("isOpen").and_then(Value::as_bool)
}

/// Covers TESTEXP-002 and SETOOL-022: buttons and the counters are left out from the right, while the search box stays with a least width.
#[test]
fn window_when_its_toolbar_does_not_fit_should_leave_controls_out_and_keep_the_search_box() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    make_window_wide(&window, 1600.0);
    let in_a_wide_window = (left_out(&shell), window.debug_bounds(OVERFLOW_MARK));
    let least_width = px(Theme::dark().metrics.toolbar_search_box_minimum_width.get());
    let mut counts = Vec::new();

    for width in (0_u8..20).map(|step| f32::from(step).mul_add(30.0, 240.0)) {
        // Act
        make_window_wide(&window, width);

        // Assert
        let missing = left_out(&shell);
        for (command, selector) in CONTROLS {
            assert_eq!(window.debug_bounds(selector).is_none(), missing.iter().any(|name| name == command), "width: {width}, {command}: {missing:?}");
        }
        let search_box = bounds_of(&mut window, SEARCH_BOX);
        assert!(search_box.size.width >= least_width && search_box.right() <= px(width), "width: {width}, {search_box:?}");
        assert_eq!(window.debug_bounds(OVERFLOW_MARK).is_some(), !missing.is_empty(), "width: {width}");
        counts.push(missing.len());
    }
    assert_eq!(in_a_wide_window, (Vec::new(), None));
    assert!(counts.is_sorted_by(|narrower, wider| narrower >= wider) && counts.first() > counts.last(), "a wider window leaves out fewer: {counts:?}");
}

/// Covers TESTEXP-002, SETOOL-022 and AGENTS.md rule 30: the mark is red while a button behind it does nothing yet, and a button in the bar works as in the
/// toolbar and closes the bar.
#[test]
fn toolbar_overflow_when_a_button_in_the_bar_is_clicked_should_run_its_command_and_close_the_bar() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    make_window_wide(&window, 400.0);
    let mark = bounds_of(&mut window, OVERFLOW_MARK);
    let wash = to_color(Theme::dark().colors.not_implemented_icon_wash);
    let is_marked = window.update(|drawn, _| {
        let area = mark.scale(drawn.scale_factor());
        drawn.painted_quads().iter().any(|quad| quad.background.as_solid() == Some(wash) && area.contains(&quad.bounds.center()))
    });
    let names = shell.names();

    // Act
    click(&mut window, OVERFLOW_MARK);
    let opened = (is_bar_open(&shell), window.debug_bounds(OVERFLOW_BAR).is_some());
    click(&mut window, "test.collapse-all-button");

    // Assert
    assert!(is_marked, "Open Playlist File is behind the mark");
    assert_eq!(opened, (Some(true), true));
    assert!(shell.names().len() < names.len(), "the groups are folded: {:?}", shell.names());
    assert_eq!((is_bar_open(&shell), window.debug_bounds(OVERFLOW_BAR)), (Some(false), None));
}

/// Covers TESTEXP-002 and SETOOL-022: the menu of a button in the bar opens beside the bar, which stays until the menu is closed.
#[test]
fn toolbar_overflow_when_a_menu_is_opened_from_the_bar_should_keep_the_bar_until_the_menu_closes() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    make_window_wide(&window, 400.0);
    let opening = shell.run("test.toolbar-overflow", &[]);

    // Act
    click(&mut window, "test.open-options-menu-button");
    let with_menu = (shell.window_state("openMenu").get("kind").cloned(), is_bar_open(&shell));
    press(&mut window, "escape");

    // Assert
    assert_eq!(opening, CommandOutcome::Completed);
    assert_eq!(with_menu, (Some(json!("options")), Some(true)));
    assert_eq!((shell.window_state("openMenu"), is_bar_open(&shell)), (Value::Null, Some(false)));
}
