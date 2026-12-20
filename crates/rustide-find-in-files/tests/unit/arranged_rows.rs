//! Unit tests for [`ArrangedRows`].

use crate::{
    arranged_rows::{ArrangedRow, ArrangedRows},
    group_tree::{GroupId, GroupTree, GroupValue, ResultPlace},
};

/// Returns the rows of a folder with the results 0 and 2, between which a folder with the result 1 stands, of five results. Behind them stands the result 4,
/// which is in no group.
fn rows() -> ArrangedRows {
    let result = |position: usize| ResultPlace { file: position / 4, index: position % 4, position };
    let mut tree = GroupTree::default();
    let outer = tree.enter(GroupTree::ROOT, GroupValue::Folder(0), 0);
    tree.add(outer, [result(0)]);
    let inner = tree.enter(outer, GroupValue::Folder(1), 0);
    tree.add(inner, [result(1)]);
    tree.add(outer, [result(2)]);
    tree.add(GroupTree::ROOT, [result(4)]);
    ArrangedRows::new(tree, 5)
}

#[test]
fn at_when_asked_for_each_row_should_return_the_groups_and_the_results_with_their_levels() {
    // Arrange
    let rows = rows();

    // Act
    let found: Vec<String> = (0..9)
        .map_while(|row| rows.at(row))
        .map(|row| match row {
            ArrangedRow::Group(group) => format!("{:?}", group.id),
            ArrangedRow::Result(result, level) => format!("{} in {level}", result.position),
        })
        .collect();

    // Assert
    assert_eq!(found, ["Folder(0)", "0 in 1", "Folder(1)", "1 in 2", "2 in 1", "4 in 0"]);
    assert_eq!((rows.row_count(), [GroupId::Folder(0), GroupId::Folder(1), GroupId::File(1)].map(|id| rows.group_row(id))), (6, [Some(0), Some(2), None]));
    assert_eq!([0, 1, 2, 3, 4, 5].map(|position| rows.result_row(position)), [Some(1), Some(3), Some(4), None, Some(5), None]);
}

#[test]
fn result_in_or_behind_when_asked_for_each_row_should_return_the_next_result() {
    // Arrange
    let rows = rows();

    // Act
    let results: Vec<usize> = (0..=rows.row_count()).map(|row| rows.result_in_or_behind(row)).collect();

    // Assert
    assert_eq!(results, [0, 0, 1, 1, 2, 3, 4]);
    assert_eq!([0, 3, 4].map(|position| rows.same_file_around(position)), [0..3, 3..4, 4..4]);
    assert_eq!(ArrangedRows::default().row_count(), 0);
}
