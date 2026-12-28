//! Unit tests for [`BranchDialogForm`] and the state `git.branch-dialog` (GITBRANCH-040, GITBRANCH-041, GITBRANCH-050, GITBRANCH-071).

use std::collections::BTreeMap;

use rustide_testkit::Override;

use crate::{
    Branch, BranchList, BranchReference, RepositorySnapshot,
    branch_dialog_form::{BranchDialogForm, BranchDialogKind},
    branch_picker_state::BranchTab,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};

/// Returns a snapshot on `main`.
fn snapshot() -> RepositorySnapshot {
    RepositorySnapshotFixture::default()
        .create_with(RepositorySnapshotOverrides { branch: Override::Fixed(Some("main".to_owned())), ..RepositorySnapshotOverrides::default() })
}

/// Returns a branch named `name`.
fn branch(name: &str, is_remote: bool, follows: Option<&str>) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote,
        commit_id: "commit".to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: "A commit".to_owned(),
        follows: follows.map(str::to_owned),
        outgoing: None,
        incoming: None,
    }
}

/// Returns a list with `main`, `feature` and the remote branch `origin/topic`.
fn listing() -> BranchList {
    BranchList {
        branches: vec![branch("feature", false, None), branch("main", false, Some("origin/main")), branch("origin/topic", true, None)],
        unique_commits: BTreeMap::default(),
    }
}

#[test]
fn new_branch_when_no_base_is_given_should_choose_the_current_branch_and_show_create_disabled() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();

    // Act
    let form = BranchDialogForm::new_branch(Some(&listing), &snapshot, None);
    let state = form.to_json(Some(&listing), &snapshot);

    // Assert
    assert_eq!(state.get("kind"), Some(&serde_json::json!("new")));
    assert_eq!(state.get("basedOn"), Some(&serde_json::json!("main")));
    assert_eq!(state.get("isBaseRemote"), Some(&serde_json::json!(false)));
    assert_eq!(state.get("isCheckoutChecked"), Some(&serde_json::json!(true)));
    assert_eq!(state.get("isCreateEnabled"), Some(&serde_json::json!(false)));
    assert_eq!(state.get("message"), Some(&serde_json::Value::Null));
    assert_eq!(state.pointer("/baseList/isOpen"), Some(&serde_json::json!(false)));
    assert_eq!(state.pointer("/baseList/tab"), Some(&serde_json::json!("locals")));
}

#[test]
fn new_branch_when_given_a_remote_base_should_show_track_and_tick_it_only_when_names_match() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();

    // Act
    let mut form = BranchDialogForm::new_branch(Some(&listing), &snapshot, Some(BranchReference::Remote("origin/topic".to_owned())));
    form.name = "topic".to_owned();
    let matching = (form.is_track_checked(), form.is_track_visible());
    form.name = "other".to_owned();
    let differing = form.is_track_checked();
    form.track_override = Some(true);
    let forced = form.is_track_checked();
    form.track_override = None;
    let local = BranchDialogForm::new_branch(Some(&listing), &snapshot, Some(BranchReference::Local("feature".to_owned())));

    // Assert
    assert_eq!(matching, (true, true));
    assert!(!differing);
    assert!(forced);
    assert!(!local.is_track_visible());
    assert!(!local.is_track_checked());
}

#[test]
fn new_branch_when_the_name_is_checked_should_refuse_duplicates_prefixes_and_bad_names() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();
    let form_with_name = |name: &str, base: &str| {
        let mut form = BranchDialogForm::new_branch(Some(&listing), &snapshot, None);
        form.name = name.to_owned();
        form.base = base.to_owned();
        form
    };

    // Act
    let states = ["feature", "feature/x", "bad name", "ok-name", "missing-base"]
        .into_iter()
        .map(|name| {
            let form = if name == "missing-base" { form_with_name("fine", "nowhere") } else { form_with_name(name, "main") };
            (name, form.message(Some(&listing), &snapshot), form.is_confirm_enabled(Some(&listing), &snapshot))
        })
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(states[0].1.as_deref(), Some("A branch with this name exists already."));
    assert_eq!(states[1].1.as_deref(), Some("Another branch's name stands in the way of this one."));
    assert_eq!(states[3], ("ok-name", None, true));
    assert!(states[2].1.as_deref().is_some_and(|message| message.contains("spaces")), "{:?}", states[2]);
    assert_eq!(states[4].1.as_deref(), Some("There is no branch named nowhere."));
    assert!(states.iter().filter(|(name, _, _)| *name != "ok-name").all(|(_, _, enabled)| !enabled));
}

#[test]
fn creation_arguments_when_called_should_carry_name_base_checkout_and_track() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();
    let mut form = BranchDialogForm::new_branch(Some(&listing), &snapshot, None);
    form.name = "topic".to_owned();
    form.base = "origin/topic".to_owned();
    form.is_base_remote = true;
    form.is_checkout_checked = false;

    // Act
    let arguments = form.creation_arguments();

    // Assert
    assert_eq!(arguments.get("name"), Some("topic"));
    assert_eq!(arguments.get("based-on"), Some("origin/topic"));
    assert_eq!(arguments.get("checkout"), Some("false"));
    assert_eq!(arguments.get("track"), Some("true"));
}

