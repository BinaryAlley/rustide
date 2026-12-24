//! Unit tests for [`ToolbarFit`].

use gpui::px;

use crate::toolbar_fit::{BoxWidth, EntryWidth, ToolbarFit};

/// How wide the mark is.
const MARK: f32 = 20.0;

/// Returns entries as wide as `widths` say; those that are 5 wide are separators.
fn entries(widths: &[f32]) -> Vec<EntryWidth> {
    widths.iter().map(|width| EntryWidth { width: px(*width), is_separator: *width <= 5.0 }).collect()
}

/// Covers SETOOL-022: which entries are shown, how wide the search box is, and whether the mark is there.
#[test]
fn new_when_the_room_gets_narrower_should_leave_entries_out_from_the_right_and_the_search_box_last() {
    // Arrange
    let plain = entries(&[20.0, 5.0, 20.0, 20.0]);
    let search_box = Some(BoxWidth { least: px(40.0), wanted: px(100.0) });
    let cases = [
        ("everything fits exactly", None, 65.0, (4, None, false)),
        ("one is left out", None, 64.0, (1, None, true)),
        ("no separator at the end", None, 45.0, (1, None, true)),
        ("only the mark", None, 39.0, (0, None, true)),
        ("less room than the mark", None, 10.0, (0, None, true)),
        ("the box as wide as wanted", search_box, 300.0, (4, Some(100.0), false)),
        ("the box shrinks first", search_box, 125.0, (4, Some(60.0), false)),
        ("then buttons go", search_box, 104.0, (1, Some(64.0), true)),
        ("the box stays longest", search_box, 60.0, (0, Some(40.0), true)),
        ("the box goes last", search_box, 59.0, (0, None, true)),
    ];

    for (case, end, room, (shown_count, box_width, has_mark)) in cases {
        // Act
        let fit = ToolbarFit::new(&plain, end, px(MARK), px(room));

        // Assert
        assert_eq!(fit, ToolbarFit { shown_count, box_width: box_width.map(px), has_mark }, "case: {case}");
    }
}

/// Covers SETOOL-022: when only the separator before the search box has no place, nothing is hidden that the mark could show.
#[test]
fn new_when_only_a_separator_does_not_fit_should_have_no_mark() {
    // Arrange
    let ending_with_separator = entries(&[20.0, 5.0]);
    let search_box = Some(BoxWidth { least: px(1.0), wanted: px(1.0) });

    // Act
    let fit = ToolbarFit::new(&ending_with_separator, search_box, px(2.0), px(24.0));

    // Assert
    assert_eq!(fit, ToolbarFit { shown_count: 1, box_width: Some(px(1.0)), has_mark: false });
}

/// Covers SETOOL-022: more room never shows less, and what is shown has a place beside the mark.
#[test]
fn new_when_there_is_more_room_should_not_show_fewer_entries() {
    // Arrange
    let widths = [20.0, 5.0, 20.0, 20.0, 5.0, 60.0, 5.0, 20.0];
    let measured = entries(&widths);
    let rooms: Vec<f32> = (0_u8..=200).map(f32::from).collect();

    // Act
    let fits: Vec<ToolbarFit> = rooms.iter().map(|room| ToolbarFit::new(&measured, None, px(MARK), px(*room))).collect();

    // Assert
    assert!(fits.is_sorted_by_key(|fit| fit.shown_count), "{fits:?}");
    for (fit, room) in fits.iter().zip(rooms) {
        let mark = if fit.has_mark { MARK } else { 0.0 };
        let shown_width: f32 = widths.iter().take(fit.shown_count).sum();
        assert!(fit.shown_count == 0 || shown_width + mark <= room, "room: {room}, {fit:?}");
    }
}
