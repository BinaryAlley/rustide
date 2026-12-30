//! Tests of [`EntryRemoval`].

use std::{env, path::PathBuf};

use super::*;

/// Returns the project file of these tests, which is not on the disk.
fn project_file() -> PathBuf {
    env::temp_dir().join("Sample.Library").join("Sample.Library.csproj")
}

/// Returns the path of `name`, written with `/`, in the folder of the project.
fn path_of(name: &str) -> PathBuf {
    name.split('/').fold(project_file().with_file_name(""), |path, part| path.join(part))
}

/// Returns a project file with `entries` in an item group beside another group, with mixed line endings and a comment.
fn project_with(entries: &str) -> String {
    format!("<Project>\r\n\t<!-- kept -->\n  <ItemGroup>\r\n    <None Include='a.txt'/>\r\n{entries}  </ItemGroup>\n</Project>")
}

/// Returns the removal of the files and folders `names`.
fn removal_of(names: &[&str]) -> EntryRemoval {
    EntryRemoval::new(names.iter().map(|name| path_of(name)))
}

/// Covers FILEOP-090, FILEOP-091 and FILEOP-092: the entry of a deleted file goes with its line, also one under a condition, and the rest stays to the byte.
#[test]
fn change_when_entries_name_the_file_should_take_them_out_alone() {
    let cases = [
        ("    <Compile Include=\"Models\\Customer.cs\" />\r\n", ""),
        ("    <Compile Update=\"Models/Customer.cs\"/>\n", ""),
        ("    <None Remove='.\\Models\\Customer.cs' />\r\n    <None Include=\"b.txt\" />\r\n", "    <None Include=\"b.txt\" />\r\n"),
        ("    <None Include=\"Models\\Customer.cs\" Condition=\"'$(A)' == 'B'\">\r\n      <Link>x</Link>\r\n    </None>\r\n", ""),
        ("    <None Include=\"Models%5cCustomer.cs\" /><None Include=\"b.txt\" />\r\n", "    <None Include=\"b.txt\" />\r\n"),
        ("    <None Include=\"b.txt; Models\\Customer.cs ;c.txt\" />\r\n", "    <None Include=\"b.txt;c.txt\" />\r\n"),
        ("    <None Include=\"Models\\Customer.cs;b.txt\" />\r\n", "    <None Include=\"b.txt\" />\r\n"),
        ("    <None Include=\"b.txt;Models\\Customer.cs;Models/Customer.cs\" />\r\n", "    <None Include=\"b.txt\" />\r\n"),
        ("    <None Include=\"Models\\Customer.cs;Models/Customer.cs;\" />\r\n", ""),
        ("    <Compile Include=\"**\\*.cs\"\r\n      Exclude=\"Models\\Customer.cs\" />\r\n", "    <Compile Include=\"**\\*.cs\" />\r\n"),
        ("    <Compile Include=\"**\\*.cs\" Exclude='x.cs;Models\\Customer.cs' />\r\n", "    <Compile Include=\"**\\*.cs\" Exclude='x.cs' />\r\n"),
    ];
    for (before, after) in cases {
        // Act
        let changed = removal_of(&["Models/Customer.cs"]).change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(Some(project_with(after))), "case: {before}");
    }
}

/// Covers FILEOP-090 and FILEOP-091: patterns, files of the same name elsewhere, longer names and what is no entry stay.
#[test]
fn change_when_no_entry_names_the_file_should_change_nothing() {
    for entry in [
        r#"<Compile Remove="Models\*.cs" />"#,
        r#"<Compile Remove="$(Folder)\Customer.?s" />"#,
        r#"<Compile Include="Customer.cs" />"#,
        r#"<Compile Include="Services\Customer.cs" />"#,
        r#"<Compile Include="Models\Customer.cs.txt" />"#,
        r#"<Compile Include="" />"#,
        r#"<Compile Include="$(Shared)\Other.cs" />"#,
        r"<!-- Models\Customer.cs -->",
    ] {
        // Act
        let changed = removal_of(&["Models/Customer.cs"]).change(&project_file(), &project_with(entry));

        // Assert
        assert_eq!(changed, Ok(None), "case: {entry}");
    }
}

