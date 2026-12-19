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

/// Covers DOCWELL-027 with the setting off.
#[test]
fn new_when_several_rows_and_pinned_tabs_should_go_on_with_the_unpinned_tabs_in_the_same_row() {
    // Arrange
    let mut tabs = vec![TabSlot { width: 100.0, is_pinned: true }; 2];
    tabs.extend(unpinned(4, 100.0));

    // Act
    let layout = TabStripLayout::new(&tabs, room(320.0), TabLayout::MultipleRows);

    // Assert
    assert_eq!(layout.rows, vec![vec![0, 1, 2], vec![3, 4], vec![5]], "the last row has no room for a third tab and the buttons");
    assert_eq!(layout.hidden, Vec::<usize>::new());
}

#[test]
fn with_pinned_row_when_several_rows_and_pinned_tabs_should_give_the_pinned_tabs_their_own_row() {
    // Arrange
    let mut tabs = vec![TabSlot { width: 100.0, is_pinned: true }; 2];
    tabs.extend(unpinned(3, 50.0));

    // Act
    let layout = TabStripLayout::with_pinned_row(&tabs, room(500.0), TabLayout::MultipleRows);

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

/// A case of how pinned and unpinned tabs fill the rows: its name, how many tabs are pinned and how many are not, the layout, and the rows and the hidden tabs
/// that are expected.
type PinnedRowCase = (&'static str, usize, usize, TabLayout, Vec<Vec<usize>>, Vec<usize>);

/// Covers DOCWELL-027 with the setting on: what is in which row, and what is hidden, when tabs of 100 px stand in rows of 320 px, of which the last keeps
/// 30 px for the buttons.
#[test]
fn with_pinned_row_when_tabs_are_pinned_should_fill_the_rows_of_the_pinned_and_the_unpinned_ones_apart() {
    // Arrange
    let cases: [PinnedRowCase; 8] = [
        ("one row, all fit", 1, 2, TabLayout::SingleRow, vec![vec![0], vec![1, 2]], vec![]),
        ("one row, the first has no buttons", 3, 3, TabLayout::SingleRow, vec![vec![0, 1, 2], vec![3, 4]], vec![5]),
        ("one row, both too long", 4, 3, TabLayout::SingleRow, vec![vec![0, 1, 2], vec![4, 5]], vec![3, 6]),
        ("one row, only pinned tabs, above no empty row", 3, 0, TabLayout::SingleRow, vec![vec![0, 1]], vec![2]),
        ("one row, no pinned tabs", 0, 3, TabLayout::SingleRow, vec![vec![0, 1]], vec![2]),
        ("several rows, the pinned ones go on in a second", 4, 1, TabLayout::MultipleRows, vec![vec![0, 1, 2], vec![3], vec![4]], vec![]),
        ("several rows, only pinned tabs", 3, 0, TabLayout::MultipleRows, vec![vec![0, 1], vec![2]], vec![]),
        ("several rows, no pinned tabs", 0, 3, TabLayout::MultipleRows, vec![vec![0, 1], vec![2]], vec![]),
    ];

    for (case, pinned_count, unpinned_count, layout, rows, hidden) in cases {
        let mut tabs = vec![TabSlot { width: 100.0, is_pinned: true }; pinned_count];
        tabs.extend(unpinned(unpinned_count, 100.0));

        // Act
        let laid_out = TabStripLayout::with_pinned_row(&tabs, room(320.0), layout);

        // Assert
        assert_eq!(laid_out, TabStripLayout { rows, hidden }, "case: {case}");
    }
}

#[test]
fn with_pinned_row_when_there_are_no_tabs_should_have_no_rows() {
    // Act
    let layout = TabStripLayout::with_pinned_row(&[], room(500.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout, TabStripLayout::default());
}

/// Covers DOCWELL-027: each row shows at least its first tab, however narrow the strip is.
#[test]
fn with_pinned_row_when_even_the_first_tabs_are_too_wide_should_still_show_one_in_each_row() {
    // Arrange
    let mut tabs = vec![TabSlot { width: 400.0, is_pinned: true }; 2];
    tabs.extend(unpinned(2, 400.0));

    // Act
    let layout = TabStripLayout::with_pinned_row(&tabs, room(100.0), TabLayout::SingleRow);

    // Assert
    assert_eq!(layout.rows, vec![vec![0], vec![2]]);
    assert_eq!(layout.hidden, vec![1, 3]);
}
