//! Unit tests for [`ProjectEntries`].

use std::{fs, path::Path};

use tempfile::TempDir;

use crate::project_entries::{EntriesProblem, ProjectEntries};

/// The name of the file that the tests look for.
const NAME: &str = "Basket.cs";

/// Returns a project file with `entry` in a group.
fn project_with(entry: &str) -> String {
    format!("<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    {entry}\n  </ItemGroup>\n</Project>\n")
}

/// Covers RENAME-037 and FILEOP-091: every way in which an entry names a file is found, with the folder that it means.
#[test]
fn name_when_an_entry_names_the_file_should_find_it() {
    let folder = Path::new("/solutions/Shop");
    let entries = [
        r#"<Compile Include="Basket.cs" />"#,
        r#"<Compile Include="Other.cs; Basket.cs" />"#,
        r#"<Compile Update="./Basket.cs"><Visible>false</Visible></Compile>"#,
        r#"<Compile Remove="..\Shop\Basket.cs" />"#,
        r#"<None Include="*.cs" Exclude="Basket.cs" />"#,
        r#"<Compile Include="Bas%6Bet.cs" />"#,
        r#"<Compile Include="Bas&#107;et.cs" />"#,
        r#"<Compile Include="$(MSBuildThisFileDirectory)Basket.cs" />"#,
        r#"<Compile Update="**\Basket.cs" Link="Shown.cs" />"#,
        r#"<Compile Update="Basket.Part.cs"><DependentUpon>Basket.cs</DependentUpon></Compile>"#,
        r#"<Compile Update="Basket.Part.cs" DependentUpon="Basket.cs" />"#,
        r#"<Compile Update="Basket.Part.cs" DependentUpon="$(Shown)/Basket.cs" />"#,
    ];
    for entry in entries {
        // Act
        let is_named = ProjectEntries::parse(&project_with(entry), NAME).map(|entries| entries.name(folder, &folder.join(NAME)));

        // Assert
        assert_eq!(is_named, Ok(true), "case: {entry}");
    }
}

/// Covers RENAME-037 and FILEOP-091: a pattern that covers the file is no entry of its own, and neither is one for a file of the same name elsewhere.
#[test]
fn name_when_no_entry_names_the_file_should_not_find_it() {
    let folder = Path::new("/solutions/Shop");
    let entries = [
        "",
        r#"<Compile Update="*.cs" />"#,
        r#"<Compile Update="B*.cs" />"#,
        r#"<Compile Include="Models/Basket.cs" />"#,
        r#"<Compile Include="..\Basket.cs" />"#,
        r#"<Compile Include="MyBasket.cs;Basket.cs.txt" />"#,
        r#"<Compile Update="Models/Basket.Part.cs"><DependentUpon>Other/Basket.cs</DependentUpon></Compile>"#,
        r#"<!-- <Compile Include="Basket.cs" /> -->"#,
        "<Reference Name=\"Basket.cs\" />",
    ];
    for entry in entries {
        // Act
        let is_named = ProjectEntries::parse(&project_with(entry), NAME).map(|entries| entries.name(folder, &folder.join(NAME)));

        // Assert
        assert_eq!(is_named, Ok(false), "case: {entry}");
    }
}

#[test]
fn name_when_the_entry_is_tied_in_another_folder_should_start_from_that() {
    // Arrange
    let folder = Path::new("/solutions/Shop");
    let text = project_with(r#"<Compile Update="Models\Basket.Part.cs"><DependentUpon>Basket.cs</DependentUpon></Compile>"#);
    let entries = ProjectEntries::parse(&text, NAME).expect("the text is a project");

    // Act
    let is_named = entries.name(folder, &folder.join("Models").join(NAME));

    // Assert
    assert!(is_named);
}

#[test]
fn parse_when_the_text_is_broken_should_fail_only_with_the_name_in_it() {
    // Act
    let with_name = ProjectEntries::parse("<Project><ItemGroup><Compile Include=\"Basket.cs\"", NAME);
    let without_name = ProjectEntries::parse("<Project><ItemGroup><Compile Include=\"Other.cs\"", NAME);

    // Assert
    assert_eq!((with_name, without_name), (Err(EntriesProblem::NotAProject), Ok(ProjectEntries::default())));
}

#[test]
fn read_when_something_else_than_a_project_is_there_should_tell_it_apart() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    fs::write(folder.path().join("key.snk"), [0_u8, 159, 146, 150, 0, 1]).expect("the file can be written");

    // Act
    let read = ["key.snk", "missing.props", ""].map(|name| ProjectEntries::read(&folder.path().join(name), NAME));

    // Assert
    assert_eq!(read, [Err(EntriesProblem::NotAProject), Ok(ProjectEntries::default()), Ok(ProjectEntries::default())]);
}
