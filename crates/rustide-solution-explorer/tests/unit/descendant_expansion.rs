//! Unit tests for expanding a node with everything below it.

use std::{path::Path, sync::Arc};

use rustide_workspace::{NodeId, SolutionFile, SolutionSession, SolutionTree};

use crate::{descendant_expansion::DescendantExpansion, explorer_tree::ExplorerTree};

/// Returns the tree of a solution with the folder `docs`, which holds a file, and `src`, which holds `tools` and `views` with a file each.
fn sample_tree() -> Arc<SolutionTree> {
    let text = r#"<Solution>
  <Folder Name="/docs/"><File Path="readme.md" /></Folder>
  <Folder Name="/src/" />
  <Folder Name="/src/tools/"><File Path="notes.md" /></Folder>
  <Folder Name="/src/views/"><File Path="main.md" /></Folder>
</Solution>"#;
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), text).expect("the sample is a valid slnx file");
    Arc::new(SolutionSession::new(solution).build_tree())
}

/// Returns the texts of the visible rows of `tree` below the solution.
fn texts(tree: &ExplorerTree) -> Vec<String> {
    tree.rows().rows_from(1).filter_map(|row| tree.node(row.node_id)).map(|node| node.text().to_owned()).collect()
}

/// Returns the visible node of `tree` whose text is `text`.
fn visible_node(tree: &ExplorerTree, text: &str) -> NodeId {
    let found = tree.rows().rows_from(0).find(|row| tree.node(row.node_id).is_some_and(|node| node.text() == text));
    found.expect("the node is visible").node_id
}

/// Covers SETREE-036: the node and all below it are expanded, and what was expanded elsewhere stays.
#[test]
fn new_when_a_node_has_nodes_below_it_should_expand_all_of_them_and_nothing_else() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree());
    let cases = [("src", vec!["docs", "src", "tools", "notes.md", "views", "main.md"]), ("docs", vec!["docs", "readme.md", "src"])];

    for (text, expected) in cases {
        let node_id = visible_node(&tree, text);

        // Act
        let worked_out = DescendantExpansion::new(tree.rows().tree().clone(), tree.expansion().clone(), node_id);
        let replaced = tree.finish_expanding(worked_out);

        // Assert
        assert_eq!(texts(&tree), expected, "from {text}");
        assert_eq!(replaced.rows.row_count(), 3, "from {text}");
        tree.collapse_all();
    }
}

/// Covers SETREE-036 and SETREE-011: from the solution everything is expanded, and the solution is not among the nodes that are.
#[test]
fn new_when_the_node_is_the_solution_should_expand_everything_below_it() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree());
    let root = tree.solution_tree().root();

    // Act
    let worked_out = DescendantExpansion::new(tree.rows().tree().clone(), tree.expansion().clone(), root);
    tree.finish_expanding(worked_out);

    // Assert
    assert_eq!(tree.rows().row_count(), tree.solution_tree().node_count());
    assert!(!tree.is_expanded(root));
}

/// Covers SETREE-036: what the user expanded while it was worked out is kept.
#[test]
fn finish_expanding_when_a_node_was_expanded_meanwhile_should_keep_it_expanded() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree());
    let (docs, source) = (visible_node(&tree, "docs"), visible_node(&tree, "src"));
    let worked_out = DescendantExpansion::new(tree.rows().tree().clone(), tree.expansion().clone(), source);
    tree.set_expanded(docs, true);

    // Act
    tree.finish_expanding(worked_out);

    // Assert
    assert_eq!(texts(&tree), ["docs", "readme.md", "src", "tools", "notes.md", "views", "main.md"]);
    assert!(tree.is_expanded(docs) && tree.is_expanded(source));
}

/// Covers SETREE-036 and SETREE-044: while the rows of a later snapshot are built too, only what the user did since the nodes began to expand is kept, and what
/// was collapsed before is expanded with the others.
#[test]
fn finish_expanding_when_a_later_snapshot_is_followed_too_should_keep_only_what_changed_since_it_began() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree());
    let (docs, source) = (visible_node(&tree, "docs"), visible_node(&tree, "src"));
    tree.set_expanded(source, true);
    let tools = visible_node(&tree, "tools");
    tree.set_expanded(tools, true);
    tree.begin_following();
    tree.set_expanded(tools, false);
    let expansion = tree.begin_expanding();
    let worked_out = DescendantExpansion::new(tree.rows().tree().clone(), expansion, source);
    tree.set_expanded(docs, true);

    // Act
    tree.finish_expanding(worked_out);

    // Assert
    assert_eq!(texts(&tree), ["docs", "readme.md", "src", "tools", "notes.md", "views", "main.md"]);
    assert!(!tree.lists_changes(), "so much changed at once that the rows of the later snapshot are to be built again");
}
