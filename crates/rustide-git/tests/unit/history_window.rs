//! Unit tests for constants and helpers of the Git Repository window (GITHISTORY-050).

use std::collections::BTreeSet;

use rustide_user_interface::file_icon;
use rustide_workspace::FileKind;

use crate::{
    ChangeKind, CommitFile, RepositoryPath,
    commit_file_tree::CommitFileTree,
    history_window::{RESET_LINK_LABEL, commit_file_tree_row},
};

#[test]
fn reset_link_label_should_read_reset_followed_by_the_down_triangle() {
    // Arrange
    let expected = "Reset \u{25BE}";

    // Act
    let label = RESET_LINK_LABEL;

    // Assert
    assert_eq!(label, expected, "the Reset link label is Reset followed by U+25BE DOWN-POINTING SMALL TRIANGLE");
}

#[test]
fn commit_file_tree_row_when_files_have_kinds_should_have_the_icons_of_the_git_changes_window() {
    // Arrange
    let files = ["app/Cart.cs", "gone/old.txt", "logo.png"].map(|path| CommitFile {
        path: RepositoryPath::from_bytes(path.as_bytes().to_vec()),
        old_path: None,
        kind: ChangeKind::Modified,
    });
    let collapsed: BTreeSet<String> = ["gone".to_owned()].into_iter().collect();
    let tree = CommitFileTree::build(&files, &collapsed);

    // Act
    let icons: Vec<Option<&'static str>> = tree.rows.iter().map(|row| commit_file_tree_row(row).icon).collect();

    // Assert
    let expected = ["folder-open", file_icon(FileKind::CSharp), "folder-closed", file_icon(FileKind::Image)].map(Some);
    assert_eq!(icons, expected);
}
