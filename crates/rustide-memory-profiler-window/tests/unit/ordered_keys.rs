//! Unit tests for [`OrderedKeys`].

use crate::ordered_keys::OrderedKeys;

/// Covers MEMPROF-130.
#[test]
fn place_of_when_keys_are_in_any_order_should_find_each_and_no_other() {
    // Arrange
    let keys = [7, 0, 4_000_000_000, 12, 3];

    // Act
    let ordered = OrderedKeys::new(keys.to_vec());

    // Assert
    assert_eq!(ordered.len(), keys.len());
    for (place, key) in keys.into_iter().enumerate() {
        assert_eq!((ordered.key_at(place), ordered.place_of(key)), (Some(key), Some(place)), "key {key}");
    }
    assert_eq!([1, 5, 4_000_000_001].map(|key| ordered.place_of(key)), [None; 3]);
    assert_eq!((ordered.key_at(5), OrderedKeys::default().place_of(0)), (None, None));
}
