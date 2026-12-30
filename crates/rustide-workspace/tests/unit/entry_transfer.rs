//! Tests of [`EntryTransfer`].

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

/// Returns the path of `name` in a folder beside that of the project.
fn path_beside(name: &str) -> PathBuf {
    env::temp_dir().join("shared").join(name)
}

/// Returns an entry of the type `kind` for the file at `path` alone.
fn entry(kind: &str, path: PathBuf) -> AddedEntry {
    AddedEntry { path, kind: kind.to_owned(), tied_to: None, link: None }
}

/// Returns a project file with `entries` in an item group, with a comment and line endings of Windows.
fn project_with(entries: &str) -> String {
    format!("<Project>\r\n  <!-- kept -->\r\n  <ItemGroup>\r\n{entries}  </ItemGroup>\r\n</Project>\r\n")
}

/// Covers FILEOP-090, FILEOP-091 and FILEOP-093: a file and what lies in a folder get their new paths in their places, with the separators that they have.
#[test]
fn change_when_items_move_should_write_their_new_paths_alone() {
    let moves = [(path_of("Models/Customer.cs"), path_of("Services/Customer.cs")), (path_of("Texts"), path_of("Data/Texts"))];
    let cases = [
        ("    <Compile Include=\"Models\\Customer.cs\" />\r\n", "    <Compile Include=\"Services\\Customer.cs\" />\r\n"),
        ("    <Compile Update='Models/Customer.cs'>\r\n    </Compile>\r\n", "    <Compile Update='Services/Customer.cs'>\r\n    </Compile>\r\n"),
        ("    <None Include=\"a.txt; Models\\Customer.cs ;b.txt\" />\r\n", "    <None Include=\"a.txt; Services\\Customer.cs ;b.txt\" />\r\n"),
        ("    <None Include=\"Texts\\de\\a.txt\" />\r\n", "    <None Include=\"Data\\Texts\\de\\a.txt\" />\r\n"),
        ("    <Folder Include=\"Texts\\\" />\r\n", "    <Folder Include=\"Data\\Texts\\\" />\r\n"),
    ];
    for (before, after) in cases {
        // Act
        let changed = EntryTransfer::new(&moves, [], Vec::new()).change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(Some(project_with(after))), "case: {before}");
    }
}

/// Covers FILEOP-090 and FILEOP-125: files tied by their name alone keep their tie, and what is not about the file stays.
#[test]
fn change_when_nothing_names_the_file_should_change_nothing() {
    let moves = [(path_of("Models/Customer.cs"), path_of("Services/Customer.cs"))];
    for entries in [
        "    <Compile Include=\"Customer.cs\" />\r\n",
        "    <Compile Remove=\"Models\\*.cs\" />\r\n",
        "    <Compile Include=\"Models\\Other.cs\">\r\n      <DependentUpon>Customer.cs</DependentUpon>\r\n    </Compile>\r\n",
    ] {
        // Act
        let changed = EntryTransfer::new(&moves, [], Vec::new()).change(&project_file(), &project_with(entries));

        // Assert
        assert_eq!(changed, Ok(None), "case: {entries}");
    }
}

/// Covers FILEOP-091 and FILEOP-093: a new entry stands behind the last one of its kind, indented as that, or else at the end of the group.
#[test]
fn change_when_files_are_added_should_put_their_entries_behind_those_of_their_kind() {
    // Arrange
    let before = project_with("    <Compile Include=\"Models\\A.cs\" />\r\n    <None Include=\"a.txt\" />\r\n");
    let tied = AddedEntry { tied_to: Some("B.cs".to_owned()), ..entry("Compile", path_of("Models/B.Designer.cs")) };
    let added = vec![entry("Compile", path_of("Models/B & C.cs")), tied, entry("EmbeddedResource", path_of("Texts.resx"))];

    // Act
    let changed = EntryTransfer::new(&[], [], added).change(&project_file(), &before);

    // Assert
    let after = project_with(concat!(
        "    <Compile Include=\"Models\\A.cs\" />\r\n",
        "    <Compile Include=\"Models\\B &amp; C.cs\" />\r\n",
        "    <Compile Include=\"Models\\B.Designer.cs\"><DependentUpon>B.cs</DependentUpon></Compile>\r\n",
        "    <None Include=\"a.txt\" />\r\n",
        "    <EmbeddedResource Include=\"Texts.resx\" />\r\n",
    ));
    assert_eq!(changed, Ok(Some(after)));
}

