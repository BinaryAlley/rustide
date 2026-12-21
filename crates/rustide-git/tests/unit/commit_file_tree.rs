//! Unit tests for the tree of a commit's files (GITHISTORY-050).

use std::collections::BTreeSet;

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
