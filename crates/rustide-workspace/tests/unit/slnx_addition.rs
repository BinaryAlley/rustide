//! Unit tests for adding a project to a `.slnx` file (NEWPROJ-044, FILEOP-090).

use std::path::{Path, PathBuf, absolute};

use crate::{AddedProject, ProjectConfigurations, SolutionFile};

/// A solution with what people and tools write into one: comments, tabs, single quotes, unknown elements, a mapping, and folders.
const SOLUTION: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
    "<Solution>\r\n",
    "\t<!-- <Project Path=\"Commented/Out.csproj\" /> -->\r\n",
    "\t<Configurations>\r\n",
    "\t\t<BuildType Name=\"Debug\" />\r\n",
    "\t\t<BuildType Name=\"Release\" />\r\n",
    "\t\t<Platform Name=\"Any CPU\" />\r\n",
    "\t\t<Platform Name=\"x64\" />\r\n",
    "\t</Configurations>\r\n",
    "\t<Folder Name=\"/src/\">\r\n",
    "\t\t<Project   Path='App/App.csproj'/>\r\n",
    "\t</Folder>\r\n",
    "\t<Folder Name=\"/src/tools/\" />\r\n",
    "\t<Folder Name=\"/docs/guides/\">\r\n",
    "\t\t<File Path=\"readme.md\" />\r\n",
    "\t</Folder>\r\n",
    "\t<Unknown  a=\"b\"/>\r\n",
    "</Solution>\r\n",
);

/// Returns the path of the solution file.
fn solution_path() -> PathBuf {
    absolute(PathBuf::from("/work/Demo/Demo.slnx")).expect("the path can be made absolute")
}

/// Returns the project at `names` below the folder that holds the solution's folder, with Debug and Release and the platforms `platforms`.
fn project_at(names: &[&str], solution_folder: &[&str], platforms: &[&str]) -> AddedProject {
    let mut path = solution_path().parent().and_then(Path::parent).expect("the solution is two folders deep").to_path_buf();
    path.extend(names);
    AddedProject {
        path,
        solution_folder: solution_folder.iter().map(|name| (*name).to_owned()).collect(),
        configurations: ProjectConfigurations::new(
            vec!["Debug".to_owned(), "Release".to_owned()],
            platforms.iter().map(|platform| (*platform).to_owned()).collect(),
        ),
    }
}

