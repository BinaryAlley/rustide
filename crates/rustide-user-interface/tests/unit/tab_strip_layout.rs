//! Unit tests for [`TabStripLayout`].

use crate::{
    TabLayout,
    tab_strip_layout::{StripRoom, TabSlot, TabStripLayout},
};

/// Returns `count` unpinned tabs, each `width` wide.
fn unpinned(count: usize, width: f32) -> Vec<TabSlot> {
    vec![TabSlot { width, is_pinned: false }; count]
}

/// Returns the room of a strip whose rows are `row_width` wide, with 30 px of buttons and 4 px gaps.
const fn room(row_width: f32) -> StripRoom {
    StripRoom { row_width, end_buttons: 30.0, gap: 4.0 }
}

#[test]
fn new_when_there_are_no_tabs_should_have_no_rows() {
    // Act
    let layout = TabStripLayout::new(&[], room(500.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout, TabStripLayout::default());
}

#[test]
fn new_when_every_tab_fits_in_one_row_should_show_them_all_in_order() {
    // Arrange
    let tabs = unpinned(3, 100.0);

    // Act
    let layout = TabStripLayout::new(&tabs, room(500.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1, 2]]);
    assert_eq!(layout.hidden, Vec::<usize>::new());
}

#[test]
fn new_when_tabs_do_not_fit_in_one_row_should_hide_the_last_ones() {
    // Arrange
    let tabs = unpinned(5, 100.0);

    // Act
    let layout = TabStripLayout::new(&tabs, room(340.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1, 2]], "DOCWELL-017: three tabs and the gaps fit before the buttons");
    assert_eq!(layout.hidden, vec![3, 4]);
}

#[test]
fn new_when_even_the_first_tab_is_too_wide_should_still_show_it() {
    // Arrange
    let tabs = unpinned(2, 400.0);

    // Act
    let layout = TabStripLayout::new(&tabs, room(100.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout.rows, vec![vec![0]]);
    assert_eq!(layout.hidden, vec![1]);
}

#[test]
fn new_when_several_rows_are_wanted_should_fill_rows_in_order_and_hide_nothing() {
    // Arrange
    let tabs = unpinned(5, 100.0);

    // Act
    let layout = TabStripLayout::new(&tabs, room(320.0), TabLayout::MultipleRows);

    // Assert
    assert_eq!(layout.hidden, Vec::<usize>::new(), "DOCWELL-034: every tab is shown");
    assert_eq!(layout.rows.concat(), vec![0, 1, 2, 3, 4], "DOCWELL-035: tabs keep their order");
    assert_eq!(layout.rows.first(), Some(&vec![0, 1, 2]), "DOCWELL-035: a row takes as many tabs as fit");
    assert!(layout.rows.len() > 1);
}

#[test]
fn new_when_the_last_row_has_no_room_for_the_buttons_should_start_another_row() {
    // Arrange
    let tabs = unpinned(6, 100.0);

    // Act
    let layout = TabStripLayout::new(&tabs, room(320.0), TabLayout::MultipleRows);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1, 2], vec![3, 4], vec![5]], "DOCWELL-035: the buttons sit at the end of the last row");
}

#[test]
fn new_when_several_rows_and_pinned_tabs_should_give_the_pinned_tabs_their_own_row() {
    // Arrange
    let mut tabs = vec![TabSlot { width: 100.0, is_pinned: true }; 2];
    tabs.extend(unpinned(3, 50.0));

    // Act
    let layout = TabStripLayout::new(&tabs, room(500.0), TabLayout::MultipleRows);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1], vec![2, 3, 4]], "DOCWELL-027: pinned tabs first, in a row of their own");
}

#[test]
fn new_when_one_row_and_pinned_tabs_should_never_hide_a_pinned_tab_before_an_unpinned_one() {
    // Arrange
    let mut tabs = vec![TabSlot { width: 100.0, is_pinned: true }; 2];
    tabs.extend(unpinned(3, 100.0));

    // Act
    let layout = TabStripLayout::new(&tabs, room(300.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1]], "DOCWELL-026");
    assert_eq!(layout.hidden, vec![2, 3, 4]);
}
