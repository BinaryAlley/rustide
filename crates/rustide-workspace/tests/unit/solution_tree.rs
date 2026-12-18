//! Unit tests for [`SolutionTree`].

use crate::{NodeId, NodeKey, NodeKind, SolutionNode, SolutionTree};

#[test]
fn add_child_when_parent_exists_should_append_to_its_children() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 3);
    let root = tree.root();

    // Act
    let child = tree.add_child(root, NodeKey::new("root/a"), NodeKind::SolutionFolder, "a".to_owned(), None);

    // Assert
    assert_eq!(tree.node(root).map(SolutionNode::children), Some(&[child][..]));
    assert_eq!(tree.node(child).map(SolutionNode::text), Some("a"));
    assert_eq!(tree.node_count(), 2);
    assert_eq!(tree.version(), 3);
}

#[test]
fn add_child_when_parent_is_unknown_should_leave_the_node_unreachable() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);

    // Act
    let orphan = tree.add_child(NodeId::new(99), NodeKey::new("orphan"), NodeKind::Folder, "orphan".to_owned(), None);

    // Assert
    assert!(tree.node(tree.root()).is_some_and(|root| root.children().is_empty()));
    assert!(tree.node(orphan).is_some());
}

#[test]
fn find_when_key_exists_should_return_its_node_and_otherwise_none() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let child = tree.add_child(tree.root(), NodeKey::new("root").child("a"), NodeKind::Folder, "a".to_owned(), None);

    // Act
    let found = tree.find(&NodeKey::new("root/a"));
    let missing = tree.find(&NodeKey::new("root/b"));

    // Assert
    assert_eq!(found, Some(child));
    assert_eq!(missing, None);
}

#[test]
fn node_when_identifier_is_out_of_range_should_return_none() {
    // Arrange
    let tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);

    // Act
    let node = tree.node(NodeId::new(usize::MAX));

    // Assert
    assert_eq!(node, None);
}

#[test]
fn find_when_two_nodes_share_a_key_should_return_the_first() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let first = tree.add_child(tree.root(), NodeKey::new("root/a"), NodeKind::SolutionFolder, "a".to_owned(), None);
    let second = tree.add_child(tree.root(), NodeKey::new("root/a"), NodeKind::SolutionFolder, "a".to_owned(), None);

    // Act
    let found = tree.find(&NodeKey::new("root/a"));

    // Assert
    assert_ne!(first, second);
    assert_eq!(found, Some(first));
    assert_eq!(tree.find(&NodeKey::new("root")), Some(tree.root()), "the root is found as well");
}

#[test]
fn parent_when_called_should_lead_from_a_node_to_the_root() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let root = tree.root();
    let folder = tree.add_child(root, NodeKey::new("root/a"), NodeKind::SolutionFolder, "a".to_owned(), None);
    let file = tree.add_child(folder, NodeKey::new("root/a/b"), NodeKind::Folder, "b".to_owned(), None);
    let orphan = tree.add_child(NodeId::new(99), NodeKey::new("orphan"), NodeKind::Folder, "orphan".to_owned(), None);

    // Act
    let parents = [root, folder, file, orphan].map(|node_id| tree.node(node_id).and_then(SolutionNode::parent));

    // Assert
    assert_eq!(parents, [None, Some(root), Some(folder), None]);
}