#[test]
fn rename_when_the_branch_follows_one_should_note_it_and_ignore_its_own_name() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();

    // Act
    let mut form = BranchDialogForm::rename(Some(&listing), "main");
    let unchanged = form.is_confirm_enabled(Some(&listing), &snapshot);
    let note = form.note();
    form.name = "feature".to_owned();
    let duplicate = form.message(Some(&listing), &snapshot);
    form.name = "trunk".to_owned();
    let state = form.to_json(Some(&listing), &snapshot);
    let arguments = form.rename_arguments();

    // Assert
    assert_eq!(form.renamed_branch(), Some("main"));
    assert_eq!(form.follows(), Some("origin/main"));
    assert!(unchanged);
    assert!(note.as_ref().is_some_and(|note| note.contains("origin/main") && note.contains("old name")), "{note:?}");
    assert_eq!(duplicate.as_deref(), Some("A branch with this name exists already."));
    assert_eq!(state.get("kind"), Some(&serde_json::json!("rename")));
    assert_eq!(state.get("branch"), Some(&serde_json::json!("main")));
    assert_eq!(state.get("name"), Some(&serde_json::json!("trunk")));
    assert_eq!(state.get("isRenameEnabled"), Some(&serde_json::json!(true)));
    assert_eq!(arguments.get("branch"), Some("refs/heads/main"));
    assert_eq!(arguments.get("name"), Some("trunk"));
    assert!(matches!(form.kind, BranchDialogKind::Rename { .. }));
}

#[test]
fn new_branch_without_a_listing_should_still_accept_a_base_that_is_the_current_branch() {
    // Arrange
    let snapshot = snapshot();

    // Act
    let mut form = BranchDialogForm::new_branch(None, &snapshot, None);
    form.name = "topic".to_owned();
    let state = form.to_json(None, &snapshot);
    form.base = "other".to_owned();
    let wrong_base = form.message(None, &snapshot);
    form.base_list.tab = BranchTab::Remotes;

    // Assert
    assert_eq!(state.get("isCreateEnabled"), Some(&serde_json::json!(true)));
    assert_eq!(wrong_base.as_deref(), Some("There is no branch named other."));
}

#[test]
fn new_branch_when_a_pending_base_arrives_as_remote_should_show_track_and_accept_it() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();
    let mut form = BranchDialogForm::new_branch(None, &snapshot, Some(BranchReference::Local("origin/topic".to_owned())));
    form.name = "topic".to_owned();
    let before = form.to_json(None, &snapshot);

    // Act
    form.resolve_base(&listing, &snapshot);
    let state = form.to_json(Some(&listing), &snapshot);

    // Assert
    assert_eq!(before.get("basedOn"), Some(&serde_json::json!("origin/topic")));
    assert_eq!(state.get("isBaseRemote"), Some(&serde_json::json!(true)));
    assert_eq!(state.get("isTrackVisible"), Some(&serde_json::json!(true)));
    assert_eq!(state.get("isTrackChecked"), Some(&serde_json::json!(true)));
    assert_eq!(state.get("isCreateEnabled"), Some(&serde_json::json!(true)));
}

#[test]
fn new_branch_when_a_pending_base_is_no_branch_should_treat_it_as_a_revision() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();
    let mut form = BranchDialogForm::new_branch(None, &snapshot, Some(BranchReference::Local("v1.0".to_owned())));
    form.name = "release".to_owned();

    // Act
    form.resolve_base(&listing, &snapshot);
    let state = form.to_json(Some(&listing), &snapshot);
    let arguments = form.creation_arguments();

    // Assert
    assert_eq!(state.get("basedOn"), Some(&serde_json::json!("v1.0")));
    assert_eq!(state.get("isBaseRemote"), Some(&serde_json::json!(false)));
    assert_eq!(state.get("isTrackVisible"), Some(&serde_json::json!(false)));
    assert_eq!(state.get("isCreateEnabled"), Some(&serde_json::json!(true)));
    assert_eq!(arguments.get("based-on"), Some("v1.0"));
}

#[test]
fn new_branch_when_given_a_revision_base_should_accept_it_as_it_is() {
    // Arrange
    let snapshot = snapshot();
    let listing = listing();
    let mut form = BranchDialogForm::new_branch(Some(&listing), &snapshot, Some(BranchReference::Revision("0123456789abcdef".to_owned())));
    form.name = "saved".to_owned();

    // Act
    let state = form.to_json(Some(&listing), &snapshot);

    // Assert
    assert_eq!(state.get("basedOn"), Some(&serde_json::json!("0123456789abcdef")));
    assert_eq!(state.get("isBaseRemote"), Some(&serde_json::json!(false)));
    assert_eq!(state.get("isCreateEnabled"), Some(&serde_json::json!(true)));
}
