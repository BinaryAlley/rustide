//! Unit tests for the branches and tags tree of the Git Repository window (GITHISTORY-011, GITHISTORY-016).

use crate::{
    BranchInfo, CommitCounts, RefsReading, TagInfo,
    history_tree::{BranchRowKind, BranchTree, BranchTreeView, is_collapsed_at_first},
};

/// Returns a branch named `name`.
fn branch(name: &str, is_remote: bool, is_current: bool, upstream: Option<&str>) -> BranchInfo {
    BranchInfo {
        name: name.to_owned(),
        is_remote,
        is_current,
        commit: "0123456789abcdef".to_owned(),
        subject: "message".to_owned(),
        author: "Ada Example".to_owned(),
        date: "2026-12-21 10:00".to_owned(),
        upstream: upstream.map(str::to_owned),
        outgoing: None,
        incoming: None,
    }
}

/// Returns the references of the example repository: `main` with `feature/cart-total`, `origin/main` and `origin/feature/x`, and tag `v1`.
fn example_refs() -> RefsReading {
    RefsReading {
        branches: vec![
            branch("feature/cart-total", false, false, None),
            branch("main", false, true, Some("origin/main")),
            branch("origin/feature/x", true, false, None),
            branch("origin/main", true, false, None),
        ],
        tags: vec![TagInfo { name: "v1".to_owned(), commit: "fedcba9876543210".to_owned(), message: String::new() }],
    }
}

/// Returns the texts of the rows, with two spaces per level.
fn texts(tree: &BranchTree) -> Vec<String> {
    tree.rows.iter().map(|row| format!("{}{}", "  ".repeat(row.depth), row.text)).collect()
}

#[test]
fn build_when_called_should_split_local_branches_into_folders_and_collapse_remotes_and_tags() {
    // Arrange
    let view = BranchTreeView::default();

    // Act
    let tree = BranchTree::build(&example_refs(), "Shop", Some(CommitCounts { outgoing: 3, incoming: 0 }), "", &view);

    // Assert
    assert_eq!(
        texts(&tree),
        vec!["Shop", "  feature", "    cart-total", "  main", "  remotes/origin", "  tags"],
        "the remotes and the tags start collapsed, and a slash divides a branch into folders"
    );
    let repository = tree.rows.first().expect("the repository row is first");
    assert_eq!(repository.suffix.as_deref(), Some(" (main)"), "the repository row names the current branch in dimmer text");
    let main = tree.rows.iter().find(|row| row.kind == BranchRowKind::LocalBranch("main".to_owned())).expect("main is shown");
    assert!(main.is_bold, "the current branch is bold");
    assert_eq!(main.counts.as_deref(), Some("3 / 0"), "the current branch shows its outgoing and incoming commits");
    assert_eq!(main.trailing_icon, Some("outgoing-incoming"));
    assert_eq!(main.icon, "branch-following", "a branch that follows one on the server has the following glyph");
}

#[test]
fn build_when_a_filter_is_given_should_keep_the_matching_branches_with_their_folders() {
    // Arrange
    let view = BranchTreeView::default();

    // Act
    let tree = BranchTree::build(&example_refs(), "Shop", None, "CART", &view);
    let remote_tree = BranchTree::build(&example_refs(), "Shop", None, "X", &view);
    let remotes = texts(&remote_tree);
    let texts = texts(&tree);

    // Assert
    assert!(texts.contains(&"  feature".to_owned()) && texts.contains(&"    cart-total".to_owned()), "the folder stays with its branch: {texts:?}");
    assert!(!texts.iter().any(|text| text.trim() == "main"), "a branch without the text is left out: {texts:?}");
    assert!(!texts.iter().any(|text| text.trim() == "remotes/origin"), "a remote without a matching branch is left out: {texts:?}");
    assert!(!texts.iter().any(|text| text.trim() == "v1"), "a tag without the text is left out: {texts:?}");
    assert!(remotes.contains(&"  remotes/origin".to_owned()), "a remote with a matching branch shows: {remotes:?}");
    assert!(remotes.contains(&"    feature".to_owned()) && remotes.contains(&"      x".to_owned()), "its folders open to show the match: {remotes:?}");
    assert!(!remotes.iter().any(|text| text.trim() == "main"), "the remote's other branch is left out: {remotes:?}");
}

#[test]
fn build_when_tags_and_remotes_are_expanded_should_show_their_children() {
    // Arrange
    let mut view = BranchTreeView::default();
    assert!(is_collapsed_at_first("tags") && is_collapsed_at_first("remotes/origin"), "remotes and tags start collapsed");
    view.set_expanded("tags", true);
    view.set_expanded("remotes/origin", true);

    // Act
    let tree = BranchTree::build(&example_refs(), "Shop", None, "", &view);
    let texts = texts(&tree);

    // Assert
    assert!(texts.contains(&"    v1".to_owned()), "the tag shows below tags: {texts:?}");
    assert!(texts.contains(&"    feature".to_owned()) && texts.contains(&"      x".to_owned()), "the remote's branch is divided by its slash: {texts:?}");
    assert!(texts.contains(&"    main".to_owned()), "the remote's main branch shows: {texts:?}");
}
