//! Unit tests for the selection of several nodes (FILEOP-140, FILEOP-144).

use std::{path::Path, sync::Arc};

use rustide_user_interface::SelectionChange;
use rustide_workspace::{NodeId, SolutionFile, SolutionSession, SolutionTree};

use crate::{expansion::Expansion, node_selection::NodeSelection, shown_tree::ShownTree, visible_rows::VisibleRows};

/// Returns the rows of a solution that holds the files `names`.
fn rows_with(names: &[&str]) -> Arc<VisibleRows> {
    let files = names.iter().map(|name| format!("<File Path=\"{name}\" />")).collect::<Vec<String>>().concat();
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), &format!("<Solution>{files}</Solution>")).expect("the sample is valid");
    let tree = Arc::new(SolutionSession::new(solution).build_tree());
    Arc::new(VisibleRows::new(ShownTree::Full(tree), &Expansion::all()))
}

/// Returns the snapshot of the solution that `rows` shows.
fn tree_of(rows: &VisibleRows) -> &Arc<SolutionTree> {
    rows.tree().solution_tree()
}

/// Returns the node of the row of `rows` whose text is `text`.
fn node(rows: &VisibleRows, text: &str) -> NodeId {
    let mut shown = rows.rows_from(0).map(|row| row.node_id);
    shown.find(|node_id| tree_of(rows).node(*node_id).is_some_and(|found| found.text() == text)).expect("there is such a row")
}

/// Returns the texts of the nodes of `selection` that `rows` shows.
fn texts(selection: &NodeSelection, rows: &VisibleRows) -> Vec<String> {
    selection.nodes_in(rows).into_iter().filter_map(|node_id| tree_of(rows).node(node_id)).map(|found| found.text().to_owned()).collect()
}

/// Covers FILEOP-144: nodes come from the top down, whatever order they were selected in, and one that is named twice stays selected.
#[test]
fn nodes_in_when_nodes_were_selected_in_any_order_should_return_them_from_the_top_down() {
    // Arrange
    let rows = rows_with(&["a.md", "b.md", "c.md"]);

    // Act
    let selection = NodeSelection::new(&rows, ["c.md", "a.md", "c.md"].map(|name| node(&rows, name)));

    // Assert
    assert_eq!(texts(&selection, &rows), ["a.md", "c.md"]);
    assert_eq!(selection.count(), 2);
}

/// Covers FILEOP-144: in a later snapshot what is left stays selected, and what is new is not.
#[test]
fn contains_when_the_solution_changed_should_know_the_nodes_that_are_left() {
    // Arrange
    let before = rows_with(&["a.md", "b.md", "c.md"]);
    let after = rows_with(&["b.md", "c.md", "d.md"]);
    let selection = NodeSelection::new(&before, ["a.md", "b.md", "c.md"].map(|name| node(&before, name)));

    // Act
    let are_selected = ["b.md", "c.md", "d.md"].map(|name| selection.contains(tree_of(&after), node(&after, name)));

    // Assert
    assert_eq!(are_selected, [true, true, false]);
    assert_eq!(texts(&selection, &after), ["b.md", "c.md"]);
}

/// Covers FILEOP-144: a selection counts as one of several only while two of its nodes are left.
#[test]
fn has_several_in_when_nodes_are_gone_should_tell_whether_two_are_left() {
    // Arrange
    let before = rows_with(&["a.md", "b.md", "c.md"]);
    let selection = NodeSelection::new(&before, ["a.md", "b.md", "c.md"].map(|name| node(&before, name)));
    let cases: [(&[&str], bool); 4] = [(&["a.md", "b.md", "c.md"], true), (&["a.md", "c.md"], true), (&["c.md"], false), (&["d.md"], false)];

    for (names, expected) in cases {
        // Act
        let has_several = selection.has_several_in(&rows_with(names));

        // Assert
        assert_eq!(has_several, expected, "case: {names:?}");
    }
}

/// Covers FILEOP-144: after the solution changed, a range still begins at the row that was selected last.
#[test]
fn change_when_a_range_is_selected_after_the_solution_changed_should_begin_at_the_node_selected_last() {
    // Arrange
    let before = rows_with(&["a.md", "b.md", "d.md"]);
    let after = rows_with(&["a.md", "b.md", "c.md", "d.md"]);
    let mut selection = NodeSelection::new(&before, ["a.md", "b.md"].map(|name| node(&before, name)));

    // Act
    selection.follow(&after, Some(node(&after, "b.md")));
    selection.change(&after, node(&after, "d.md"), SelectionChange::Range);

    // Assert
    assert_eq!(texts(&selection, &after), ["b.md", "c.md", "d.md"]);
}
