//! Unit tests for [`FileEdits`].

use crate::FileEdits;

/// Covers RENAME-030: an entry with both a version and a hash, or neither, can be read, since the frontend refuses the answer and not the host.
#[test]
fn deserialize_when_the_entry_has_both_or_neither_should_keep_what_it_says() {
    // Arrange
    let cases = [
        ("both", r#"{"path":"C:/a.cs","version":4,"textHash":"00","edits":[]}"#, Some(4), Some("00".to_owned())),
        ("neither", r#"{"path":"C:/a.cs","version":null,"textHash":null,"edits":[]}"#, None, None),
    ];

    for (case, json, version, text_hash) in cases {
        // Act
        let entry = serde_json::from_str::<FileEdits>(json).map_err(|error| error.to_string());

        // Assert
        assert_eq!(entry, Ok(FileEdits { path: "C:/a.cs".to_owned(), version, text_hash, edits: Vec::new() }), "case: {case}");
    }
}
