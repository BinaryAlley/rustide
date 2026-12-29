//! Unit tests for the files that go into a package.

use super::*;

/// A project file without a package.
const TEXT: &str = "<Project>\n  <PropertyGroup>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n";

/// Returns the project file with the text `text`.
fn project(text: &str) -> ProjectProperties {
    ProjectProperties::parse(Path::new("River.Gate.csproj"), text).expect("the text is a project")
}

/// Covers PROJPROP-042: a file goes into the package with the property that names it, and out with it.
#[test]
fn follow_packed_files_when_a_property_changes_should_follow_with_the_file() {
    // Arrange
    let plain = project(TEXT);

    // Act
    let first = follow_packed_files(&plain, plain.with_value("PackageIcon", "river.png"));
    let second = follow_packed_files(&first, first.with_value("PackageIcon", "images\\river.png"));
    let removed = follow_packed_files(&second, second.without("PackageIcon"));

    // Assert
    assert!(first.text().contains("<None Include=\"river.png\" Pack=\"true\""), "{}", first.text());
    assert!(second.text().contains("\"images\\river.png\" Pack=\"true\"") && !second.text().contains("\"river.png\""), "{}", second.text());
    assert_eq!(removed.text(), TEXT);
}

/// Covers PROJPROP-042: a file that another property still names stays in the package.
#[test]
fn follow_packed_files_when_another_property_names_the_file_should_keep_it() {
    // Arrange
    let plain = project(TEXT);
    let both = follow_packed_files(&plain, plain.with_value("PackageReadmeFile", "README.md").with_value("PackageLicenseFile", "README.md"));

    // Act
    let one = follow_packed_files(&both, both.without("PackageReadmeFile"));

    // Assert
    assert_eq!(both.text().matches("<None ").count(), 1, "{}", both.text());
    assert_eq!(one.text().matches("<None ").count(), 1, "{}", one.text());
}

/// Covers PROJPROP-042: only MSBuild knows the file of an expression.
#[test]
fn follow_packed_files_when_the_value_is_an_expression_should_pack_nothing() {
    // Arrange
    let plain = project(TEXT);

    // Act
    let named = follow_packed_files(&plain, plain.with_value("PackageIcon", "$(Pictures)river.png"));

    // Assert
    assert!(!named.text().contains("<None "), "{}", named.text());
}

/// Covers PROJPROP-042: a file is named from the folder of the project on.
#[test]
fn place_in_project_when_the_file_is_below_should_return_the_rest_of_its_path() {
    // Arrange
    let folder = Path::new("Solution").join("River.Gate");
    let (below, beside) = (folder.join("images").join("river.png"), Path::new("Solution").join("river.png"));

    // Act
    let named = [&below, &beside].map(|path| place_in_project(&folder, &path.to_string_lossy()));

    // Assert
    assert_eq!(named, [Path::new("images").join("river.png"), beside].map(|path| path.to_string_lossy().into_owned()));
}