/// Covers NEWPROJ-044 and FILEOP-090: the project comes last, indented as its neighbors, and every other byte stays.
#[test]
fn add_to_when_the_file_is_a_slnx_should_add_the_project_and_keep_every_other_byte() {
    // Act
    let edited = project_at(&["Demo", "Lib", "Lib.csproj"], &[], &["AnyCPU"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");

    // Assert
    assert_eq!(edited, SOLUTION.replace("</Solution>", "\t<Project Path=\"Lib/Lib.csproj\" />\r\n</Solution>"));
}

/// Covers NEWPROJ-002: a solution folder with something in it, an empty one, and one that only a folder in it names take the project.
#[test]
fn add_to_when_the_project_goes_into_a_solution_folder_of_a_slnx_should_put_it_there() {
    // Arrange
    let project_in = |folder: &[&str]| project_at(&["Demo", "Lib.csproj"], folder, &["AnyCPU"]);

    // Act
    let filled = project_in(&["src"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let empty = project_in(&["src", "tools"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let implied = project_in(&["docs"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");

    // Assert
    assert_eq!(filled, SOLUTION.replace("App.csproj'/>\r\n", "App.csproj'/>\r\n\t\t<Project Path=\"Lib.csproj\" />\r\n"));
    assert_eq!(
        empty,
        SOLUTION.replace("<Folder Name=\"/src/tools/\" />\r\n", "<Folder Name=\"/src/tools/\">\r\n\t\t<Project Path=\"Lib.csproj\" />\r\n\t</Folder>\r\n")
    );
    let folder = "\t<Folder Name=\"/docs/\">\r\n\t  <Project Path=\"Lib.csproj\" />\r\n\t</Folder>\r\n</Solution>";
    assert_eq!(implied, SOLUTION.replace("</Solution>", folder));
}

/// Covers NEWPROJ-044: a solution with nothing in it takes a project, however its element is written.
#[test]
fn add_to_when_a_slnx_is_empty_should_make_room() {
    // Arrange
    let project = project_at(&["Demo", "Lib.csproj"], &[], &["AnyCPU"]);
    let cases = [
        ("<Solution />", "<Solution>\n  <Project Path=\"Lib.csproj\" />\n</Solution>"),
        ("<Solution/>\r\n", "<Solution>\r\n  <Project Path=\"Lib.csproj\" />\r\n</Solution>\r\n"),
        ("<Solution></Solution>\n", "<Solution>\n  <Project Path=\"Lib.csproj\" />\n</Solution>\n"),
        ("<Solution>\n</Solution>\n", "<Solution>\n  <Project Path=\"Lib.csproj\" />\n</Solution>\n"),
        ("\u{FEFF}<Solution>\n</Solution>", "\u{FEFF}<Solution>\n  <Project Path=\"Lib.csproj\" />\n</Solution>"),
    ];

    for (text, expected) in cases {
        // Act
        let edited = project.add_to(&solution_path(), text).expect("the project can be added");

        // Assert
        assert_eq!(edited, expected, "{text:?}");
    }
}

/// Covers NEWPROJ-050 and FILEOP-093: a path outside the solution's folder is relative, what XML gives a meaning is escaped, and slashes are as in the file.
#[test]
fn add_to_when_the_project_is_outside_the_folder_of_a_slnx_should_write_a_relative_path() {
    // Arrange
    let project = project_at(&["Other Things", "A & B", "A & B.csproj"], &[], &["AnyCPU"]);

    // Act
    let forward = project.add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let backward = project.add_to(&solution_path(), &SOLUTION.replace("App/App", "App\\App")).expect("the project can be added");

    // Assert
    assert!(forward.contains("<Project Path=\"../Other Things/A &amp; B/A &amp; B.csproj\" />"), "{forward}");
    assert!(backward.contains("<Project Path=\"..\\Other Things\\A &amp; B\\A &amp; B.csproj\" />"), "{backward}");
    let solution = SolutionFile::parse(&solution_path(), &forward).expect("the file is still one");
    assert!(solution.project_paths().contains(&project.path), "{:?}", solution.project_paths());
}

/// Covers NEWPROJ-044: a project gets a rule for each configuration that it lacks and each platform that a build would not choose by itself.
#[test]
fn add_to_when_the_project_has_other_names_than_a_slnx_should_add_rules() {
    // Arrange
    let staging = SOLUTION.replace("Name=\"Release\"", "Name=\"Staging\"");
    let wide = project_at(&["Demo", "Wide.csproj"], &[], &["AnyCPU", "x64"]);
    let narrow = project_at(&["Demo", "Narrow.csproj"], &[], &["x86"]);

    // Act
    let for_wide = wide.add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let for_narrow = narrow.add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let for_staging = wide.add_to(&solution_path(), &staging).expect("the project can be added");

    // Assert
    let with_rules = |name: &str, rules: &str| format!("\t<Project Path=\"{name}\">\r\n{rules}\t</Project>\r\n</Solution>\r\n");
    assert!(for_wide.ends_with(&with_rules("Wide.csproj", "\t  <Platform Solution=\"*|x64\" Project=\"x64\" />\r\n")), "{for_wide}");
    let both = "\t  <Platform Solution=\"*|Any CPU\" Project=\"x86\" />\r\n\t  <Platform Solution=\"*|x64\" Project=\"x86\" />\r\n";
    assert!(for_narrow.ends_with(&with_rules("Narrow.csproj", both)), "{for_narrow}");
    let of_staging = "\t  <BuildType Solution=\"Staging|*\" Project=\"Debug\" />\r\n\t  <Platform Solution=\"Debug|x64\" Project=\"x64\" />\r\n";
    assert!(for_staging.ends_with(&with_rules("Wide.csproj", of_staging)), "{for_staging}");
}

/// Covers NEWPROJ-044: what Rustide reads from the rules is what the project was mapped to.
#[test]
fn add_to_when_a_slnx_gets_rules_should_be_read_as_the_project_is_mapped() {
    // Arrange
    let project = project_at(&["Demo", "Wide.csproj"], &["src"], &["x64", "AnyCPU"]);

    // Act
    let edited = project.add_to(&solution_path(), &SOLUTION.replace("Name=\"Release\"", "Name=\"Staging\"")).expect("the project can be added");

    // Assert
    let solution = SolutionFile::parse(&solution_path(), &edited).expect("the file is still one");
    assert!(solution.project_paths().contains(&project.path), "{edited}");
    for (configuration, platform) in [("Debug", "Any CPU"), ("Debug", "x64"), ("Staging", "Any CPU"), ("Staging", "x64")] {
        let read = solution.configurations().selection_for(&project.path, configuration, platform);
        let resolved = project.configurations.resolve(&read.configuration, &read.platform);
        assert_eq!(resolved, project.configurations.resolve(configuration, platform), "{configuration}|{platform} in {edited}");
    }
}
