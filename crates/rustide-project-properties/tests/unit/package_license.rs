//! Unit tests for [`LicenseKind`].

use super::*;

/// Covers PROJPROP-042: each entry of the list means one way, and what is no entry means none.
#[test]
fn of_when_given_the_value_of_a_choice_should_return_its_kind() {
    // Act
    let kinds = LICENSE_CHOICES.map(|choice| LicenseKind::of(choice.value));

    // Assert
    assert_eq!(kinds, [LicenseKind::None, LicenseKind::Expression, LicenseKind::File]);
    assert_eq!(LicenseKind::of("something else"), LicenseKind::None);
}

/// Covers PROJPROP-042: a package has one license, and other properties have nothing to do with it.
#[test]
fn excluded_properties_when_a_license_is_named_should_return_the_other_ways() {
    // Act
    let (of_file, of_other): (Vec<&str>, Vec<&str>) = (excluded_properties(LICENSE_FILE).collect(), excluded_properties("Title").collect());

    // Assert
    assert_eq!((of_file, of_other), (vec![LICENSE_EXPRESSION, LICENSE_ADDRESS], Vec::new()));
}
