//! Unit tests for what the view works out from the rows. How it is drawn is tested in `tests/integration`.

use super::*;
use crate::{page_content::Variation, property_table::find_row};

/// Returns the row `id` in `section` of `category`, with the only value `written`.
fn shown(section: SectionName, id: &str, written: &str) -> ShownRow {
    let cell = PropertyCell { place: CellPlace::default(), written: written.to_owned(), result: None, is_set: false, origin: None };
    ShownRow {
        category: section.0,
        section: section.1,
        row: find_row(id).expect("the table has the row"),
        cells: vec![cell],
        variation: Variation::default(),
        can_vary_by_platform: false,
        lock: None,
        note: None,
    }
}

/// Covers PROJPROP-010: the navigation has each section once, with its number.
#[test]
fn section_counts_when_rows_share_sections_should_count_them() {
    // Arrange
    let (first, second) = (("Application", "General"), ("Build", "General"));
    let rows = [shown(first, "output-type", "Exe"), shown(second, "nullable", ""), shown(second, "unsafe-code", "")];

    // Act
    let (names, counts) = (section_names(&rows), section_counts(&rows));

    // Assert
    assert_eq!(names, [first, second]);
    assert_eq!(counts, BTreeMap::from([(first, 1), (second, 2)]));
}

/// Covers PROJPROP-032: both what Rustide writes and what others write is checked.
#[test]
fn is_checked_when_a_value_says_yes_in_any_way_should_return_true() {
    // Arrange
    let checked = |id: &str, written: &str| {
        let row = shown(("Build", "General"), id, written);
        row.cells.first().is_some_and(|cell| is_checked(row.row, cell))
    };

    // Act
    let values = [checked("unsafe-code", "True"), checked("unsafe-code", ""), checked("implicit-usings", "enable"), checked("implicit-usings", "true")];

    // Assert
    assert_eq!((values, checked("nullable", "enable")), ([true, false, true, true], false));
}

/// Covers PROJPROP-024: a value that cannot vary has only the way back to its default.
#[test]
fn gear_menu_when_a_value_cannot_vary_should_disable_the_first_three_rows() {
    // Arrange
    let enabled = |shown: &ShownRow| -> Vec<bool> {
        let rows = gear_menu(shown, "River.Gate.csproj").into_iter().filter_map(|item| match item {
            MenuItem::CommandRow(row) => Some(row.is_available),
            _ => None,
        });
        rows.collect()
    };
    let mut fixed = shown(("Application", "General"), "assembly-name", "River");
    fixed.cells.iter_mut().for_each(|cell| cell.is_set = true);

    // Act
    let (of_fixed, of_varying) = (enabled(&fixed), enabled(&shown(("Build", "General"), "nullable", "")));

    // Assert
    assert_eq!(of_fixed, [false, false, false, true]);
    assert_eq!(of_varying, [true, true, false, false]);
}
