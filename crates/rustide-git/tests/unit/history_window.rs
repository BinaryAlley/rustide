//! Unit tests for constants and helpers of the Git Repository window (GITHISTORY-050).

use std::collections::BTreeSet;

use rustide_user_interface::file_icon;
use rustide_workspace::FileKind;

use crate::{
    ChangeKind, CommitFile, CommitPerson, HistoryCommit, RepositoryPath,
    commit_file_tree::CommitFileTree,
    history_window::{RESET_LINK_LABEL, commit_file_tree_row, commit_tooltip},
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

/// Covers GITBASE-090: the tooltip of a commit keeps the lines of the message, and hostile characters in names, addresses and the message are replaced.
#[test]
fn commit_tooltip_when_a_commit_holds_hostile_characters_should_replace_them() {
    // Arrange
    let person = CommitPerson { name: "Ada\u{202E}".to_owned(), email: "a\u{7}@example.invalid".to_owned() };
    let commit = HistoryCommit {
        id: "a".repeat(40),
        parents: Vec::new(),
        message: "one\r\ntwo\u{1b}".to_owned(),
        author: person.clone(),
        committer: person,
        author_date: String::new(),
        committer_date: String::new(),
        is_outgoing: false,
        is_incoming: false,
    };

    // Act
    let tooltip = commit_tooltip(&commit, None);

    // Assert
    assert!(tooltip.contains("Author: Ada\u{FFFD} <a\u{FFFD}@example.invalid>") && tooltip.ends_with("one\ntwo\u{FFFD}"), "{tooltip:?}");
}
