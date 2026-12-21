//! Unit tests for [`BranchReference`].

use crate::BranchReference;

#[test]
fn full_name_when_called_should_tell_branches_from_tags_and_commits() {
    // Arrange
    let local = BranchReference::Local("main".to_owned());
    let remote = BranchReference::Remote("origin/main".to_owned());
    let revision = BranchReference::Revision("v1.0".to_owned());

    // Act
    let names = [local.full_name(), remote.full_name(), revision.full_name()];

    // Assert
    assert_eq!(names, ["refs/heads/main", "refs/remotes/origin/main", "v1.0"]);
}

#[test]
fn is_remote_when_called_should_be_true_only_for_a_branch_on_a_server() {
    // Arrange
    let cases = [
        (BranchReference::Local("main".to_owned()), false),
        (BranchReference::Remote("origin/main".to_owned()), true),
        (BranchReference::Revision("v1.0".to_owned()), false),
    ];

    // Act
    let results: Vec<bool> = cases.iter().map(|(reference, _)| reference.is_remote()).collect();

    // Assert
    assert_eq!(results, cases.iter().map(|(_, expected)| *expected).collect::<Vec<_>>());
}

#[test]
fn kind_name_and_from_kind_and_name_when_called_should_round_trip_every_kind() {
    // Arrange
    let cases = [
        (BranchReference::Local("main".to_owned()), "local"),
        (BranchReference::Remote("origin/topic".to_owned()), "remote"),
        (BranchReference::Revision("abc123".to_owned()), "revision"),
    ];

    for (reference, kind) in cases {
        // Act
        let name = reference.kind_name();
        let rebuilt = BranchReference::from_kind_and_name(name, reference.name().to_owned());

        // Assert
        assert_eq!(name, kind);
        assert_eq!(rebuilt, Some(reference), "case: {kind}");
    }
}

#[test]
fn from_kind_and_name_when_kind_is_unknown_should_return_none() {
    // Act
    let result = BranchReference::from_kind_and_name("tag", "v1".to_owned());

    // Assert
    assert_eq!(result, None);
}
