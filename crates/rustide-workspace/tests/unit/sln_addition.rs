//! Unit tests for adding a project to a `.sln` file (NEWPROJ-044, FILEOP-090).

use std::{
    path::{Path, PathBuf, absolute},
    slice,
};

use crate::{AddedProject, ProjectAdditionError, ProjectConfigurations, SolutionFile};

/// A solution with what people and tools write into one: comments, an unknown section, tabs and blanks, a solution folder in another one, and pairs in which
/// the platforms of one configuration are not those of the other one.
const SOLUTION: &str = concat!(
    "\r\n",
    "Microsoft Visual Studio Solution File, Format Version 12.00\r\n",
    "# Visual Studio Version 17\r\n",
    "# a comment of ours\r\n",
    "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"App\", \"App\\App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\r\n",
    "\tProjectSection(ProjectDependencies) = postProject\r\n",
    "\tEndProjectSection\r\n",
    "EndProject\r\n",
    "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"src\", \"src\", \"{22222222-2222-2222-2222-222222222222}\"\r\n",
    "EndProject\r\n",
    "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"tools\", \"tools\", \"{33333333-3333-3333-3333-333333333333}\"\r\n",
    "EndProject\r\n",
    "Global\r\n",
    "\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\r\n",
    "\t\tDebug|Any CPU = Debug|Any CPU\r\n",
    "\t\t# not a pair\r\n",
    "\t\tDebug|x64 = Debug|x64\r\n",
    "\t\tStaging|Any CPU = Staging|Any CPU\r\n",
    "\tEndGlobalSection\r\n",
    "\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\r\n",
    "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.ActiveCfg = Debug|Any CPU\r\n",
    "\t\t{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.Build.0 = Debug|Any CPU  \r\n",
    "\tEndGlobalSection\r\n",
    "\tGlobalSection(SomethingUnknown) = preSolution\r\n",
    "\t\tkey   =  value\r\n",
    "\tEndGlobalSection\r\n",
    "\tGlobalSection(NestedProjects) = preSolution\r\n",
    "\t\t{33333333-3333-3333-3333-333333333333} = {22222222-2222-2222-2222-222222222222}\r\n",
    "\tEndGlobalSection\r\n",
    "EndGlobal\r\n",
);

