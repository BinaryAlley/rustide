//! Tests of [`EntryRename`].

use std::{env, path::PathBuf};

use super::*;

/// Returns the project file of these tests, which is not on the disk.
fn project_file() -> PathBuf {
    env::temp_dir().join("Sample.Library").join("Sample.Library.csproj")
}

/// Returns the path of `names` in the folder of the project.
fn path_of(names: &[&str]) -> PathBuf {
    names.iter().fold(project_file().with_file_name(""), |path, name| path.join(name))
}

/// Returns a project file with `entries` in an item group.
fn project_with(entries: &str) -> String {
    format!("<Project>\r\n  <ItemGroup>\r\n    {entries}\r\n  </ItemGroup>\n</Project>")
}

/// Returns the rename of `Models/Customer.cs` to `Order.cs`.
fn customer_to_order() -> EntryRename {
    EntryRename::new(path_of(&["Models", "Customer.cs"]), "Order.cs".to_owned())
}

/// Covers FILEOP-090, FILEOP-091, FILEOP-092 and FILEOP-093: only the name changes, in every attribute, and the rest stays to the byte.
#[test]
fn change_when_entries_name_the_file_should_replace_the_name_alone() {
    for (before, after) in [
        (r#"<Compile Include="Models\Customer.cs" />"#, r#"<Compile Include="Models\Order.cs" />"#),
        (r#"<Compile Update="models/customer.cs"/>"#, r#"<Compile Update="models/Order.cs"/>"#),
        (r"<None Remove='.\Models\Customer.cs' />", r"<None Remove='.\Models\Order.cs' />"),
        (r#"<None Include="a.txt; Models\Customer.cs ;b.txt" />"#, r#"<None Include="a.txt; Models\Order.cs ;b.txt" />"#),
        (r#"<Compile Include="**\*.cs" Exclude="Models\Customer.cs" />"#, r#"<Compile Include="**\*.cs" Exclude="Models\Order.cs" />"#),
        (
            r#"<None Include="Models\Customer.cs" Condition="'$(A)' == 'Customer.cs'" />"#,
            r#"<None Include="Models\Order.cs" Condition="'$(A)' == 'Customer.cs'" />"#,
        ),
    ] {
        // Act
        let changed = customer_to_order().change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(Some(project_with(after))), "case: {before}");
    }
}

/// Covers FILEOP-090 and FILEOP-091: a pattern, a file of the same name elsewhere and what is no entry stay.
#[test]
fn change_when_no_entry_names_the_file_should_change_nothing() {
    for entries in [
        r#"<Compile Remove="Models\*.cs" />"#,
        r#"<Compile Remove="Models\Customer.?s" />"#,
        r#"<Compile Include="Customer.cs" />"#,
        r#"<Compile Include="Services\Customer.cs" />"#,
        r#"<Compile Include="" />"#,
        r#"<Compile Include="$(Shared)\Other.cs" />"#,
        r"<!-- Models\Customer.cs -->",
    ] {
        // Act
        let changed = customer_to_order().change(&project_file(), &project_with(entries));

        // Assert
        assert_eq!(changed, Ok(None), "case: {entries}");
    }
}

/// Covers FILEOP-091: the files that are tied to the file follow it, whether the path starts from their folder or from that of the project.
#[test]
fn change_when_files_are_tied_to_the_file_should_change_the_ties() {
    for (before, after) in [
        (
            r#"<Compile Update="Models\Customer.Designer.cs"><DependentUpon>Customer.cs</DependentUpon></Compile>"#,
            r#"<Compile Update="Models\Customer.Designer.cs"><DependentUpon>Order.cs</DependentUpon></Compile>"#,
        ),
        (r#"<None Update="Models\a.txt" DependentUpon="Customer.cs" />"#, r#"<None Update="Models\a.txt" DependentUpon="Order.cs" />"#),
        (r#"<None Update="a.txt" DependentUpon="Models/Customer.cs" />"#, r#"<None Update="a.txt" DependentUpon="Models/Order.cs" />"#),
    ] {
        // Act
        let changed = customer_to_order().change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(Some(project_with(after))), "case: {before}");
    }
}

/// Covers FILEOP-091: the paths of everything in a renamed folder follow, and a folder whose name only begins the same does not.
#[test]
fn change_when_a_folder_is_renamed_should_change_the_paths_below_it() {
    // Arrange
    let before = project_with(r#"<None Include="Models\a.txt;Models\Models\b.txt;ModelsOfOld\c.txt" /><Folder Include="Models\" />"#);
    let after = project_with(r#"<None Include="Data\a.txt;Data\Models\b.txt;ModelsOfOld\c.txt" /><Folder Include="Data\" />"#);

    // Act
    let changed = EntryRename::new(path_of(&["Models"]), "Data".to_owned()).change(&project_file(), &before);

    // Assert
    assert_eq!(changed, Ok(Some(after)));
}

/// Covers FILEOP-076 and FILEOP-091: a name follows also when only its letter case changes, and characters that mean something to MSBuild or XML are escaped.
#[test]
fn change_when_the_name_needs_care_should_write_it_so_that_it_means_the_file() {
    let before = project_with(r#"<None Include="Models\Customer%2Ecs" />"#);
    for (new_name, written) in [("customer.cs", "customer.cs"), ("A;B&C.cs", "A%3BB&amp;C.cs"), ("100%.cs", "100%25.cs")] {
        // Act
        let changed = EntryRename::new(path_of(&["Models", "Customer.cs"]), new_name.to_owned()).change(&project_file(), &before);

        // Assert
        assert_eq!(changed, Ok(Some(before.replace("Customer%2Ecs", written))), "case: {new_name}");
    }
}

/// Covers FILEOP-091: in a project that lists its files, an entry gets the usual kind for the new extension, but not one of a kind that somebody chose.
#[test]
fn change_when_the_extension_changes_in_a_listing_project_should_change_the_usual_kind() {
    for (before, after) in [
        (r#"<Compile Include="Models\Customer.cs" />"#, r#"<None Include="Models\Order.txt" />"#),
        (r#"<Compile Include="Models\Customer.cs"><A>b</A></Compile>"#, r#"<None Include="Models\Order.txt"><A>b</A></None>"#),
        (r#"<Content Include="Models\Customer.cs" />"#, r#"<Content Include="Models\Order.txt" />"#),
    ] {
        // Arrange
        let rename = EntryRename::new(path_of(&["Models", "Customer.cs"]), "Order.txt".to_owned());

        // Act
        let listed = rename.clone().in_listing_project().change(&project_file(), &project_with(before));
        let taken_by_pattern = rename.change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(listed, Ok(Some(project_with(after))), "case: {before}");
        assert_eq!(taken_by_pattern, Ok(Some(project_with(&before.replace("Customer.cs", "Order.txt")))), "case: {before}");
    }
}

/// Covers FILEOP-097: what only MSBuild can tell is not guessed, and a text that is no project file is not changed.
#[test]
fn change_when_the_entries_cannot_be_told_should_say_so() {
    // Arrange
    let by_property = project_with(r#"<Compile Include="$(Shared)\Customer.cs" />"#);

    // Act
    let unclear = customer_to_order().change(&project_file(), &by_property);
    let broken = customer_to_order().change(&project_file(), "<Project><ItemGroup></Project>");

    // Assert
    assert_eq!(unclear, Err(EntryChangeError::Unclear { path: project_file(), item: "Customer.cs".to_owned() }));
    assert!(matches!(broken, Err(EntryChangeError::NotAProject { .. })), "{broken:?}");
}

/// Covers FILEOP-223: a pattern that takes something in the renamed folder out follows the folder, and any other pattern stays.
#[test]
fn change_when_a_folder_with_exclusions_is_renamed_should_change_their_patterns() {
    for (before, after) in [
        (r#"<Compile Remove="Models\**" />"#, r#"<Compile Remove="Data\**" />"#),
        (r#"<None Remove="a.txt;models/Old/*.txt" />"#, r#"<None Remove="a.txt;Data/Old/*.txt" />"#),
        (r#"<Compile Remove="Models\Customer.cs" />"#, r#"<Compile Remove="Data\Customer.cs" />"#),
        (r#"<Compile Include="Models\**" />"#, ""),
        (r#"<Compile Remove="**\Models\*.cs" />"#, ""),
        (r#"<Compile Remove="ModelsOfOld\**" />"#, ""),
    ] {
        // Act
        let changed = EntryRename::new(path_of(&["Models"]), "Data".to_owned()).change(&project_file(), &project_with(before));

        // Assert
        let expected = (!after.is_empty()).then(|| project_with(after));
        assert_eq!(changed, Ok(expected), "case: {before}");
    }
}
