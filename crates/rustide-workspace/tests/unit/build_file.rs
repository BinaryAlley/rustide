//! Unit tests for [`is_build_file`] (MCPOPTIONS-061).

use std::path::Path;

use crate::is_build_file;

/// Covers MCPOPTIONS-061: the files that MSBuild and the SDK take by their names, in any letter case and as the file system takes the names.
#[test]
fn is_build_file_when_the_name_is_taken_by_the_build_should_say_so() {
    let names = [
        "App.csproj",
        "Shared.shproj",
        "proj",
        "Shop.sln",
        "Shop.SLNX",
        "Shop.slnf",
        "Shared.Props",
        "a.targets",
        "a.tasks",
        "MSBuild.rsp",
        "App.csproj.user",
        "GLOBAL.json",
        "nuget.Config",
        "Directory.Build.anything",
        "directory.solution",
        "Shared.props.",
        "Shared.targets . .",
        "Shared.props::$DATA",
        "global.json:stream",
    ];
    for name in names {
        // Act and Assert
        assert!(is_build_file(&Path::new("Shop").join(name)), "case: {name}");
    }
}

/// Covers MCPOPTIONS-061: source and text files do not count by their names, and neither does a folder's name.
#[test]
fn is_build_file_when_the_build_does_not_take_the_name_should_say_no() {
    for path in ["Customer.cs", "readme.md", "props.txt", "Directory.cs.txt", "global.json.md", "App.props/Customer.cs", "Directory.cs", "projects", ""] {
        // Act and Assert
        assert!(!is_build_file(Path::new(path)), "case: {path}");
    }
}
