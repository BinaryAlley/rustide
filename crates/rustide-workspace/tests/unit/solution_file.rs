//! Unit tests for [`SolutionFile`].

use std::{
    fs,
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
};

use rustide_platform::PathDestination;

use crate::{
    SolutionEntry, SolutionFile, WorkspaceError,
    solution_file::{file_stem_text, resolve_path},
};

#[test]
fn parse_when_file_is_slnx_should_read_its_projects() {
    // Arrange
    let path = Path::new("/solutions/SampleSolution.slnx");

    // Act
    let result = SolutionFile::parse(path, "\u{FEFF}<Solution><Project Path=\"Sample.App/Sample.App.csproj\" /></Solution>");

    // Assert
    let solution = result.expect("the text is a valid slnx file");
    assert_eq!(solution.name(), "SampleSolution");
    assert_eq!(solution.path(), path);
    assert_eq!(solution.folder(), Path::new("/solutions"));
    assert_eq!(solution.project_paths(), vec![resolve_path(Path::new("/solutions"), "Sample.App/Sample.App.csproj")]);
}

#[test]
fn parse_when_file_is_sln_should_read_its_projects() {
    // Arrange
    let text = "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"Sample.App\", \"Sample.App\\Sample.App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\nEndProject\n";

    // Act
    let result = SolutionFile::parse(Path::new("/solutions/SampleSolution.SLN"), text);

    // Assert
    let solution = result.expect("the text is a valid sln file");
    assert_eq!(
        solution.entries(),
        [SolutionEntry::Project { name: "Sample.App".to_owned(), path: resolve_path(Path::new("/solutions"), "Sample.App/Sample.App.csproj") }]
    );
}

#[test]
fn parse_when_extension_is_not_a_solution_should_return_unsupported_format() {
    // Arrange
    let cases = ["/solutions/Sample.csproj", "/solutions/Sample"];

    for path in cases {
        // Act
        let result = SolutionFile::parse(Path::new(path), "<Solution />");

        // Assert
        assert_eq!(result, Err(WorkspaceError::UnsupportedSolutionFormat { path: PathBuf::from(path) }), "case: {path}");
    }
}

#[test]
fn parse_when_text_is_invalid_should_return_solution_file_invalid() {
    // Act
    let result = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), "<Project />");

    // Assert
    assert!(matches!(result, Err(WorkspaceError::SolutionFileInvalid { .. })), "unexpected result: {result:?}");
}

#[test]
fn resolve_path_when_path_uses_either_slash_should_use_the_platform_separator() {
    // Arrange
    let cases = ["a/b/c.csproj", "a\\b\\c.csproj"];

    for relative_path in cases {
        // Act
        let path = resolve_path(Path::new("root"), relative_path);

        // Assert
        assert_eq!(path, PathBuf::from(["root", "a", "b", "c.csproj"].join(MAIN_SEPARATOR_STR)), "case: {relative_path}");
    }
}

#[test]
fn resolve_path_when_the_path_goes_up_should_name_the_place_without_parent_segments() {
    // Arrange
    let folder = Path::new("root").join("solutions");
    let cases =
        ["../tests/Sample.Tests/Sample.Tests.csproj", "..\\tests\\Sample.Tests\\Sample.Tests.csproj", "./src/../../tests/Sample.Tests/Sample.Tests.csproj"];

    for relative_path in cases {
        // Act
        let path = resolve_path(&folder, relative_path);

        // Assert
        assert_eq!(path, PathBuf::from(["root", "tests", "Sample.Tests", "Sample.Tests.csproj"].join(MAIN_SEPARATOR_STR)), "case: {relative_path}");
    }
}

#[test]
fn file_stem_text_when_called_should_drop_only_the_last_extension() {
    // Arrange
    let cases = [("Sample.App.csproj", "Sample.App"), ("LICENSE", "LICENSE")];

    for (path, expected) in cases {
        // Act
        let stem = file_stem_text(Path::new(path));

        // Assert
        assert_eq!(stem, expected);
    }
}

/// Covers MCPOPTIONS-059, which needs to know where the solution's folder really is.
#[test]
fn followed_folder_when_the_file_was_read_should_be_where_its_folder_leads() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "<Solution />").expect("the file can be written");

    // Act
    let read = SolutionFile::read(&path).expect("the file is a solution");
    let parsed = SolutionFile::parse(&path, "<Solution />").expect("the text is a solution");

    // Assert
    assert_eq!(read.followed_folder(), PathDestination::of(folder.path()).path());
    assert_eq!(parsed.followed_folder(), None, "nobody looked at the disk");
}

#[test]
fn configurations_when_parsed_should_expose_the_solution_pairs() {
    // Arrange
    let text = "Project(\"{1}\") = \"App\", \"App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\nEndProject\nGlobal\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tDebug|x64 = Debug|x64\n\t\tRelease|x64 = Release|x64\n\tEndGlobalSection\nEndGlobal\n";

    // Act
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.sln"), text).expect("the text is a valid sln file");

    // Assert
    assert_eq!(solution.configurations().configurations(), ["Debug", "Release"]);
    assert_eq!(solution.configurations().platforms(), ["x64"]);
}
