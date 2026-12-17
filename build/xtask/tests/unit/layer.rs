//! Unit tests for [`Layer`].

use crate::Layer;

#[test]
fn fmt_when_called_should_write_the_name_the_layer_table_uses() {
    // Arrange
    let cases = [
        (Layer::Zero, "L0"),
        (Layer::One, "L1"),
        (Layer::Two, "L2"),
        (Layer::Three, "L3"),
        (Layer::Four, "L4"),
        (Layer::Features, "Features"),
        (Layer::Applications, "Apps"),
    ];

    for (layer, expected) in cases {
        // Act
        let name = layer.to_string();

        // Assert
        assert_eq!(name, expected, "case: {layer:?}");
    }
}

#[test]
fn cmp_when_layers_are_listed_in_table_order_should_put_each_below_the_next() {
    // Arrange
    let layers = [Layer::Zero, Layer::One, Layer::Two, Layer::Three, Layer::Four, Layer::Features, Layer::Applications];

    // Act
    let is_ascending = layers.windows(2).all(|pair| pair.first() < pair.get(1));

    // Assert
    assert!(is_ascending);
}
