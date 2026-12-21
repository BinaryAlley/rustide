//! Unit tests for [`BranchesData`] and the state `git.branches` (GITBRANCH-071).

use std::collections::BTreeMap;

use rustide_testkit::Override;
use rustide_user_interface::StatePart;
use serde_json::json;

use crate::{
    Branch, BranchList,
    branches_data::BranchesData,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};

/// Returns a branch of the fixture.
fn branch(name: &str, is_remote: bool, follows: Option<&str>, outgoing: Option<u64>, incoming: Option<u64>) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: format!("{name}-commit"),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: format!("Message of {name}"),
        follows: follows.map(str::to_owned),
        outgoing,
        incoming,
    }
}

/// Returns a data with the branches `main`, `topic` and `origin/main`.
fn data() -> BranchesData {
    let mut data = BranchesData::default();
    data.take_listing(BranchList {
        branches: vec![
            branch("main", false, Some("origin/main"), Some(1), Some(2)),
            branch("topic", false, None, None, None),
            branch("origin/main", true, None, None, None),
        ],
        unique_commits: BTreeMap::default(),
    });
    data
}

#[test]
fn branches_json_when_parts_are_read_should_give_the_count_the_start_and_the_rows_of_the_part() {
    // Arrange
    let data = data();

    // Act
    let all = data.branches_json(None, StatePart::default());
    let second = data.branches_json(None, StatePart::new(Some(1), Some(1)));
    let past = data.branches_json(None, StatePart::new(Some(9), Some(5)));

    // Assert
    assert_eq!(all.get("branchCount"), Some(&json!(3)));
    assert_eq!(all.get("firstBranch"), Some(&json!(0)));
    assert_eq!(all.pointer("/branches/0/name"), Some(&json!("main")));
    assert_eq!(second.get("branchCount"), Some(&json!(3)));
    assert_eq!(second.get("firstBranch"), Some(&json!(1)));
    assert_eq!(second.get("branches").and_then(|rows| rows.as_array()).map(Vec::len), Some(1));
    assert_eq!(second.pointer("/branches/0/name"), Some(&json!("topic")));
    assert_eq!(past.get("branches"), Some(&json!([])));
    assert_eq!(past.get("firstBranch"), Some(&json!(9)));
}

#[test]
fn branches_json_when_a_branch_is_current_should_add_the_snapshots_counts_and_mark_it() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        branch: Override::Fixed(Some("topic".to_owned())),
        commit_counts: Override::Fixed(Some(crate::CommitCounts { outgoing: 4, incoming: 5 })),
        ..RepositorySnapshotOverrides::default()
    });
    let data = data();

    // Act
    let state = data.branches_json(Some(&snapshot), StatePart::default());

    // Assert
    assert_eq!(state.pointer("/branches/1/isCurrent"), Some(&json!(true)));
    assert_eq!(state.pointer("/branches/1/outgoing"), Some(&json!(4)), "a branch that follows none shows what differs from the server");
    assert_eq!(state.pointer("/branches/1/incoming"), Some(&json!(5)));
    assert_eq!(state.pointer("/branches/0/isCurrent"), Some(&json!(false)));
    assert_eq!(state.pointer("/branches/0/outgoing"), Some(&json!(1)));
    assert_eq!(state.pointer("/branches/2/isCurrent"), Some(&json!(false)));
}

#[test]
fn take_listing_and_clear_when_called_should_keep_the_generation_growing_and_forget_the_problem() {
    // Arrange
    let mut data = BranchesData::default();
    let first = data.generation;
    let mut list = BranchList::default();
    list.branches.push(branch("main", false, None, None, None));

    // Act
    data.take_listing(list);
    let after_take = data.generation;
    data.problem = Some(crate::GitMessage::from_output(b"fatal"));
    data.is_loaded = true;
    data.clear();
    let after_clear = data.generation;

    // Assert
    assert_eq!(after_take, first.wrapping_add(1));
    assert_eq!(after_clear, after_take.wrapping_add(1));
    assert!(data.listing().is_none());
    assert!(data.problem.is_none());
    assert!(!data.is_loaded);
    assert_eq!(data.branches().len(), 0);
}

#[test]
fn branches_json_when_the_snapshot_is_current_and_the_branch_follows_should_keep_its_own_counts() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        branch: Override::Fixed(Some("main".to_owned())),
        commit_counts: Override::Fixed(Some(crate::CommitCounts { outgoing: 9, incoming: 9 })),
        ..RepositorySnapshotOverrides::default()
    });
    let data = data();

    // Act
    let state = data.branches_json(Some(&snapshot), StatePart::default());

    // Assert
    assert_eq!(state.pointer("/branches/0/isCurrent"), Some(&json!(true)));
    assert_eq!(state.pointer("/branches/0/outgoing"), Some(&json!(1)), "a branch that follows one takes its counts from the list");
    assert_eq!(state.pointer("/branches/0/incoming"), Some(&json!(2)));
}
