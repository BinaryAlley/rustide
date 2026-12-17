//! Unit tests for file nesting.

use crate::file_nesting::nest_files;

#[test]
fn nest_files_when_names_share_a_base_should_nest_under_the_longest_matching_base() {
    // Arrange
    let files = [
        ("appsettings.json", None),
        ("appsettings.Development.json", None),
        ("compose.yml", None),
        ("compose.local.debug.yml", None),
        ("compose.local.yml", None),
        ("Customer.cs", None),
        ("Customer.Validation.cs", None),
    ];

    // Act
    let parents = nest_files(&files);

    // Assert
    assert_eq!(parents, vec![None, Some(0), None, Some(4), Some(2), None, None]);
}

#[test]
fn nest_files_when_dependent_upon_is_given_should_nest_under_that_file() {
    // Arrange
    let files = [("Strings.resx", None), ("Strings.Designer.cs", Some("Strings.resx")), ("Form.cs", None), ("Form.Designer.cs", Some("..\\Form.CS"))];

    // Act
    let parents = nest_files(&files);

    // Assert
    assert_eq!(parents, vec![None, Some(0), None, Some(2)]);
}

#[test]
fn nest_files_when_dependent_upon_forms_a_cycle_should_show_those_files_directly() {
    // Arrange
    let files = [("a.txt", Some("b.txt")), ("b.txt", Some("a.txt")), ("c.txt", Some("c.txt")), ("d.txt", Some("missing.txt"))];

    // Act
    let parents = nest_files(&files);

    // Assert
    assert_eq!(parents, vec![None, None, None, None]);
}

#[test]
fn nest_files_when_folder_is_empty_should_return_nothing() {
    // Act
    let parents = nest_files(&[]);

    // Assert
    assert_eq!(parents, []);
}
