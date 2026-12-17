//! Unit tests for icon asset paths.

use crate::icon_asset_path;

#[test]
fn icon_asset_path_when_scale_differs_should_pick_the_smallest_size_that_is_large_enough() {
    // Arrange
    let cases = [(1.0, 16), (1.25, 20), (1.5, 24), (1.75, 32), (2.0, 32), (3.0, 48), (4.0, 48)];

    for (scale_factor, size) in cases {
        // Act
        let path = icon_asset_path("close", scale_factor);

        // Assert
        assert_eq!(path, format!("icons/{size}/close.png"), "case: {scale_factor}");
    }
}
