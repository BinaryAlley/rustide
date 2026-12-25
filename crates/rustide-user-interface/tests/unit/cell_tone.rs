//! Unit tests for [`CellTone`].

use rustide_theme::Theme;

use crate::CellTone;

/// Covers TESTEXP-024 and TESTEXP-026: a faded text is dark gray, and near-white like every other text while its row is selected. Covers TESTEXP-022: a
/// warning keeps its color in a selected row. Covers THEMEDARK-701 and DIAGTOOLS-072: so do a value that changed and a link. Covers MEMPROF-041: so do
/// growth and shrinking.
#[test]
fn color_when_the_row_is_selected_should_fade_nothing() {
    // Arrange
    let colors = Theme::dark().colors;
    let cases = [
        (CellTone::Usual, false, None),
        (CellTone::Usual, true, None),
        (CellTone::Faded, false, Some(colors.list_faded_text)),
        (CellTone::Faded, true, None),
        (CellTone::Warning, false, Some(colors.list_warning_text)),
        (CellTone::Warning, true, Some(colors.list_warning_text)),
        (CellTone::Changed, false, Some(colors.changed_value_text)),
        (CellTone::Changed, true, Some(colors.changed_value_text)),
        (CellTone::Link, false, Some(colors.link_text)),
        (CellTone::Link, true, Some(colors.link_text)),
        (CellTone::Grown, false, Some(colors.change_mark_deleted)),
        (CellTone::Grown, true, Some(colors.change_mark_deleted)),
        (CellTone::Shrunk, false, Some(colors.change_mark_added)),
        (CellTone::Shrunk, true, Some(colors.change_mark_added)),
    ];

    for (tone, is_row_selected, expected) in cases {
        // Act
        let color = tone.color(is_row_selected, &colors);

        // Assert
        assert_eq!(color, expected, "case: {tone:?}, selected: {is_row_selected}");
    }
}