/// Returns the path of the solution file.
fn solution_path() -> PathBuf {
    absolute(PathBuf::from("/work/Demo/Demo.sln")).expect("the path can be made absolute")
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

/// Returns the identifier that `edited` gives the project named `name`.
fn identifier_in(edited: &str, name: &str) -> String {
    let declaration = edited.lines().find(|line| line.contains(&format!("= \"{name}\","))).expect("the project is declared");
    declaration.rsplit('"').nth(1).expect("the identifier is the last quoted text").trim_matches(['{', '}']).to_owned()
}

/// Returns `text` with `{NEW}` replaced by the identifier of `name` in `edited`.
fn with_identifier(text: &str, edited: &str, name: &str) -> String {
    text.replace("{NEW}", &format!("{{{}}}", identifier_in(edited, name)))
}

/// Covers NEWPROJ-044 and FILEOP-090: the declaration comes after the last one, each pair of the solution gets an entry, and every other byte stays.
#[test]
fn add_to_when_the_file_is_a_sln_should_add_the_project_and_keep_every_other_byte() {
    // Arrange
    let project = project_at(&["Demo", "Lib", "Lib.csproj"], &[], &["AnyCPU", "x64"]);

    // Act
    let edited = project.add_to(&solution_path(), SOLUTION).expect("the project can be added");

    // Assert
    let declared = concat!(
        "EndProject\r\n",
        "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"Lib\", \"Lib\\Lib.csproj\", \"{NEW}\"\r\n",
        "EndProject\r\n",
        "Global\r\n",
    );
    let entries = concat!(
        "Build.0 = Debug|Any CPU  \r\n",
        "\t\t{NEW}.Debug|Any CPU.ActiveCfg = Debug|Any CPU\r\n",
        "\t\t{NEW}.Debug|Any CPU.Build.0 = Debug|Any CPU\r\n",
        "\t\t{NEW}.Debug|x64.ActiveCfg = Debug|x64\r\n",
        "\t\t{NEW}.Debug|x64.Build.0 = Debug|x64\r\n",
        "\t\t{NEW}.Staging|Any CPU.ActiveCfg = Debug|Any CPU\r\n",
        "\t\t{NEW}.Staging|Any CPU.Build.0 = Debug|Any CPU\r\n",
    );
    let expected = SOLUTION.replace("EndProject\r\nGlobal\r\n", declared).replace("Build.0 = Debug|Any CPU  \r\n", entries);
    assert_eq!(edited, with_identifier(&expected, &edited, "Lib"));
}

/// Covers NEWPROJ-002 and NEWPROJ-044: in a solution folder inside another one the project gets an entry that says so.
#[test]
fn add_to_when_the_project_goes_into_a_solution_folder_of_a_sln_should_nest_it() {
    // Arrange
    let project = project_at(&["Demo", "Lib", "Lib.csproj"], &["src", "tools"], &["AnyCPU"]);

    // Act
    let edited = project.add_to(&solution_path(), SOLUTION).expect("the project can be added");

    // Assert
    let nested = with_identifier(
        "= {22222222-2222-2222-2222-222222222222}\r\n\t\t{NEW} = {33333333-3333-3333-3333-333333333333}\r\n\tEndGlobalSection\r\nEndGlobal\r\n",
        &edited,
        "Lib",
    );
    assert!(edited.ends_with(&nested), "{edited}");
    assert!(edited.contains("Debug|x64.ActiveCfg = Debug|Any CPU\r\n"), "a project without the platform is built in its own: {edited}");
}

/// Covers NEWPROJ-002: a file whose folders nest nothing yet gets the section for it, right before the end.
#[test]
fn add_to_when_a_sln_nests_nothing_yet_should_add_the_section() {
    // Arrange
    let text =
        "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"src\", \"src\", \"{22222222-2222-2222-2222-222222222222}\"\nEndProject\nGlobal\nEndGlobal\n";

    // Act
    let edited = project_at(&["Demo", "Lib.csproj"], &["src"], &["AnyCPU"]).add_to(&solution_path(), text).expect("the project can be added");

    // Assert
    let expected = concat!(
        "Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"src\", \"src\", \"{22222222-2222-2222-2222-222222222222}\"\n",
        "EndProject\n",
        "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"Lib\", \"Lib.csproj\", \"{NEW}\"\n",
        "EndProject\n",
        "Global\n",
        "\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n",
        "\t\tDebug|Any CPU = Debug|Any CPU\n",
        "\t\tRelease|Any CPU = Release|Any CPU\n",
        "\tEndGlobalSection\n",
        "\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n",
        "\t\t{NEW}.Debug|Any CPU.ActiveCfg = Debug|Any CPU\n",
        "\t\t{NEW}.Debug|Any CPU.Build.0 = Debug|Any CPU\n",
        "\t\t{NEW}.Release|Any CPU.ActiveCfg = Release|Any CPU\n",
        "\t\t{NEW}.Release|Any CPU.Build.0 = Release|Any CPU\n",
        "\tEndGlobalSection\n",
        "\tGlobalSection(NestedProjects) = preSolution\n",
        "\t\t{NEW} = {22222222-2222-2222-2222-222222222222}\n",
        "\tEndGlobalSection\n",
        "EndGlobal\n",
    );
    assert_eq!(edited, with_identifier(expected, &edited, "Lib"));
}

/// Covers NEWPROJ-044: a solution without projects, and one without a global part or a line ending at its end, get what the project needs.
#[test]
fn add_to_when_a_sln_has_no_projects_should_add_what_is_missing() {
    // Arrange
    let project = project_at(&["Demo", "Lib.csproj"], &[], &["AnyCPU"]);
    let empty = "Microsoft Visual Studio Solution File, Format Version 12.00\r\nGlobal\r\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\r\n\t\tDebug|Any CPU = Debug|Any CPU\r\n\tEndGlobalSection\r\nEndGlobal\r\n";
    let header_only = "Microsoft Visual Studio Solution File, Format Version 12.00";

    // Act
    let from_empty = project.add_to(&solution_path(), empty).expect("the project can be added");
    let from_header = project.add_to(&solution_path(), header_only).expect("the project can be added");

    // Assert
    assert!(from_empty.contains("12.00\r\nProject(\""), "{from_empty}");
    assert!(from_empty.contains("\tEndGlobalSection\r\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\r\n"), "{from_empty}");
    assert!(from_header.starts_with("Microsoft Visual Studio Solution File, Format Version 12.00\nProject("), "{from_header}");
    assert!(from_header.ends_with("\tEndGlobalSection\nEndGlobal"), "no line ending was there before: {from_header}");
    for edited in [from_empty, from_header] {
        let solution = SolutionFile::parse(&solution_path(), &edited).expect("the file is still one");
        assert_eq!(solution.project_paths(), slice::from_ref(&project.path), "{edited}");
    }
}

/// Covers FILEOP-090: where the line endings are mixed, those that are there stay, and the new lines end as the line before them.
#[test]
fn add_to_when_a_sln_mixes_line_endings_should_keep_each() {
    // Arrange
    let text = SOLUTION.replace("# a comment of ours\r\n", "# a comment of ours\n").replace("Debug|Any CPU  \r\n", "Debug|Any CPU  \n");

    // Act
    let edited = project_at(&["Demo", "Lib.csproj"], &[], &["AnyCPU"]).add_to(&solution_path(), &text).expect("the project can be added");

    // Assert
    let added: Vec<&str> = edited.split_inclusive('\n').filter(|line| !text.split_inclusive('\n').any(|old| old == *line)).collect();
    let kept: String = edited.split_inclusive('\n').filter(|line| !added.contains(line)).collect();
    assert_eq!(kept.replacen("EndProject\r\nEndProject\r\nGlobal", "EndProject\r\nGlobal", 1), text);
    assert!(added.iter().filter(|line| line.contains(".ActiveCfg")).all(|line| !line.ends_with("\r\n")), "{added:?}");
    assert!(added.iter().any(|line| line.starts_with("Project(") && line.ends_with("\r\n")), "{added:?}");
}

/// Covers NEWPROJ-050 and FILEOP-093: a path outside the solution's folder is written relative to it, spaces and `&` stay, and slashes are written as the file
/// does.
#[test]
fn add_to_when_the_project_is_outside_the_folder_of_a_sln_should_write_a_relative_path() {
    // Arrange
    let project = project_at(&["Other Things", "A & B", "A & B.csproj"], &[], &["AnyCPU"]);

    // Act
    let backward = project.add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let forward = project.add_to(&solution_path(), &SOLUTION.replace("App\\App.csproj", "App/App.csproj")).expect("the project can be added");

    // Assert
    assert!(backward.contains("= \"A & B\", \"..\\Other Things\\A & B\\A & B.csproj\", "), "{backward}");
    assert!(forward.contains("= \"A & B\", \"../Other Things/A & B/A & B.csproj\", "), "{forward}");
}

/// Covers NEWPROJ-044: a kind of project that a solution does not build by itself gets no entry that says it does.
#[test]
fn add_to_when_a_solution_does_not_build_the_kind_should_only_map_it() {
    // Act
    let edited = project_at(&["Demo", "Shared.shproj"], &[], &["AnyCPU"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");

    // Assert
    let identifier = identifier_in(&edited, "Shared");
    assert_eq!(edited.matches(&format!("{{{identifier}}}.")).count(), 3, "{edited}");
    assert!(!edited.contains(&format!("{{{identifier}}}.Debug|Any CPU.Build.0")), "{edited}");
}

/// Covers NEWPROJ-044: two additions give two identifiers, each written as other tools write them.
#[test]
fn add_to_when_two_projects_are_added_should_give_each_an_identifier_of_its_own() {
    // Act
    let with_first = project_at(&["Demo", "One.csproj"], &[], &["AnyCPU"]).add_to(&solution_path(), SOLUTION).expect("the project can be added");
    let with_both = project_at(&["Demo", "Two.csproj"], &[], &["AnyCPU"]).add_to(&solution_path(), &with_first).expect("the project can be added");

    // Assert
    let (first, second) = (identifier_in(&with_both, "One"), identifier_in(&with_both, "Two"));
    assert_ne!(first, second);
    assert_eq!(first.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
    assert!(first.chars().all(|character| character == '-' || character.is_ascii_digit() || ('A'..='F').contains(&character)), "{first}");
}

/// Covers FILEOP-090: a file whose parts have no end is left alone, with the part that is wrong.
#[test]
fn add_to_when_a_part_of_a_sln_has_no_end_should_name_it() {
    // Arrange
    let project = project_at(&["Demo", "Lib.csproj"], &[], &["AnyCPU"]);
    let cases = [
        ("Project", SOLUTION.replace("EndProject\r\nGlobal", "Global")),
        ("Global", SOLUTION.replace("EndGlobal\r\n", "")),
        ("SolutionConfigurationPlatforms", SOLUTION.replace("Staging|Any CPU = Staging|Any CPU\r\n\tEndGlobalSection\r\n", "")),
        ("ProjectConfigurationPlatforms", SOLUTION.replace("Debug|Any CPU  \r\n\tEndGlobalSection\r\n", "Debug|Any CPU\r\n")),
    ];

    for (part, text) in cases {
        // Act
        let error = project.add_to(&solution_path(), &text).expect_err("a broken file is left alone");

        // Assert
        assert!(matches!(&error, ProjectAdditionError::Broken(_)), "{part}: {error:?}");
        assert!(error.to_string().contains(&format!("section {part} has no end")), "{part}: {error}");
    }
}
