//! Unit tests for the `.slnx` reader.

use std::path::Path;

use crate::{SolutionEntry, slnx_reader::read_slnx, solution_file::resolve_path};

#[test]
fn read_slnx_when_folders_hold_projects_and_files_should_nest_them() {
    // Arrange
    let folder = Path::new("/solutions");
    let text = r#"<Solution>
  <Folder Name="/build/" />
  <Folder Name="/src/">
    <Project Path="src/Sample.App/Sample.App.csproj" />
  </Folder>
  <Folder Name="/src/tools/">
    <File Path="tools/readme.md" />
  </Folder>
  <Project Path="Sample.Library/Sample.Library.csproj" Type="Classic C#" />
</Solution>"#;

    // Act
    let result = read_slnx(folder, text);

    // Assert
    let expected = vec![
        SolutionEntry::Folder { name: "build".to_owned(), entries: Vec::new() },
        SolutionEntry::Folder {
            name: "src".to_owned(),
            entries: vec![
                SolutionEntry::Project { name: "Sample.App".to_owned(), path: resolve_path(folder, "src/Sample.App/Sample.App.csproj") },
                SolutionEntry::Folder { name: "tools".to_owned(), entries: vec![SolutionEntry::File { path: resolve_path(folder, "tools/readme.md") }] },
            ],
        },
        SolutionEntry::Project { name: "Sample.Library".to_owned(), path: resolve_path(folder, "Sample.Library/Sample.Library.csproj") },
    ];
    assert_eq!(result, Ok(expected));
}

#[test]
fn read_slnx_when_attribute_has_escapes_should_unescape_them() {
    // Act
    let result = read_slnx(Path::new(""), r#"<Solution><Project Path="R&amp;D/Lab.csproj" /></Solution>"#);

    // Assert
    assert_eq!(result, Ok(vec![SolutionEntry::Project { name: "Lab".to_owned(), path: resolve_path(Path::new(""), "R&D/Lab.csproj") }]));
}

#[test]
fn read_slnx_when_element_has_no_path_should_skip_it() {
    // Act
    let result = read_slnx(Path::new(""), "<Solution><Project /><File /><Properties /></Solution>");

    // Assert
    assert_eq!(result, Ok(Vec::new()));
}

#[test]
fn read_slnx_when_text_is_not_a_solution_should_fail() {
    // Arrange
    let cases = [
        ("no Solution element", "<Other />"),
        ("empty", ""),
        ("malformed attribute", "<Solution><Project Path=unquoted /></Solution>"),
        ("mismatched end", "<Solution></Folder>"),
    ];

    for (case, text) in cases {
        // Act
        let result = read_slnx(Path::new(""), text);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn read_slnx_when_solution_element_is_self_closing_should_return_no_entries() {
    // Act
    let result = read_slnx(Path::new(""), "<Solution />");

    // Assert
    assert_eq!(result, Ok(Vec::new()));
}
