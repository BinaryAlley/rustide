//! Integration tests for [`free_memory`].

use rustide_platform::free_memory;

/// Covers MEMPROF-125.
#[test]
fn free_memory_when_called_should_return_a_number_of_bytes_that_a_computer_can_have() {
    // Arrange
    let least = 1 << 20;
    let most = 1 << 50;

    // Act
    let bytes = free_memory().expect("the system tells");

    // Assert
    assert!((least..most).contains(&bytes), "unexpected number: {bytes}");
}
