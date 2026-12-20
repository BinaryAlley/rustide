//! Unit tests for [`GroupTree`].

use crate::group_tree::{GroupId, GroupTree, GroupValue, ResultPlace};

/// Returns the result at `position`, which is the only one in the file with that index.
const fn result(position: usize) -> ResultPlace {
    ResultPlace { file: position, index: 0, position }
}

/// Covers FINDFILES-088: a group without results has no row, and neither have those around it, but it keeps the first file for its name.
#[test]
fn into_rows_when_a_group_has_no_results_should_leave_it_out() {
    // Arrange
    let mut tree = GroupTree::default();
    let empty = tree.enter(GroupTree::ROOT, GroupValue::Extension(".txt".to_owned()), 0);
    tree.enter(empty, GroupValue::File(0), 0);
    let shown = tree.enter(GroupTree::ROOT, GroupValue::Extension(".cs".to_owned()), 1);
    let same = tree.enter(GroupTree::ROOT, GroupValue::Extension(".cs".to_owned()), 2);
    tree.add(empty, []);
    tree.add(shown, [result(1), result(2)]);

    // Act
    let (groups, order) = tree.into_rows();

    // Assert
    assert_eq!((shown, order), (same, vec![result(1), result(2)]));
    let rows: Vec<_> = groups.iter().map(|group| (group.id, group.level, group.start, group.count, group.parent)).collect();
    assert_eq!(rows, [(GroupId::Extension(1), 0, 0, 2, None)]);
}

/// Covers FINDFILES-033: results of a folder that come behind a folder in it stay behind that, and the folder counts them all.
#[test]
fn into_rows_when_results_come_behind_a_group_should_leave_them_there() {
    // Arrange
    let mut tree = GroupTree::default();
    let outer = tree.enter(GroupTree::ROOT, GroupValue::Folder(0), 0);
    tree.add(outer, [result(0)]);
    let inner = tree.enter(outer, GroupValue::Folder(1), 1);
    tree.add(inner, [result(1)]);
    tree.add(outer, [result(2)]);

    // Act
    let (groups, order) = tree.into_rows();

    // Assert
    assert_eq!(order, [result(0), result(1), result(2)]);
    let rows: Vec<_> = groups.iter().map(|group| (group.id, group.level, group.start, group.count, group.parent)).collect();
    assert_eq!(rows, [(GroupId::Folder(0), 0, 0, 3, None), (GroupId::Folder(1), 1, 1, 1, Some(0))]);
}
