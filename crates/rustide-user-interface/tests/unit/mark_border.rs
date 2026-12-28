//! Unit tests for [`MarkBorder`].

use crate::MarkBorder;

#[test]
fn map_when_called_should_convert_the_color_and_keep_the_kind_of_line() {
    for (border, expected) in [(MarkBorder::Solid(2), MarkBorder::Solid(4)), (MarkBorder::Dashed(2), MarkBorder::Dashed(4))] {
        // Act
        let mapped = border.map(|color| color * 2);

        // Assert
        assert_eq!((mapped, mapped.color()), (expected, 4));
    }
}