/// Covers FILEOP-091: a group that counts under a condition alone gets no new entry, and a project without a group gets one.
#[test]
fn change_when_no_group_always_counts_should_make_one() {
    for before in ["<Project>\n  <ItemGroup Condition=\"'$(A)' == 'B'\">\n    <Compile Include=\"A.cs\" />\n  </ItemGroup>\n</Project>\n", "<Project />\n"] {
        // Act
        let changed = EntryTransfer::new(&[], [], vec![entry("Compile", path_of("B.cs"))]).change(&project_file(), before);

        // Assert
        let after = changed.expect("the text is a project").expect("an entry is new");
        assert!(after.contains("  <ItemGroup>\n    <Compile Include=\"B.cs\" />\n  </ItemGroup>\n</Project>"), "{after}");
        assert_eq!(after.matches("B.cs").count(), 1, "{after}");
    }
}

/// Covers FILEOP-036: a new link has its place in the tree, and one that goes elsewhere gets that place and keeps everything else.
#[test]
fn change_when_a_link_is_added_or_moves_should_write_its_place() {
    // Arrange
    let shared = path_beside("One.cs");
    let link = AddedEntry { link: Some("Models/One.cs".to_owned()), ..entry("Compile", shared.clone()) };
    let include = "Include=\"..\\shared\\One.cs\"";
    let cases = [
        (format!("    <Compile {include} />\r\n"), format!("    <Compile {include} Link=\"Models\\One.cs\" />\r\n")),
        (
            format!("    <Compile {include} Link=\"One.cs\" Visible=\"true\" />\r\n"),
            format!("    <Compile {include} Link=\"Models\\One.cs\" Visible=\"true\" />\r\n"),
        ),
        (
            format!("    <Compile {include}>\r\n      <Link>Old\\One.cs</Link>\r\n    </Compile>\r\n"),
            format!("    <Compile {include}>\r\n      <Link>Models\\One.cs</Link>\r\n    </Compile>\r\n"),
        ),
    ];

    // Act
    let added = EntryTransfer::new(&[], [], vec![link]).change(&project_file(), &project_with("    <Compile Include=\"A.cs\" />\r\n"));
    let moved = cases.map(|(before, after)| {
        (EntryTransfer::new(&[], [(shared.clone(), "Models/One.cs".to_owned())], Vec::new()).change(&project_file(), &project_with(&before)), after)
    });

    // Assert
    let expected = format!("    <Compile Include=\"A.cs\" />\r\n    <Compile {include} Link=\"Models\\One.cs\" />\r\n");
    assert_eq!(added, Ok(Some(project_with(&expected))));
    for (changed, after) in moved {
        assert_eq!(changed, Ok(Some(project_with(&after))));
    }
}

/// Covers FILEOP-097: a text that is no project file is refused with the reason.
#[test]
fn change_when_the_text_is_no_project_should_refuse_it() {
    for text in ["<Project><ItemGroup></Project>", ""] {
        // Act
        let changed = EntryTransfer::new(&[], [], vec![entry("Compile", path_of("B.cs"))]).change(&project_file(), text);

        // Assert
        assert!(matches!(changed, Err(EntryChangeError::NotAProject { .. })), "{text}: {changed:?}");
    }
}

/// Covers FILEOP-223: a pattern that takes something in the moved folder out follows the folder, and any other pattern stays.
#[test]
fn change_when_a_folder_with_exclusions_moves_should_change_their_patterns() {
    let moves = [(path_of("Models"), path_of("Data/Models"))];
    for (before, after) in [
        ("    <Compile Remove=\"Models\\**\" />\r\n", Some("    <Compile Remove=\"Data\\Models\\**\" />\r\n")),
        ("    <None Remove=\"a.txt; Models/Old/*.txt\" />\r\n", Some("    <None Remove=\"a.txt; Data/Models/Old/*.txt\" />\r\n")),
        ("    <Compile Include=\"Models\\**\" />\r\n", None),
        ("    <Compile Remove=\"**\\Models\\*.cs\" />\r\n", None),
    ] {
        // Act
        let changed = EntryTransfer::new(&moves, [], Vec::new()).change(&project_file(), &project_with(before));

        // Assert
        assert_eq!(changed, Ok(after.map(project_with)), "case: {before}");
    }
}
