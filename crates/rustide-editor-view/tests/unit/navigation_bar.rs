//! Unit tests for the navigation bar's helpers: the order of rows, the visible rows and the boxes' names (DOCWELL-042, DOCWELL-046).

use std::cmp::Ordering;

use rustide_language::Accessibility;
use rustide_theme::Theme;

use crate::navigation_bar::{NavigationBox, NavigationChoice, NavigationEntry, compare_names, first_row_showing, max_visible_rows, opening_first_row};

/// Covers DOCWELL-046: names sort ignoring case, with punctuation before digits before letters.
#[test]
fn compare_names_when_names_differ_in_case_or_kind_should_order_punctuation_then_digits_then_letters() {
    // Arrange
    let cases = [
        ("_contributors", "AddAlbum", Ordering::Less),
        ("AddAlbum", "Albums", Ordering::Less),
        ("Albums", "Aliases", Ordering::Less),
        ("Aliases", "Area", Ordering::Less),
        ("Area", "Artist", Ordering::Less),
        ("Artist", "BeginArea", Ordering::Less),
        ("Contributors", "Country", Ordering::Less),
        ("Country", "Create", Ordering::Less),
        ("_first", "_genres", Ordering::Less),
        ("value1", "value2", Ordering::Less),
        ("9lives", "Alpha", Ordering::Less),
        ("Albums", "albums", Ordering::Equal),
        ("_", "", Ordering::Greater),
    ];

    for (first, second, expected) in cases {
        // Act
        let ordering = compare_names(first, second);

        // Assert
        assert_eq!(ordering, expected, "{first:?} against {second:?}");
    }
}

/// Covers DOCWELL-046: the list shows at most 17 rows.
#[test]
fn max_visible_rows_when_theme_is_dark_should_fit_in_the_lists_greatest_height() {
    // Arrange
    let theme = Theme::dark();
    let row = theme.metrics.navigation_list_row_height.get();
    let height = theme.metrics.navigation_list_max_height.get();

    // Act
    let rows = max_visible_rows(&theme);

    // Assert
    let filled = f32::from(u16::try_from(rows).unwrap_or(u16::MAX)) * row;
    assert!(filled < height && filled + row > height, "{rows} rows take {filled} of {height}");
}

/// Covers DOCWELL-046: scrolling shows the highlighted row with as little movement as it needs.
#[test]
fn first_row_showing_when_a_row_is_out_of_view_should_scroll_just_enough_to_show_it() {
    // Arrange
    let cases = [
        ("highlight inside the view", Some(3), 0, 5, 20, 0),
        ("highlight below the view", Some(8), 0, 5, 20, 4),
        ("highlight above the view", Some(1), 6, 5, 20, 1),
        ("no highlight", None, 6, 5, 20, 6),
        ("first row past the end", None, 100, 5, 20, 15),
        ("no rows at all", Some(0), 0, 5, 0, 0),
    ];

    for (case, highlight, first_row, visible, total, expected) in cases {
        // Act
        let first = first_row_showing(highlight, first_row, visible, total);

        // Assert
        assert_eq!(first, expected, "{case}");
    }
}

/// Covers DOCWELL-046: the list opens with its first row at the top.
#[test]
fn opening_first_row_when_the_first_row_is_shown_should_be_zero() {
    // Arrange
    let cases = [(Some(0), 5, 20, 0), (Some(19), 5, 20, 15), (None, 5, 20, 0), (Some(4), 5, 20, 0)];

    for (highlight, visible, total, expected) in cases {
        // Act
        let first = opening_first_row(highlight, visible, total);

        // Assert
        assert_eq!(first, expected, "highlight {highlight:?} of {total} with {visible} visible");
    }
}

/// Covers DOCWELL-042 and DOCWELL-048: each box has its state name, argument name, selector and tooltip.
#[test]
fn navigation_box_when_named_should_round_trip_and_know_its_selector() {
    // Arrange
    let cases = [
        (NavigationBox::Project, "project", "navigation-box-project", 0),
        (NavigationBox::Type, "type", "navigation-box-type", 1),
        (NavigationBox::Member, "member", "navigation-box-member", 2),
    ];

    for (kind, name, selector, index) in cases {
        // Assert
        assert_eq!(kind.name(), name);
        assert_eq!(NavigationBox::from_name(name), Some(kind));
        assert_eq!(kind.selector(), selector);
        assert_eq!(kind.style_index(), index);
        assert_ne!(kind.tooltip(), "");
    }
    assert_eq!(NavigationBox::from_name("other"), None);
}

/// Covers DOCWELL-048: the box and list state entries have their named fields.
#[test]
fn navigation_entry_when_written_as_state_should_name_its_box_and_list_fields() {
    // Arrange
    let entry = NavigationEntry {
        text: "AddAlbum(Album album)".to_owned(),
        sort_name: "AddAlbum".to_owned(),
        kind: "method",
        accessibility: Accessibility::Private,
        icon: "completion-method",
        has_overlay: true,
        choice: NavigationChoice::Caret(rustide_text::ByteOffset::new(4)),
    };

    // Act
    let box_value = entry.box_value();
    let list_value = entry.list_value();

    // Assert
    assert_eq!(box_value.get("name").and_then(serde_json::Value::as_str), Some("AddAlbum(Album album)"));
    assert_eq!(list_value.get("text").and_then(serde_json::Value::as_str), Some("AddAlbum(Album album)"));
    assert_eq!(box_value.get("accessibility").and_then(serde_json::Value::as_str), Some("private"));
    assert_eq!(list_value.get("icon").and_then(serde_json::Value::as_str), Some("completion-method"));
}
