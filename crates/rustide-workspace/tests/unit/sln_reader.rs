//! Unit tests for the `.sln` reader.

use std::path::Path;

use crate::{
    SolutionEntry,
    sln_reader::{RuleLine, RuleLineKind, read_sln, read_sln_with_configurations},
    solution_file::resolve_path,
};

#[test]
fn read_sln_when_solution_folders_nest_projects_and_items_should_nest_them() {
    // Arrange
    let folder = Path::new("/solutions");
    let text = r#"
Microsoft Visual Studio Solution File, Format Version 12.00
Project("{2150E333-8FDC-42A3-9474-1A3956D46DE8}") = "src", "src", "{AAAAAAAA-0000-0000-0000-000000000001}"
	ProjectSection(SolutionItems) = preProject
		readme.md = readme.md
	EndProjectSection
EndProject
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "Sample.App", "src\Sample.App\Sample.App.csproj", "{BBBBBBBB-0000-0000-0000-000000000002}"
EndProject
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "Sample.Library", "Sample.Library\Sample.Library.csproj", "{CCCCCCCC-0000-0000-0000-000000000003}"
EndProject
Global
	GlobalSection(NestedProjects) = preSolution
		{bbbbbbbb-0000-0000-0000-000000000002} = {AAAAAAAA-0000-0000-0000-000000000001}
	EndGlobalSection
EndGlobal
"#;

    // Act
    let result = read_sln(folder, text);

    // Assert
    let expected = vec![
        SolutionEntry::Folder {
            name: "src".to_owned(),
            entries: vec![
                SolutionEntry::Project { name: "Sample.App".to_owned(), path: resolve_path(folder, "src/Sample.App/Sample.App.csproj") },
                SolutionEntry::File { path: resolve_path(folder, "readme.md") },
            ],
        },
        SolutionEntry::Project { name: "Sample.Library".to_owned(), path: resolve_path(folder, "Sample.Library/Sample.Library.csproj") },
    ];
    assert_eq!(result, Ok(expected));
}

#[test]
fn read_sln_when_nesting_has_a_cycle_or_missing_parent_should_keep_every_entry() {
    // Arrange
    let text = r#"
Project("{2150E333-8FDC-42A3-9474-1A3956D46DE8}") = "a", "a", "{1}"
EndProject
Project("{2150E333-8FDC-42A3-9474-1A3956D46DE8}") = "b", "b", "{2}"
EndProject
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "P", "P.csproj", "{3}"
EndProject
Global
	GlobalSection(NestedProjects) = preSolution
		{1} = {2}
		{2} = {1}
		{3} = {9}
	EndGlobalSection
EndGlobal
"#;

    // Act
    let result = read_sln(Path::new(""), text);

    // Assert
    let entries = result.expect("the text is a valid sln file");
    let mut project_paths = Vec::new();
    SolutionEntry::collect_project_paths(&entries, &mut project_paths);
    assert_eq!(project_paths.len(), 1);
    assert_ne!(entries, []);
}

#[test]
fn read_sln_when_project_line_is_incomplete_should_fail_naming_the_line() {
    // Act
    let result = read_sln(Path::new(""), "\nProject(\"{1}\") = \"Name\"\n");

    // Assert
    let error = result.expect_err("an incomplete project line must be rejected");
    assert!(error.contains("line 2"), "unexpected error: {error}");
}

#[test]
fn read_sln_when_text_has_no_projects_should_return_no_entries() {
    // Act
    let result = read_sln(Path::new(""), "Microsoft Visual Studio Solution File, Format Version 12.00\nGlobal\nEndGlobal\n");

    // Assert
    assert_eq!(result, Ok(Vec::new()));
}

