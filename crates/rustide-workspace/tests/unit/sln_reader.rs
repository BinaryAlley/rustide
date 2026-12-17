//! Unit tests for the `.sln` reader.

use std::path::Path;

use crate::{SolutionEntry, sln_reader::read_sln, solution_file::resolve_path};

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
