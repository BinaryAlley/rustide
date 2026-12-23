//! Unit tests for [`ProjectIndex`](crate::ProjectIndex).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{NodeId, NodeKey, NodeKind, ProjectKind, SolutionNode, SolutionTree};

/// Adds the project `name`, whose file is `path`, to `tree`, and returns its node.
fn add_project(tree: &mut SolutionTree, name: &str, path: &str) -> NodeId {
    let kind = NodeKind::Project(ProjectKind::CSharp);
    let node = tree.add_child(tree.root(), NodeKey::new("root").child(path), kind, name.to_owned(), Some(PathBuf::from(path)));
    tree.add_named_project(node, name, Path::new(path));
    node
}

/// Covers GODEF-020: the index gives the same project as the tree does, whichever way a file belongs to one: a file of one project, of several, a project
/// file, one that another project holds too, one of a project that is not loaded, a path that is not normalized, and a file of none.
#[test]
fn project_of_when_files_belong_to_projects_in_different_ways_should_answer_as_the_tree_does() {
    // Arrange
    let mut tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);
    let zebra = add_project(&mut tree, "Zebra", "zoo/Zebra.csproj");
    let beta = add_project(&mut tree, "beta", "b/beta.csproj");
    let unloaded = add_project(&mut tree, "Unloaded", "u/Unloaded.csproj");
    let twin = add_project(&mut tree, "Another Beta", "b/beta.csproj");
    tree.set_project_files(zebra, Arc::new(HashSet::from([PathBuf::from("shared/Both.cs"), PathBuf::from("zoo/Only.cs")])));
    tree.set_project_files(beta, Arc::new(HashSet::from([PathBuf::from("shared/Both.cs"), PathBuf::from("zoo/Zebra.csproj")])));
    let cases = [
        ("shared/Both.cs", Some(beta)),
        ("shared/./Both.cs", Some(beta)),
        ("zoo/Only.cs", Some(zebra)),
        ("zoo/Zebra.csproj", Some(zebra)),
        ("u/Unloaded.csproj", Some(unloaded)),
        ("b/beta.csproj", Some(twin)),
        ("zoo/Other.cs", None),
        ("", None),
    ];

    // Act
    let index = tree.project_index();

    // Assert
    for (path, expected) in cases {
        assert_eq!(index.project_of(Path::new(path)), expected, "path: {path}");
        assert_eq!(tree.project_of(Path::new(path)), expected, "path: {path}: the tree says the same");
    }
}

/// Covers the edge case of a solution without projects: no file belongs to any.
#[test]
fn project_of_when_the_solution_has_no_project_should_return_none() {
    // Arrange
    let tree = SolutionTree::with_root(SolutionNode::new(NodeKey::new("root"), NodeKind::Solution, "Solution".to_owned(), None), 1);

    // Act
    let found = tree.project_index().project_of(Path::new("shared/Both.cs"));

    // Assert
    assert_eq!(found, None);
}
