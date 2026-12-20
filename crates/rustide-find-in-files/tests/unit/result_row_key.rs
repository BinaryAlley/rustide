//! Unit tests for [`ResultRowKey`].

use crate::{
    grouping::{GroupLevel, Grouping},
    result_row_key::ResultRowKey,
};

#[test]
fn from_text_when_a_key_was_written_should_return_the_key() {
    let grouping = Grouping::from_name("extension-then-path").expect("it is a grouping");
    let keys = [
        ResultRowKey::Result(7),
        ResultRowKey::Folder { first_id: 7, index: 2 },
        ResultRowKey::File { first_id: 7, index: 2 },
        ResultRowKey::Group { first_id: 7, index: 2, level: GroupLevel::Path, grouping },
    ];
    for key in keys {
        // Act
        let read = ResultRowKey::from_text(&key.to_string());

        // Assert
        assert_eq!(read, Some(key));
    }
}

#[test]
fn from_text_when_the_text_is_no_key_should_return_none() {
    for text in [
        "",
        "-",
        "x",
        "-7",
        "7-2",
        "folder",
        "folder-7",
        "folder-7-",
        "folder-7-2-1",
        "project-7-2",
        "search",
        "group-7-2",
        "group-7-2-path",
        "group-7-2-file-extension-then-path",
        "group-7-2-path-none",
    ] {
        // Act
        let read = ResultRowKey::from_text(text);

        // Assert
        assert_eq!(read, None, "{text}");
    }
}
