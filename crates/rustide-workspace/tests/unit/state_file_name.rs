//! Unit tests for [`StateFileName`].

use crate::{SolutionStateError, StateFileName};

/// Windows leaves out dots and spaces at the end, so `.. ` would be `..` there, and it has devices in every folder.
#[test]
fn try_new_when_windows_reads_a_part_in_its_own_way_should_refuse_the_name() {
    for name in ["...", ".. ", ".. /a.json", "a.", "a ", " /a.json", "nul", "NUL.json", "builds/com1.json", "a\0b", "a\nb"] {
        // Act
        let created = StateFileName::try_new(name);

        // Assert
        assert_eq!(created, Err(SolutionStateError::InvalidName { name: name.to_owned() }));
    }
}

#[test]
fn folder_when_called_should_return_everything_before_the_last_part() {
    for (name, folder) in [("documents.json", ""), ("builds/a.json", "builds"), ("one/two/three.json", "one/two")] {
        // Arrange
        let file = StateFileName::try_new(name).expect("the name stays in the folder");

        // Act
        let found = file.folder();

        // Assert
        assert_eq!(found, folder);
        assert_eq!(file.parts().collect::<Vec<_>>().join("/"), name);
    }
}
