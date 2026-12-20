//! Unit tests for [`resident_memory_bytes`].

use crate::resident_memory_bytes;

#[test]
fn resident_memory_bytes_when_called_should_return_a_positive_size_where_supported() {
    // Act
    let bytes = resident_memory_bytes();

    // Assert
    if cfg!(windows) {
        assert!(bytes.is_some_and(|size| size > 0), "the working set of a running process is positive: {bytes:?}");
    } else {
        assert_eq!(bytes, None, "the reading is not implemented on this platform yet");
    }
}
