//! Unit tests for [`DescriptionWidths`].

use std::sync::Arc;

use gpui::px;
use rustide_host_protocol::OfferedProjectKind;
use rustide_user_interface::ListRows as _;

use crate::{description_widths::DescriptionWidths, fixtures::offered_kind, kind_filters::KindFilters, kind_rows::KindRows, kind_search::KindSearch};

/// Returns rows with these descriptions.
fn rows(descriptions: &[&str]) -> KindRows {
    let kind = |text: &&str| OfferedProjectKind { description: Some((*text).to_owned()), ..offered_kind("river", None) };
    KindRows::new(&descriptions.iter().map(kind).collect::<Vec<_>>())
}

/// Covers NEWPROJ-012: drawing again measures nothing, another search measures only what was not measured yet, and another font or list everything.
#[test]
fn widest_when_asked_again_should_measure_only_what_is_new() {
    // Arrange
    let all = rows(&["a", "bbb", "bb"]);
    let mut found = all.clone();
    found.show(&Arc::new(KindSearch::new("bb")), &KindFilters::none());
    let (small, large) = (("River", px(12.0)), ("River", px(24.0)));
    let steps = [
        ("the first time", &found, small, 2, px(3.0)),
        ("drawn again", &found, small, 0, px(3.0)),
        ("all of them", &all, small, 1, px(3.0)),
        ("another font", &all, large, 3, px(3.0)),
        ("other kinds", &rows(&["cccc"]), large, 1, px(4.0)),
        ("no kinds", &KindRows::default(), large, 0, px(0.0)),
    ];
    let mut widths = DescriptionWidths::default();

    for (case, shown, font, expected_count, expected) in steps {
        let mut count = 0;

        // Act
        let widest = widths.widest(shown, font, |text| {
            count += 1;
            text.chars().map(|_| px(1.0)).sum()
        });

        // Assert
        assert_eq!((count, widest), (expected_count, expected), "case: {case}");
    }
    assert_eq!(found.row_count(), 2);
}
