//! Unit tests for the tree of a commit's files (GITHISTORY-050).

use std::{collections::BTreeSet, path::MAIN_SEPARATOR_STR};

use rustide_user_interface::file_icon;
use rustide_workspace::FileKind;

use crate::{ChangeKind, CommitFile, RepositoryPath, commit_file_tree::CommitFileTree};

/// Returns a file at `path` with `kind`.
fn file(path: &str, kind: ChangeKind) -> CommitFile {
    CommitFile { path: RepositoryPath::from_bytes(path.as_bytes().to_vec()), old_path: None, kind }
}

/// Returns the texts of the rows, with two spaces per level.
fn texts(tree: &CommitFileTree) -> Vec<String> {
    tree.rows.iter().map(|row| format!("{}{}", "  ".repeat(row.depth), row.text)).collect()
}

#[test]
fn build_when_called_should_group_files_into_folders_without_the_repository_row() {
    // Arrange
    let files = [file("src/Cart.cs", ChangeKind::Modified), file("Readme.md", ChangeKind::Added)];

    // Act
    let tree = CommitFileTree::build(&files, &BTreeSet::new());

    // Assert
    assert_eq!(texts(&tree), vec!["src", "  Cart.cs", "Readme.md"], "folders come before files, and there is no repository row");
    assert!(tree.rows.first().is_some_and(|row| row.is_folder && row.is_expanded == Some(true)));
    assert!(tree.rows.iter().any(|row| row.path.as_ref().is_some_and(|path| path.to_shown_text() == "Readme.md")));
}

#[test]
fn build_when_a_folder_is_collapsed_should_hide_its_files() {
    // Arrange
    let files = [file("src/Cart.cs", ChangeKind::Modified)];
    let collapsed: BTreeSet<String> = ["src".to_owned()].into_iter().collect();

    // Act
    let tree = CommitFileTree::build(&files, &collapsed);

    // Assert
    assert_eq!(texts(&tree), vec!["src"]);
    assert_eq!(tree.rows.first().and_then(|row| row.is_expanded), Some(false));
}

#[test]
fn icon_name_when_rows_are_built_should_be_that_of_the_git_changes_window() {
    // Arrange
    let files = ["app/Cart.cs", "app/logo.png", "gone/old.txt", "notes.txt"].map(|path| file(path, ChangeKind::Modified));
    let collapsed: BTreeSet<String> = ["gone".to_owned()].into_iter().collect();
    let tree = CommitFileTree::build(&files, &collapsed);

    // Act
    let icons: Vec<(&str, &str)> = tree.rows.iter().map(|row| (row.text.as_str(), row.icon_name())).collect();

    // Assert
    let expected = [
        ("app", "folder-open"),
        ("Cart.cs", file_icon(FileKind::CSharp)),
        ("logo.png", file_icon(FileKind::Image)),
        ("gone", "folder-closed"),
        ("notes.txt", file_icon(FileKind::Other)),
    ];
    assert_eq!(icons, expected);
}

#[test]
fn build_when_a_folder_holds_nothing_but_one_folder_should_join_them_into_one_row() {
    // Arrange
    let files = ["src/main/java/App.java", "src/main/java/deep/er/Tool.java", "docs/a/One.md", "docs/Two.md"].map(|path| file(path, ChangeKind::Modified));
    let joined = |names: &[&str]| names.join(MAIN_SEPARATOR_STR);
    let collapsed: BTreeSet<String> = ["src/main/java/deep/er".to_owned()].into_iter().collect();

    // Act
    let tree = CommitFileTree::build(&files, &collapsed);

    // Assert
    let expected = vec![
        "docs".to_owned(),
        "  a".to_owned(),
        "    One.md".to_owned(),
        "  Two.md".to_owned(),
        joined(&["src", "main", "java"]),
        format!("  {}", joined(&["deep", "er"])),
        "  App.java".to_owned(),
    ];
    assert_eq!(texts(&tree), expected);
    let folders: Vec<&str> = tree.rows.iter().filter(|row| row.is_folder).map(|row| row.tooltip.as_str()).collect();
    assert_eq!(folders, ["docs", "docs/a", "src/main/java", "src/main/java/deep/er"], "a joined row stands for its last folder");
}

#[test]
fn key_of_folder_when_folders_are_joined_should_be_that_of_their_row() {
    // Arrange
    let files = ["src/main/java/App.java", "src/main/java/deep/er/Tool.java", "srcs/One.cs", "top.txt"].map(|path| file(path, ChangeKind::Modified));
    let cases = [
        ("src", Some("src/main/java")),
        ("src/main", Some("src/main/java")),
        ("src/main/java", Some("src/main/java")),
        ("src/main/java/deep", Some("src/main/java/deep/er")),
        ("srcs", Some("srcs")),
        ("sr", None),
        ("top.txt", None),
        ("", None),
    ];

    for (folder, expected) in cases {
        // Act
        let key = CommitFileTree::key_of_folder(&files, folder);

        // Assert
        assert_eq!(key.as_deref(), expected, "folder: {folder}");
    }
}