/// Covers FILEOP-091: the ties to a deleted file go from the entries of the files that stay.
#[test]
fn change_when_files_are_tied_to_the_file_should_take_the_ties_out() {
    let cases = [
        (
            "    <Compile Update=\"Models\\A.cs\">\r\n      <AutoGen>True</AutoGen>\r\n      <DependentUpon>Customer.cs</DependentUpon>\r\n    </Compile>\r\n",
            "    <Compile Update=\"Models\\A.cs\">\r\n      <AutoGen>True</AutoGen>\r\n    </Compile>\r\n",
        ),
        ("    <Compile Update=\"Models\\A.cs\" DependentUpon=\"Customer.cs\" />\r\n", "    <Compile Update=\"Models\\A.cs\" />\r\n"),
    ];
    for (before, after) in cases {
        // Act
        let changed = removal_of(&["Models/Customer.cs"]).change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(Some(project_with(after))), "case: {before}");
    }
}

/// Covers FILEOP-091 and FILEOP-143: a group that is empty afterwards goes with the blank line above it, however many entries went with it, and one with a
/// comment in it stays.
#[test]
fn change_when_a_group_is_empty_afterwards_should_take_it_out() {
    // Arrange
    let text = "<Project>\n\n  <PropertyGroup />\n\n  <ItemGroup>\n    <Compile Include=\"A.cs\" />\n    <Compile Include=\"B.cs\" />\n  </ItemGroup>\n\n  \
                <ItemGroup>\n    <!-- why -->\n    <None Include=\"A.cs\" />\n  </ItemGroup>\n\n</Project>\n";

    // Act
    let changed = removal_of(&["A.cs", "B.cs"]).change(&project_file(), text);

    // Assert
    let expected = "<Project>\n\n  <PropertyGroup />\n\n  <ItemGroup>\n    <!-- why -->\n  </ItemGroup>\n\n</Project>\n";
    assert_eq!(changed, Ok(Some(expected.to_owned())));
}

/// Covers FILEOP-091: with a folder the entries of everything in it go, and its own.
#[test]
fn change_when_a_folder_goes_should_take_out_what_lies_in_it() {
    // Arrange
    let entries =
        "    <Folder Include=\"Models\\\" />\r\n    <Compile Include=\"Models\\Old\\A.cs\" />\r\n    <Compile Include=\"ModelsOfOthers\\A.cs\" />\r\n";

    // Act
    let changed = removal_of(&["Models"]).change(&project_file(), &project_with(entries));

    // Assert
    assert_eq!(changed, Ok(Some(project_with("    <Compile Include=\"ModelsOfOthers\\A.cs\" />\r\n"))));
}

/// Covers FILEOP-097: a name behind a property and a text that is no project file stop the change, with the name of the item.
#[test]
fn change_when_only_msbuild_can_tell_should_say_so() {
    // Arrange
    let removal = removal_of(&["Models/Customer.cs"]);
    let (by_property, broken) = (project_with(r#"<Compile Include="$(Shared)\customer.cs" />"#), "<Project><ItemGroup>");

    // Act
    let refusals = [by_property.as_str(), broken].map(|text| removal.change(&project_file(), text).expect_err("nobody can tell").to_string());

    // Assert
    let [unclear, invalid] = refusals;
    assert_eq!(unclear, "Sample.Library.csproj names Customer.cs by a property, so it has to be changed there by hand first.");
    assert!(invalid.starts_with("Sample.Library.csproj cannot be read as a project file: "), "message: {invalid}");
}

/// Covers FILEOP-142: what lies in a folder that goes counts with it, and a folder whose name only begins the same does not.
#[test]
fn covers_when_the_path_lies_in_a_folder_should_be_true() {
    // Arrange
    let removal = removal_of(&["Models"]);

    // Act
    let covered = ["Models", "Models/Old/A.cs", "ModelsOfOthers/A.cs", "A.cs"].map(|name| removal.covers(&path_of(name)));

    // Assert
    assert_eq!(covered, [true, true, false, false]);
}