/// Covers BUILDCONFIG-020, BUILDCONFIG-023: the solution's pairs and each project's mapping come from the global sections.
#[test]
fn read_sln_with_configurations_when_sections_name_pairs_should_return_the_mapping() {
    // Arrange
    let folder = Path::new("/solutions");
    let text = r#"
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "App", "App\App.csproj", "{11111111-1111-1111-1111-111111111111}"
EndProject
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "Lib", "Lib\Lib.csproj", "{22222222-2222-2222-2222-222222222222}"
EndProject
Global
	GlobalSection(SolutionConfigurationPlatforms) = preSolution
		Debug|Any CPU = Debug|Any CPU
		Release|Any CPU = Release|Any CPU
		Release|x64 = Release|x64
	EndGlobalSection
	GlobalSection(ProjectConfigurationPlatforms) = postSolution
		{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.ActiveCfg = Debug|Any CPU
		{11111111-1111-1111-1111-111111111111}.Debug|Any CPU.Build.0 = Debug|Any CPU
		{11111111-1111-1111-1111-111111111111}.Release|Any CPU.ActiveCfg = Shipping|AnyCPU
		{11111111-1111-1111-1111-111111111111}.Release|Any CPU.Deploy.0 = Shipping|AnyCPU
		{22222222-2222-2222-2222-222222222222}.Debug|Any CPU.ActiveCfg = Debug|AnyCPU
	EndGlobalSection
EndGlobal
"#;

    // Act
    let (_, configurations) = read_sln_with_configurations(folder, text).expect("the text is a valid sln file");
    let app = resolve_path(folder, "App/App.csproj");
    let lib = resolve_path(folder, "Lib/Lib.csproj");
    let shipping = configurations.selection_for(&app, "Release", "Any CPU");
    let debug_app = configurations.selection_for(&app, "Debug", "Any CPU");
    let debug_lib = configurations.selection_for(&lib, "Debug", "Any CPU");
    let release_lib = configurations.selection_for(&lib, "Release", "x64");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["Any CPU", "x64"]);
    assert_eq!((shipping.configuration.as_str(), shipping.platform.as_str(), shipping.is_built), ("Shipping", "AnyCPU", false));
    assert_eq!((debug_app.configuration.as_str(), debug_app.is_built), ("Debug", true));
    assert_eq!((debug_lib.configuration.as_str(), debug_lib.platform.as_str(), debug_lib.is_built), ("Debug", "AnyCPU", false));
    assert_eq!((release_lib.configuration.as_str(), release_lib.platform.as_str(), release_lib.is_built), ("Release", "x64", true));
}

/// Covers BUILDCONFIG-020: a solution file that names no configurations has the usual names.
#[test]
fn read_sln_with_configurations_when_there_are_no_sections_should_give_the_defaults() {
    // Act
    let (_, configurations) = read_sln_with_configurations(Path::new("/solutions"), "Global\nEndGlobal\n").expect("the text is valid");

    // Assert
    assert_eq!(configurations.configurations(), ["Debug", "Release"]);
    assert_eq!(configurations.platforms(), ["Any CPU"]);
}

#[test]
fn read_sln_with_configurations_when_mapping_lines_are_incomplete_should_ignore_them() {
    // Arrange
    let text = "Project(\"{1}\") = \"App\", \"App.csproj\", \"{11111111-1111-1111-1111-111111111111}\"\nEndProject\nGlobal\n\tGlobalSection(SolutionConfigurationPlatforms) = preSolution\n\t\tDebug|x64 = Debug|x64\n\tEndGlobalSection\n\tGlobalSection(ProjectConfigurationPlatforms) = postSolution\n\t\tgarbage\n\t\t{11111111-1111-1111-1111-111111111111}.Debug|x64.Build.0 = Debug|x64\n\tEndGlobalSection\nEndGlobal\n";

    // Act
    let (_, configurations) = read_sln_with_configurations(Path::new(""), text).expect("the text is valid");
    let selection = configurations.selection_for(Path::new("App.csproj"), "Debug", "x64");

    // Assert
    assert_eq!(selection, crate::ProjectSelection { configuration: "Debug".to_owned(), platform: "x64".to_owned(), is_built: true });
}

/// Covers BUILDCONFIG-055: a line that says how a project is built is read whatever its spelling, one of an unknown kind is told as such, and anything else is
/// none.
#[test]
fn parse_when_a_line_is_a_rule_should_tell_its_parts() {
    // Act
    let read =
        ["\t{ab}.Debug|Any CPU.ActiveCfg=Live|x64", "{AB}.Debug|Any CPU.Build.0 = Live|x64", "AB.Debug|Any CPU.Deploy.0 = Live|x64"].map(RuleLine::parse);
    let others = ["{AB}.Debug.ActiveCfg = A|B", "{AB} = {CD}", "# note", ""].map(RuleLine::parse);

    // Assert
    let kinds: Vec<RuleLineKind> = read.iter().flatten().map(|line| line.kind).collect();
    assert_eq!(kinds, [RuleLineKind::Active, RuleLineKind::Build, RuleLineKind::Other]);
    assert!(read.iter().flatten().all(|line| line.identifier == "AB" && line.value == "Live|x64"), "{read:?}");
    assert_eq!(read.map(|line| line.is_some_and(|line| line.is_for("debug", "ANY CPU"))), [true, true, false]);
    assert_eq!(others, [None, None, None, None]);
}
