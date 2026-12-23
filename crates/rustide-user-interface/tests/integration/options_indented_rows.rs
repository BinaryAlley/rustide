//! Integration tests for the rows of the options window that are not implemented and stand below another one (OPTENV-025): they stand as far in as a setting
//! that depends on the one above it.

use gpui::{Pixels, VisualTestContext, px};
use rustide_user_interface::{GroupPlace, OptionsEntry, register_environment_general_page, register_options_entry};

use crate::options_shell::{IS_LOUD, IS_ON, OptionsShell, drawn};

/// Room for rounding when two lengths are compared.
const TOLERANCE: f32 = 1.0;

/// The row of Environment > General that two rows stand below (OPTENV-017).
const ROW_ABOVE: &str = "Automatically adjust visual experience based on client performance";

/// The two rows below it.
const ROWS_BELOW: [&str; 2] = ["Enable rich client visual experience", "Use hardware graphics acceleration if available"];

/// Returns where the check box of the row `name` starts. A row is named by its setting, or by its label while it has none.
fn box_start(window: &mut VisualTestContext, name: &str) -> Pixels {
    drawn(window, &format!("options-check-box-{name}")).left()
}

/// Returns how far from the left edge of the page the check box of the row `name` starts.
fn distance_from_the_page(window: &mut VisualTestContext, name: &str) -> Pixels {
    box_start(window, name) - drawn(window, "options-page").left()
}

/// Covers OPTENV-025 and OPTIONS-041: a row without a setting that is declared as indented starts where a dependent setting starts.
#[test]
fn run_when_a_page_with_an_indented_row_that_is_not_implemented_is_shown_should_draw_the_row_as_far_in_as_a_dependent_setting() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let plain = distance_from_the_page(&mut window, IS_ON.name);
    let dependent = distance_from_the_page(&mut window, IS_LOUD.name);

    // Act
    shell.run("options.select-page", &[("page", "beta.boxes")]);
    window.run_until_parked();

    // Assert
    let planned = distance_from_the_page(&mut window, "Keep it");
    assert!(dependent > plain, "a dependent setting stands further in: {dependent:?}, {plain:?}");
    assert!((planned - dependent).abs() <= px(TOLERANCE), "the row: {planned:?}, a dependent setting: {dependent:?}");
}

/// Covers OPTENV-025 and OPTENV-017: on Environment > General the two rows below the automatic adjustment stand further in than that row, by as much as
/// a dependent setting stands further in than the one it depends on.
#[test]
fn run_when_environment_general_is_shown_should_draw_the_two_rows_below_the_automatic_adjustment_further_in() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let section = OptionsEntry { id: "environment", name: "Environment", parent: None, place: Some(GroupPlace::new(200)), search_words: &[] };
    let registered = shell.shell.context.update(|app| register_options_entry(app, section).and_then(|()| register_environment_general_page(app)));
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let indent = box_start(&mut window, IS_LOUD.name) - box_start(&mut window, IS_ON.name);

    // Act
    shell.run("options.select-page", &[("page", "environment.general")]);
    window.run_until_parked();

    // Assert
    assert_eq!(registered, Ok(()));
    assert!(indent > px(0.0), "a dependent setting stands further in: {indent:?}");
    let above = box_start(&mut window, ROW_ABOVE);
    for row in ROWS_BELOW {
        let further_in = box_start(&mut window, row) - above;
        assert!((further_in - indent).abs() <= px(TOLERANCE), "{row}: {further_in:?} further in, a dependent setting: {indent:?}");
    }
}
