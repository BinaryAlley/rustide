//! Unit tests for [`AdapterConnection`].

use std::io::{self, BufReader};

use crate::AdapterConnection;

#[test]
fn fmt_when_called_should_name_the_connection_and_its_process() {
    // Arrange
    let connection = AdapterConnection { reader: Box::new(BufReader::new(io::empty())), writer: Box::new(io::sink()), process: None };

    // Act
    let text = format!("{connection:?}");

    // Assert
    assert!(text.starts_with("AdapterConnection"), "unexpected text: {text}");
    assert!(text.contains("process: None"), "unexpected text: {text}");
}
