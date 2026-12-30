//! Unit tests for [`PossibleChanges`].

use std::cell::Cell;

use super::*;

/// Covers NUGET-102: what the buttons can do is found out once, and again only when the packages, the checks or the selection are others.
#[test]
fn answer_when_nothing_has_changed_should_not_be_found_out_again() {
    // Arrange
    let possible = PossibleChanges::default();
    let first = ChangeBasis { packages: Some(Arc::default()), checked: Arc::default(), selected: Some(("Alpha".to_owned(), None)) };
    let with_check = ChangeBasis { checked: Arc::new(BTreeSet::from([1])), ..first.clone() };
    let with_version = ChangeBasis { selected: Some(("Alpha".to_owned(), Some("1.2.0".to_owned()))), ..with_check.clone() };
    let with_packages = ChangeBasis { packages: Some(Arc::default()), ..with_version.clone() };
    let without_packages = ChangeBasis { packages: None, ..with_version.clone() };
    let count = Cell::new(0_u32);
    let found_out_after = |basis: &ChangeBasis| {
        let can_install = basis.selected.as_ref().is_some_and(|(_, version)| version.is_some());
        let answer = possible.answer(basis.clone(), || {
            count.set(count.get().saturating_add(1));
            ButtonAnswer { can_install, can_uninstall: false }
        });
        (answer.can_install, count.get())
    };

    // Act
    let answers =
        [&first, &first, &with_check, &with_check, &with_version, &with_version, &with_packages, &with_packages, &without_packages].map(found_out_after);

    // Assert
    let expected = [(false, 1), (false, 1), (false, 2), (false, 2), (true, 3), (true, 3), (true, 4), (true, 4), (true, 5)];
    assert_eq!(answers, expected);
}
