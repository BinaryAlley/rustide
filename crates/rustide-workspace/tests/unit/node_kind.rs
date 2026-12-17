//! Unit tests for [`NodeKind`] and [`DependencyGroupKind`].

use crate::DependencyGroupKind;

#[test]
fn label_when_called_should_return_the_group_name_shown_in_the_tree() {
    // Arrange
    let cases = [
        (DependencyGroupKind::Analyzers, "Analyzers"),
        (DependencyGroupKind::Frameworks, "Frameworks"),
        (DependencyGroupKind::Packages, "Packages"),
        (DependencyGroupKind::Projects, "Projects"),
    ];

    for (group, expected) in cases {
        // Act
        let label = group.label();

        // Assert
        assert_eq!(label, expected);
    }
}

#[test]
fn cmp_when_groups_are_in_display_order_should_put_each_before_the_next() {
    // Arrange
    let groups = [DependencyGroupKind::Analyzers, DependencyGroupKind::Frameworks, DependencyGroupKind::Packages, DependencyGroupKind::Projects];

    // Act
    let is_ascending = groups.windows(2).all(|pair| pair.first() < pair.get(1));

    // Assert
    assert!(is_ascending);
}
