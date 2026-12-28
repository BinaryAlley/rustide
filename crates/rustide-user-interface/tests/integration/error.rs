//! Integration tests for [`FileChangesError`].

use std::path::PathBuf;

use rustide_user_interface::{FileChangesError, LeftFile};

/// Covers RENAME-032: the message says why the change was stopped and names the files that could not be put back, at most ten of them.
#[test]
fn display_when_files_could_not_be_put_back_should_name_at_most_ten() {
    // Arrange
    let error_with = |count: usize| {
        let left = (0..count).map(|number| LeftFile { path: PathBuf::from(format!("folder/{number}.cs")), reason: "in use".to_owned() }).collect();
        let cause = FileChangesError::File { path: PathBuf::from("folder/Basket.cs"), reason: "was edited meanwhile".to_owned() };
        FileChangesError::NotPutBack { cause: Box::new(cause), left }
    };

    // Act
    let (few, many) = (error_with(2).to_string(), error_with(12).to_string());

    // Assert
    assert_eq!(few, "'Basket.cs' was edited meanwhile; these files could not be put back: '0.cs' (in use), '1.cs' (in use)");
    assert!(many.contains("'9.cs'") && !many.contains("'10.cs'") && many.ends_with(" and 2 more"), "{many}");
}
