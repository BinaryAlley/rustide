//! Unit tests for [`DocumentGroups`] (specs/shell/document-well.md, DOCWELL-077 to DOCWELL-083).

use crate::{
    SplitAxis,
    document_groups::{DocumentGroupId, DocumentGroups},
};

/// Returns the share of each group in thousandths, in their order.
fn thousandths(groups: &DocumentGroups) -> Vec<String> {
    groups.ids().map(|id| format!("{:.0}", groups.share(id) * 1_000.0)).collect()
}

#[test]
fn part_when_a_group_was_parted_before_should_halve_only_its_room_and_stand_right_after_it() {
    // Arrange
    let mut groups = DocumentGroups::default();
    let first = groups.first();
    let last = groups.part(first, SplitAxis::Row).expect("one group can be parted in either direction");

    // Act
    let middle = groups.part(first, SplitAxis::Row).expect("the groups stand side by side");

    // Assert
    assert_eq!(groups.ids().collect::<Vec<_>>(), [first, middle, last]);
    assert_eq!(thousandths(&groups), ["250", "250", "500"]);
}

#[test]
fn part_when_the_groups_stand_the_other_way_should_change_nothing() {
    // Arrange
    let mut groups = DocumentGroups::default();
    let first = groups.first();
    let below = groups.part(first, SplitAxis::Column);

    // Act
    let added = groups.part(first, SplitAxis::Row);

    // Assert
    assert_eq!((added, groups.axis(), groups.ids().count()), (None, Some(SplitAxis::Column), 2));
    assert_eq!(groups.neighbor(first, true), below);
    assert!(!groups.can_part_along(SplitAxis::Row) && groups.can_part_along(SplitAxis::Column));
}

#[test]
fn retain_when_a_group_goes_should_share_its_room_by_the_sizes_of_the_others() {
    // Arrange
    let mut groups = DocumentGroups::default();
    groups.arrange(SplitAxis::Row, &[0.6, 0.2, 0.2]);
    let [first, middle, last] = groups.ids().collect::<Vec<_>>().try_into().expect("three groups were arranged");

    // Act
    groups.retain(|id| id != last);

    // Assert
    assert_eq!(groups.ids().collect::<Vec<_>>(), [first, middle]);
    assert_eq!(thousandths(&groups), ["750", "250"]);
}

#[test]
fn retain_when_no_group_is_kept_should_leave_one_with_all_the_room() {
    // Arrange
    let mut groups = DocumentGroups::default();
    groups.arrange(SplitAxis::Column, &[0.5, 0.5]);

    // Act
    groups.retain(|_| false);

    // Assert
    assert_eq!((groups.axis(), thousandths(&groups)), (None, vec!["1000".to_owned()]));
    assert!(groups.can_part_along(SplitAxis::Row), "one group can be parted in either direction again");
}

#[test]
fn arrange_when_there_are_several_groups_should_change_nothing() {
    // Arrange
    let mut groups = DocumentGroups::default();
    groups.arrange(SplitAxis::Row, &[0.5, 0.5]);
    let before: Vec<DocumentGroupId> = groups.ids().collect();

    // Act
    groups.arrange(SplitAxis::Column, &[0.2, 0.3, 0.5]);

    // Assert
    assert_eq!((groups.ids().collect::<Vec<_>>(), groups.axis()), (before, Some(SplitAxis::Row)));
}

#[test]
fn neighbor_when_there_is_none_in_that_direction_should_return_none() {
    // Arrange
    let mut groups = DocumentGroups::default();
    let first = groups.first();
    let second = groups.part(first, SplitAxis::Row).expect("one group can be parted in either direction");

    // Act
    let neighbors = [(first, false), (first, true), (second, false), (second, true)].map(|(id, is_forward)| groups.neighbor(id, is_forward));

    // Assert
    assert_eq!(neighbors, [None, Some(second), Some(first), None]);
}
