//! Unit tests for the table of the rows.

use std::collections::BTreeSet;

use super::*;

/// Covers PROJPROP-040 to PROJPROP-042.
#[test]
fn categories_when_read_should_have_the_order_of_the_navigation_and_no_empty_section() {
    // Act
    let names = CATEGORIES.map(|category| category.name);

    // Assert
    assert_eq!(names, ["Application", "Global Usings", "Build", "Package"]);
    assert!(CATEGORIES.iter().all(|category| !category.sections.is_empty() && category.sections.iter().all(|section| !section.rows.is_empty())));
}

/// Covers PROJPROP-050: commands name a row by its identifier, so no two may share one.
#[test]
fn all_rows_when_read_should_have_identifiers_and_names_of_their_own() {
    // Arrange
    let count = all_rows().count();

    // Act
    let identifiers: BTreeSet<&str> = all_rows().map(|(.., row)| row.id).collect();
    let names: BTreeSet<&str> = all_rows().map(|(.., row)| row.name).collect();

    // Assert
    assert_eq!((identifiers.len(), names.len()), (count, count));
    assert!(all_rows().all(|(.., row)| !row.description.is_empty()));
}

/// Covers PROJPROP-044: what a list shows for an empty value is one of its entries.
#[test]
fn all_rows_when_a_list_has_a_value_for_nothing_should_have_an_entry_for_it() {
    // Act
    let mut wrong = all_rows().filter_map(|(.., row)| match (row.control, row.when_empty) {
        (RowControl::List(choices), Some(value)) => (!choices.iter().any(|choice| choice.value == value)).then_some(row.id),
        _ => None,
    });

    // Assert
    assert_eq!(wrong.next(), None);
}

/// Covers PROJPROP-044: the versions of .NET have their names, also the one that is newest today.
#[test]
fn find_row_when_it_is_the_target_framework_should_name_the_newest_version_first() {
    // Act
    let row = find_row("target-framework").expect("the row is in the table");

    // Assert
    let RowControl::List(choices) = row.control else { panic!("the versions are a list") };
    assert_eq!(choices.first().map(|choice| (choice.value, choice.label)), Some(("net11.0", ".NET 11.0")));
}

/// Covers PROJPROP-050.
#[test]
fn find_row_when_a_row_is_named_in_any_way_should_return_it() {
    // Act
    let found = ["optimize-code", "OPTIMIZE CODE", "optimize", "Optimize"].map(|name| find_row(name).map(|row| row.id));

    // Assert
    assert_eq!(found, [Some("optimize-code"); 4]);
}

/// Covers PROJPROP-050: a property without a row is not changed by the way.
#[test]
fn find_row_when_nothing_has_the_name_should_return_none() {
    // Act
    let found = ["", "SignAssembly", "optimize-code "].map(|name| find_row(name).map(|row| row.id));

    // Assert
    assert_eq!(found, [None; 3]);
}
