//! Unit tests for [`BlockList`].

use crate::block_list::BlockList;

/// More items than fit in two blocks.
const COUNT: usize = 1_200;

/// Returns the list of the numbers from 0 up to [`COUNT`].
fn numbers() -> BlockList<usize> {
    let mut list = BlockList::default();
    for number in 0..COUNT {
        list.push(number);
    }
    list
}

#[test]
fn push_when_items_fill_several_blocks_should_keep_them_in_order() {
    // Act
    let list = numbers();

    // Assert
    let items: Vec<usize> = (0..list.length()).filter_map(|index| list.get(index)).copied().collect();
    assert_eq!(items, (0..COUNT).collect::<Vec<_>>());
    assert_eq!((list.last(), list.get(COUNT)), (Some(&(COUNT - 1)), None));
}

#[test]
fn get_mut_when_a_clone_shares_the_item_should_leave_the_clone_as_it_is() {
    // Arrange
    let mut list = numbers();
    let clone = list.clone();

    // Act
    let is_changed = list.get_mut(700).map(|item| *item = 0).is_some();
    let is_past_the_end_changed = list.get_mut(COUNT).is_some();
    list.push(COUNT);

    // Assert
    assert_eq!((is_changed, is_past_the_end_changed), (true, false));
    assert_eq!((list.get(700), list.length()), (Some(&0), COUNT + 1));
    assert_eq!((clone.get(700), clone.length()), (Some(&700), COUNT));
}

#[test]
fn partition_point_when_items_are_in_order_should_return_where_the_condition_ends() {
    // Arrange
    let list = numbers();

    for expected in [0, 1, 511, 512, 513, 1_024, COUNT] {
        // Act
        let found = list.partition_point(|number| *number < expected);

        // Assert
        assert_eq!(found, expected);
    }
    assert_eq!(BlockList::<usize>::default().partition_point(|_| true), 0);
}

#[test]
fn partition_point_in_when_only_a_part_is_in_order_should_look_no_further() {
    // Arrange
    let mut list = numbers();
    (0..COUNT).for_each(|number| list.push(number));

    for (range, expected) in [(COUNT..2 * COUNT, COUNT + 600), (0..COUNT, 600), (0..100, 100), (700..COUNT, 700), (5..5, 5)] {
        // Act
        let found = list.partition_point_in(range.clone(), |number| *number < 600);

        // Assert
        assert_eq!(found, expected, "{range:?}");
    }
}
