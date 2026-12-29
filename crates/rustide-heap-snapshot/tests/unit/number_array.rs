//! Unit tests for [`NumberArray`].

use std::sync::Arc;

use crate::NumberArray;

/// Covers MEMPROF-120: values in memory and those that somebody else keeps are the same to whoever reads them.
#[test]
fn deref_when_the_values_are_shared_should_give_the_same_as_owned_ones() {
    // Arrange
    let owned = NumberArray::from(vec![3_u32, 1, 2]);

    // Act
    let shared = NumberArray::shared(Arc::new(vec![3_u32, 1, 2]));

    // Assert
    assert_eq!(shared, owned);
    assert_eq!((shared.len(), shared.get(1), format!("{shared:?}")), (3, Some(&1), "[3, 1, 2]".to_owned()));
}

#[test]
fn clone_when_the_values_are_shared_should_not_copy_them() {
    // Arrange
    let values = Arc::new(vec![7_u64; 4]);
    let shared = NumberArray::shared(Arc::<Vec<u64>>::clone(&values));

    // Act
    let copy = shared.clone();

    // Assert
    assert_eq!((copy.as_ptr(), shared.as_ptr(), Arc::strong_count(&values)), (values.as_ptr(), values.as_ptr(), 3));
    assert!(NumberArray::<u32>::default().is_empty());
}
