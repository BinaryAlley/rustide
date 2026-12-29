//! Unit tests for what the page says without a window. What it does is tested in `tests/integration`.

use super::*;

/// Covers PROJPROP-044.
#[test]
fn shown_label_when_a_value_is_known_unknown_or_missing_should_show_each() {
    // Arrange
    let choices = [("net9.0".to_owned(), ".NET 9.0".to_owned()), ("AnyCPU".to_owned(), "Any CPU".to_owned())];
    let label = |id: &str, value: &str| shown_label(find_row(id).expect("the table has the row"), value, &choices);

    // Act
    let labels = [label("target-framework", "NET9.0"), label("target-framework", "net99.0"), label("warning-level", ""), label("platform-target", "")];

    // Assert
    assert_eq!(labels, [".NET 9.0", "net99.0", "", "Any CPU"]);
}

/// Covers PROJPROP-035 and PROJPROP-036.
#[test]
fn is_imported_file_when_projects_take_values_from_it_should_return_true() {
    // Act
    let imported = ["Directory.Build.props", "directory.build.targets", "Directory.Packages.props", "Directory.txt", "River.Gate.csproj", "a.props"]
        .map(|name| is_imported_file(Path::new(name)));

    // Assert
    assert_eq!(imported, [true, true, true, false, false, false]);
}
