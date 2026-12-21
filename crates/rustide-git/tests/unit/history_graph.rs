//! Unit tests for the layout of the history graph (GITHISTORY-034, GITHISTORY-037).

use crate::{
    CommitPerson, HistoryCommit,
    history_graph::{GraphCarry, GraphRow, layout_graph},
};

/// Returns a commit with `id` and `parents`.
fn commit(id: &str, parents: &[&str]) -> HistoryCommit {
    HistoryCommit {
        id: id.to_owned(),
        parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
        message: format!("message of {id}"),
        author: CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() },
        committer: CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() },
        author_date: "2026-12-21 10:00".to_owned(),
        committer_date: "2026-12-21 10:00".to_owned(),
        is_outgoing: false,
        is_incoming: false,
    }
}

#[test]
fn layout_graph_when_commits_are_linear_should_keep_one_lane() {
    // Arrange
    let commits = [commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])];

    // Act
    let (rows, carry) = layout_graph(&commits, GraphCarry::default());

    // Assert
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.node_lane == 0 && row.node_color == 0 && row.lane_count == 1), "rows: {rows:?}");
    assert!(rows.iter().all(|row| !row.is_merge));
    assert_eq!(rows.first().map(|row| row.segments.len()), Some(1), "the newest commit has no line above it");
    assert!(rows.get(1).is_some_and(|row| row.segments.len() == 2), "a commit with a parent has lines above and below");
    assert_eq!(carry, GraphCarry::default(), "a root commit ends every line");
}

#[test]
fn layout_graph_when_a_commit_merges_two_branches_should_draw_two_lines_below_it() {
    // Arrange
    let commits = [commit("m", &["a", "b"]), commit("a", &["base"]), commit("b", &["base"]), commit("base", &[])];

    // Act
    let (rows, _carry) = layout_graph(&commits, GraphCarry::default());

    // Assert
    let merge: &GraphRow = rows.first().expect("the merge is the first row");
    assert!(merge.is_merge);
    let below: Vec<usize> = merge.segments.iter().filter(|segment| segment.to_bottom && !segment.from_top).map(|segment| segment.to_lane).collect();
    assert!(below.contains(&merge.node_lane), "the first parent keeps the node's lane: {merge:?}");
    assert!(below.iter().any(|lane| *lane != merge.node_lane), "the second parent takes a lane of its own: {merge:?}");
    assert!(rows.iter().skip(1).take(2).all(|row| row.lane_count == 2), "both lanes show below the merge");
    assert!(rows.get(2).is_some_and(|row| row.segments.iter().any(|segment| !segment.from_top && segment.to_lane == 0)), "the second branch joins the base");
}

#[test]
fn layout_graph_when_two_pages_are_laid_out_should_match_one_call() {
    // Arrange
    let commits = [commit("m", &["a", "b"]), commit("x", &["a"]), commit("a", &["base"]), commit("b", &["base"]), commit("base", &[])];
    let all = commits.iter().collect::<Vec<_>>();

    // Act
    let (one_call, _) = layout_graph(all.iter().copied(), GraphCarry::default());
    let (first, carry) = layout_graph(all.get(..3).into_iter().flatten().copied(), GraphCarry::default());
    let (second, _) = layout_graph(all.get(3..).into_iter().flatten().copied(), carry);
    let two_calls: Vec<GraphRow> = first.into_iter().chain(second).collect();

    // Assert
    assert_eq!(two_calls, one_call, "the carry keeps the lanes across pages");
}
