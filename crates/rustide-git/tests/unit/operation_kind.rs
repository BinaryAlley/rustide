//! Unit tests for [`OperationKind`]: the names, activities and failure sentences of every kind of operation.

use std::collections::BTreeSet;

use crate::operation_kind::OperationKind;

/// Every kind of operation, so that none is missed when its words are checked.
const ALL: [OperationKind; 49] = [
    OperationKind::Stage,
    OperationKind::Unstage,
    OperationKind::Commit,
    OperationKind::SetIdentity,
    OperationKind::UndoChanges,
    OperationKind::Ignore,
    OperationKind::DeleteFile,
    OperationKind::Stash,
    OperationKind::ApplyStash,
    OperationKind::PopStash,
    OperationKind::DropStash,
    OperationKind::DropAllStashes,
    OperationKind::RestoreStash,
    OperationKind::Merge,
    OperationKind::Rebase,
    OperationKind::Checkout,
    OperationKind::SwitchWithStash,
    OperationKind::NewBranch,
    OperationKind::RenameBranch,
    OperationKind::DeleteBranch,
    OperationKind::RestoreBranch,
    OperationKind::Fetch,
    OperationKind::Pull,
    OperationKind::Push,
    OperationKind::PushTags,
    OperationKind::Sync,
    OperationKind::ForcePush,
    OperationKind::CommitAndPush,
    OperationKind::CommitAndSync,
    OperationKind::AbortOperation,
    OperationKind::ContinueOperation,
    OperationKind::SkipCommit,
    OperationKind::ResolveConflict,
    OperationKind::AcceptMerge,
    OperationKind::AddRemote,
    OperationKind::EditRemote,
    OperationKind::RemoveRemote,
    OperationKind::DeleteRemoteBranch,
    OperationKind::CheckoutCommit,
    OperationKind::RevertCommit,
    OperationKind::ResetBranch,
    OperationKind::CherryPick,
    OperationKind::Squash,
    OperationKind::NewTag,
    OperationKind::DeleteTag,
    OperationKind::PushTag,
    OperationKind::UnsetUpstream,
    OperationKind::AmendMessage,
    OperationKind::UndoBranchChange,
];

/// Covers GITBASE-034 and GITHISTORY-090: every kind of operation has its own name for states, and an activity and a failure sentence of its own.
#[test]
fn words_when_asked_of_every_kind_should_be_present_and_names_should_be_distinct() {
    // Act
    let names: Vec<&str> = ALL.iter().map(|kind| kind.name()).collect();
    let activities: Vec<&str> = ALL.iter().map(|kind| kind.activity()).collect();
    let failures: Vec<&str> = ALL.iter().map(|kind| kind.failure()).collect();

    // Assert
    assert!(names.iter().all(|name| !name.is_empty()), "{names:?}");
    assert_eq!(names.iter().copied().collect::<BTreeSet<_>>().len(), ALL.len(), "every kind has a name of its own: {names:?}");
    assert!(activities.iter().all(|activity| !activity.is_empty()), "{activities:?}");
    assert!(failures.iter().all(|failure| failure.starts_with("Could not ")), "{failures:?}");
}

/// Covers GITBASE-030: only staging and unstaging let another of them wait behind them.
#[test]
fn lets_wait_when_asked_should_hold_only_for_staging_and_unstaging() {
    for first in ALL {
        for second in ALL {
            let waiting = matches!(first, OperationKind::Stage | OperationKind::Unstage) && matches!(second, OperationKind::Stage | OperationKind::Unstage);
            assert_eq!(first.lets_wait(second), waiting, "{first:?} then {second:?}");
        }
    }
}
