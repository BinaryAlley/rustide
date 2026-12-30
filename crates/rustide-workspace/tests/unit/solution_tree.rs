//! Unit tests for [`SolutionTree`].

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{NodeId, NodeKey, NodeKind, ProjectKind, SolutionNode, SolutionTree};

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

/// Covers SECTX-049: the order is that of the rows, also where a solution folder comes before a project, and what a project holds is not looked at.
#[test]
fn projects_in_order_when_projects_are_in_folders_should_follow_the_rows() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let root = tree.root();
    let folder = tree.add_child(root, NodeKey::new("folder"), NodeKind::SolutionFolder, "folder".to_owned(), None);
    let places =
        [(root, "last", NodeKind::UnloadedProject), (folder, "first", NodeKind::Project(ProjectKind::CSharp)), (folder, "second", NodeKind::FailedProject)];
    for (parent, name, kind) in places {
        let project = tree.add_child(parent, NodeKey::new(name), kind, name.to_owned(), Some(PathBuf::from(name)));
        tree.add_child(project, NodeKey::new(format!("{name}/inner")), NodeKind::Folder, "inner".to_owned(), Some(PathBuf::from("inner")));
    }

    // Act
    let projects: Vec<&Path> = tree.projects_in_order().collect();

    // Assert
    assert_eq!(projects, [Path::new("first"), Path::new("second"), Path::new("last")]);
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

/// Covers OUTSIDE-062: what is in a project is known once it was read, also when that is nothing.
#[test]
fn is_loaded_project_when_the_contents_are_known_should_hold_for_that_project_alone() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let root = tree.root();
    let [empty, loading, failed] =
        [("empty", NodeKind::Project(ProjectKind::CSharp)), ("loading", NodeKind::Project(ProjectKind::CSharp)), ("failed", NodeKind::FailedProject)]
            .map(|(name, kind)| tree.add_child(root, NodeKey::new("root").child(name), kind, name.to_owned(), None));
    tree.set_project_files(empty, Arc::default());

    // Act
    let answers = [empty, loading, failed, root].map(|node_id| tree.is_loaded_project(node_id));

    // Assert
    assert_eq!(answers, [true, false, false, false]);
}

/// Covers DOCWELL-042 and DOCWELL-046: the projects a file belongs to are found by its path and returned in name order.
#[test]
fn projects_of_when_a_file_belongs_to_several_projects_should_return_them_by_name_and_its_own_first() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let root = tree.root();
    let make = |target: &mut SolutionTree, key: &str, project: &str, name: &str| {
        let path = PathBuf::from(format!("{project}/{name}.csproj"));
        let node = target.add_child(root, NodeKey::new("root").child(key), NodeKind::Project(ProjectKind::CSharp), name.to_owned(), Some(path.clone()));
        target.add_named_project(node, name, &path);
        node
    };
    let zebra = make(&mut tree, "zebra", "zoo", "Zebra");
    let beta = make(&mut tree, "beta", "b", "beta");
    tree.set_project_files(zebra, Arc::new(HashSet::from([PathBuf::from("shared/Both.cs"), PathBuf::from("zoo/Only.cs")])));
    tree.set_project_files(beta, Arc::new(HashSet::from([PathBuf::from("shared/Both.cs")])));

    // Act
    let shared = tree.projects_of(Path::new("shared/./Both.cs"));
    let only = tree.projects_of(Path::new("zoo/Only.cs"));
    let project_file = tree.projects_of(Path::new("b/beta.csproj"));
    let none = tree.projects_of(Path::new("zoo/Other.cs"));

    // Assert
    assert_eq!(shared, [beta, zebra]);
    assert_eq!(only, [zebra]);
    assert_eq!(project_file, [beta]);
    assert_eq!(none, Vec::new());
}
