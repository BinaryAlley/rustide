//! Unit tests for flattening the tree into visible rows.

use std::{collections::HashSet, path::Path, sync::Arc};

use rustide_workspace::{NodeId, SolutionFile, SolutionNode, SolutionSession, SolutionTree};

use crate::{
    expansion::Expansion,
    shown_tree::ShownTree,
    visible_rows::{VisibleNode, VisibleRows},
};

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
    let rows = VisibleRows::new(ShownTree::Full(Arc::new(tree.clone())), &Expansion::Only(Arc::new(expanded.clone())));
    rows.rows_from(0).filter_map(|entry| tree.node(entry.node_id).map(|node| (entry.depth, node.text().to_owned()))).collect()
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

/// Returns the tree of a solution with folders in folders, some next to each other, and files in and after them.
fn nested_tree() -> SolutionTree {
    let text = r#"<Solution>
  <Folder Name="/a/"><File Path="a1" /><File Path="a2" /></Folder>
  <Folder Name="/a/b/"><File Path="b1" /></Folder>
  <Folder Name="/a/b/c/"><File Path="c1" /><File Path="c2" /></Folder>
  <Folder Name="/a/d/"><File Path="d1" /></Folder>
  <Folder Name="/e/"><File Path="e1" /></Folder>
  <File Path="z1" />
  <File Path="z2" />
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Nested.slnx"), text).expect("the sample is a valid slnx file");
    SolutionSession::new(solution).build_tree()
}

/// Returns the nodes of `tree` that can be expanded, without the root.
fn expandable_nodes(tree: &SolutionTree) -> Vec<NodeId> {
    let mut expandable = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node) = pending.pop().and_then(|node_id| tree.node(node_id)) {
        expandable.extend(node.children().iter().filter(|child| tree.node(**child).is_some_and(|found| !found.children().is_empty())));
        pending.extend(node.children());
    }
    expandable
}

/// Adds the rows of the node `node_id` at `depth` of `tree` to `rows`, as a plain walk of the tree finds them.
fn walk(tree: &SolutionTree, expanded: &[NodeId], node_id: NodeId, depth: usize, rows: &mut Vec<VisibleNode>) {
    rows.push(VisibleNode { node_id, depth });
    if depth == 0 || expanded.contains(&node_id) {
        for child in tree.node(node_id).map_or_default(|node| node.children().to_vec()) {
            walk(tree, expanded, child, depth + 1, rows);
        }
    }
}

/// Returns every set of nodes of `tree` that can be expanded together, which are all sets.
fn expansions(tree: &SolutionTree) -> Vec<Vec<NodeId>> {
    let expandable = expandable_nodes(tree);
    (0..1_usize << expandable.len())
        .map(|set| expandable.iter().enumerate().filter(|(index, _)| set >> index & 1 == 1).map(|(_, node_id)| *node_id).collect())
        .collect()
}

/// Returns the visible rows of `tree` when only `expanded` is expanded.
fn rows_with(tree: &Arc<SolutionTree>, expanded: &[NodeId]) -> VisibleRows {
    let keys: HashSet<_> = expanded.iter().filter_map(|node_id| tree.node(*node_id)).map(|node| node.key().clone()).collect();
    VisibleRows::new(ShownTree::Full(Arc::clone(tree)), &Expansion::Only(Arc::new(keys)))
}

#[test]
fn rows_from_when_any_nodes_are_expanded_should_agree_with_a_walk_of_the_tree() {
    // Arrange
    let tree = Arc::new(nested_tree());
    let expansions = expansions(&tree);

    for expanded in &expansions {
        let mut expected = Vec::new();
        walk(&tree, expanded, tree.root(), 0, &mut expected);

        // Act
        let rows = rows_with(&tree, expanded);

        // Assert
        assert_eq!(rows.row_count(), expected.len(), "expanded: {expanded:?}");
        for start in 0..=expected.len() + 1 {
            let found: Vec<VisibleNode> = rows.rows_from(start).collect();
            assert_eq!(found, expected.get(start..).unwrap_or_default(), "expanded: {expanded:?}, from row {start}");
        }
        for (index, row) in expected.iter().enumerate() {
            assert_eq!(rows.row_of(row.node_id), Some(index), "expanded: {expanded:?}, {row:?}");
        }
    }
    assert_eq!(expansions.len(), 32, "five folders");
}

