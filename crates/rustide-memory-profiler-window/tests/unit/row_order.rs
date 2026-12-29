//! Unit tests for [`TreeOrder`].

use rustide_user_interface::RowExpansion;

use crate::{
    row_order::{RowOrder, TreeOrder},
    table_rows::RowKey,
};

/// Returns a tree with the open group 0, in which are the closed group 1 and the type 7, and the type 8 beside it.
fn tree() -> TreeOrder {
    let expansion = |key| match key {
        RowKey::Group(0) => RowExpansion::Expanded,
        RowKey::Group(_) => RowExpansion::Collapsed,
        RowKey::Program(_)
        | RowKey::Total
        | RowKey::Type(_)
        | RowKey::Object(_)
        | RowKey::Compared(_)
        | RowKey::Generation(_)
        | RowKey::Node(_)
        | RowKey::Step(_)
        | RowKey::Similar(_) => RowExpansion::None,
    };
    let children = |key| if key == RowKey::Group(0) { vec![RowKey::Group(1), RowKey::Type(7)] } else { vec![RowKey::Type(9)] };
    TreeOrder::new(vec![RowKey::Group(0), RowKey::Type(8)], expansion, children)
}

/// Covers MEMPROF-061: the rows below an open one stand behind it, one level deeper, and those of a closed one are not there.
#[test]
fn new_when_a_row_is_open_should_list_what_is_below_it() {
    // Act
    let tree = tree();

    // Assert
    let rows: Vec<_> = (0..5).filter_map(|place| tree.row(place)).map(|row| (row.key, row.level)).collect();
    assert_eq!(rows, [(RowKey::Group(0), 0), (RowKey::Group(1), 1), (RowKey::Type(7), 1), (RowKey::Type(8), 0)]);
}

/// Covers MEMPROF-069: Left goes to the row above, which the outermost rows do not have.
#[test]
fn parent_of_when_a_row_is_below_another_should_find_that() {
    // Arrange
    let tree = tree();

    // Act
    let parents = [RowKey::Type(7), RowKey::Type(8), RowKey::Type(9)].map(|key| tree.parent_of(key));

    // Assert
    assert_eq!(parents, [Some(RowKey::Group(0)), None, None]);
}

/// Covers MEMPROF-061: the selected row is found again by its key.
#[test]
fn place_of_when_the_rows_are_a_tree_should_tell_rows_of_different_kinds_with_the_same_number_apart() {
    // Arrange
    let order = RowOrder::Tree(tree());

    // Act
    let places = (order.place_of(RowKey::Group(1), 1), order.place_of(RowKey::Type(1), 1), order.count());

    // Assert
    assert_eq!(places, (Some(1), None, 4));
}
