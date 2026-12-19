//! Unit tests for [`ResultRowKey`].

use crate::result_row_key::ResultRowKey;

#[test]
fn from_text_when_a_key_was_written_should_return_the_key() {
    for key in [ResultRowKey::Result(7), ResultRowKey::Folder { first_id: 7, index: 2 }, ResultRowKey::File { first_id: 7, index: 2 }] {
        // Act
        let read = ResultRowKey::from_text(&key.to_string());

        // Assert
        assert_eq!(read, Some(key));
    }
}

#[test]
fn from_text_when_the_text_is_no_key_should_return_none() {
    for text in ["", "-", "x", "-7", "7-2", "folder", "folder-7", "folder-7-", "folder-7-2-1", "project-7-2"] {
        // Act
        let read = ResultRowKey::from_text(text);

        // Assert
        assert_eq!(read, None, "{text}");
    }
}
