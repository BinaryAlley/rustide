//! Unit tests for flattening the tree into visible rows.

use std::{collections::HashSet, path::Path};

use rustide_workspace::{SolutionFile, SolutionNode, SolutionSession, SolutionTree};

use crate::visible_rows::{subtree_keys, visible_nodes};

/// Returns the tree of a solution with a folder holding a folder and a file, and a top-level file.
fn sample_tree() -> SolutionTree {
    let text = r#"<Solution>
  <Folder Name="/src/"><File Path="src/readme.md" /></Folder>
  <Folder Name="/src/tools/"><File Path="src/tools/notes.md" /></Folder>
  <File Path="build.md" />
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), text).expect("the sample is a valid slnx file");
    SolutionSession::new(solution).build_tree()
}

/// Returns the texts of the visible rows with their depths.
fn visible_texts(tree: &SolutionTree, expanded: &HashSet<rustide_workspace::NodeKey>) -> Vec<(usize, String)> {
    visible_nodes(tree, expanded).into_iter().filter_map(|entry| tree.node(entry.node_id).map(|node| (entry.depth, node.text().to_owned()))).collect()
}

#[test]
fn visible_nodes_when_nothing_is_expanded_should_show_the_root_and_its_children() {
    // Arrange
    let tree = sample_tree();

    // Act
    let rows = visible_texts(&tree, &HashSet::new());

    // Assert
    let texts: Vec<(usize, &str)> = rows.iter().map(|(depth, text)| (*depth, text.as_str())).collect();
    assert_eq!(texts, [(0, "Solution 'Sample' (0 of 0 projects)"), (1, "src"), (1, "build.md")]);
}

#[test]
fn visible_nodes_when_a_folder_is_expanded_should_show_its_children_below_it_one_level_deeper() {
    // Arrange
    let tree = sample_tree();
    let source_folder = tree.node(tree.root()).and_then(|root| root.children().first().copied()).and_then(|id| tree.node(id)).expect("the src folder exists");
    let expanded = HashSet::from([source_folder.key().clone()]);

    // Act
    let rows = visible_texts(&tree, &expanded);

    // Assert
    let texts: Vec<(usize, &str)> = rows.iter().map(|(depth, text)| (*depth, text.as_str())).collect();
    assert_eq!(texts, [(0, "Solution 'Sample' (0 of 0 projects)"), (1, "src"), (2, "tools"), (2, "readme.md"), (1, "build.md")]);
}

#[test]
fn subtree_keys_when_called_should_return_the_node_and_everything_below_it() {
    // Arrange
    let tree = sample_tree();

    // Act
    let all = subtree_keys(&tree, tree.root());

    // Assert
    assert_eq!(all.len(), tree.node_count());
    assert_eq!(all.first(), tree.node(tree.root()).map(SolutionNode::key));
}