#[test]
fn row_of_when_a_parent_is_collapsed_should_return_none() {
    // Arrange
    let tree = Arc::new(nested_tree());
    let expandable = expandable_nodes(&tree);
    let all = rows_with(&tree, &expandable);
    let none = rows_with(&tree, &[]);
    let nodes: Vec<VisibleNode> = all.rows_from(0).collect();

    for node in nodes {
        // Act
        let row = none.row_of(node.node_id);

        // Assert
        assert_eq!(row.is_some(), node.depth < 2, "{node:?}");
    }
}

#[test]
fn set_expanded_when_any_node_is_toggled_should_give_the_rows_of_the_new_expansion() {
    // Arrange
    let tree = Arc::new(nested_tree());

    for expanded in expansions(&tree) {
        for toggled in expandable_nodes(&tree) {
            let mut rows = rows_with(&tree, &expanded);
            let is_expanded = !expanded.contains(&toggled);
            let after: Vec<NodeId> =
                expandable_nodes(&tree).into_iter().filter(|node| if *node == toggled { is_expanded } else { expanded.contains(node) }).collect();

            // Act
            rows.set_expanded(toggled, is_expanded);

            // Assert
            let expected = rows_with(&tree, &after);
            let found: Vec<VisibleNode> = rows.rows_from(0).collect();
            assert_eq!(found, expected.rows_from(0).collect::<Vec<_>>(), "expanded: {expanded:?}, toggled: {toggled:?}");
            assert_eq!((rows.row_count(), rows.is_expanded(toggled)), (expected.row_count(), is_expanded), "expanded: {expanded:?}, toggled: {toggled:?}");
        }
    }
}

#[test]
fn set_expanded_when_the_node_is_the_root_or_has_no_children_should_change_nothing() {
    // Arrange
    let tree = Arc::new(nested_tree());
    let mut rows = rows_with(&tree, &[]);
    let last = rows.rows_from(0).last().expect("there are rows").node_id;

    // Act
    rows.set_expanded(tree.root(), false);
    rows.set_expanded(last, true);

    // Assert
    assert_eq!(rows.row_count(), 5, "the solution, two folders and two files");
    assert_eq!((rows.is_expanded(tree.root()), rows.is_expanded(last)), (true, false));
}

#[test]
fn collapse_all_when_called_should_leave_the_root_and_its_children() {
    // Arrange
    let tree = Arc::new(nested_tree());
    let mut rows = rows_with(&tree, &expandable_nodes(&tree));

    // Act
    rows.collapse_all();

    // Assert
    assert!(rows.rows_from(0).eq(rows_with(&tree, &[]).rows_from(0)));
}

#[test]
fn expanded_within_when_everything_is_expanded_should_return_the_node_and_everything_below_it_that_has_children() {
    // Arrange
    let tree = Arc::new(nested_tree());
    let rows = rows_with(&tree, &expandable_nodes(&tree));
    let texts_within = |text: &str| {
        let node_id = rows.rows_from(0).find(|row| tree.node(row.node_id).is_some_and(|node| node.text() == text)).map(|row| row.node_id);
        let mut texts: Vec<&str> =
            node_id.map_or_default(|found| rows.expanded_within(found)).into_iter().filter_map(|found| tree.node(found)).map(SolutionNode::text).collect();
        texts.sort_unstable();
        texts
    };

    // Act
    let [inner, middle, outer, file] = ["c", "b", "a", "z1"].map(texts_within);

    // Assert
    assert_eq!((inner, middle), (vec!["c"], vec!["b", "c"]));
    assert_eq!(outer, ["a", "b", "c", "d"], "not e, which is next to it");
    assert_eq!(file, Vec::<&str>::new());
    assert_eq!(rows.expanded_within(tree.root()).len(), 6, "every folder and the root");
}
