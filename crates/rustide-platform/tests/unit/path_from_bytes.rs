//! Unit tests for paths that other programs name by their bytes.

use std::path::Path;

use crate::path_from_bytes;

#[test]
fn path_from_bytes_when_the_bytes_are_text_should_return_that_path() {
    // Act
    let path = path_from_bytes("src/ümlaut 文.txt".as_bytes());

    // Assert
    assert_eq!(path.as_deref(), Some(Path::new("src/ümlaut 文.txt")));
}

#[test]
fn path_from_bytes_when_the_bytes_are_no_text_should_return_a_path_only_where_files_can_have_such_names() {
    // Act
    let path = path_from_bytes(b"caf\xe9.txt");

    // Assert
    let kept = path.map(|path| path.as_os_str().as_encoded_bytes().to_vec());
    assert_eq!(kept, (!cfg!(windows)).then(|| b"caf\xe9.txt".to_vec()));
}
