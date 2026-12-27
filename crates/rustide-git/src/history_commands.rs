//! The commands and menus of the Git Repository window (GITHISTORY-013, GITHISTORY-014, GITHISTORY-020, GITHISTORY-060, GITHISTORY-090).

use rustide_commands::{Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};

use crate::{
    git_commands::{NEEDS_COMMIT, REFRESH},
    history_graph::COLOR_COUNT,
};

/// The key context of the Git Repository window, so that its shortcuts act while its window has the focus (GITHISTORY-020).
pub(crate) const KEY_CONTEXT: &str = "GitRepository";

/// Opens the Git Repository window (GITHISTORY-001, GITBAR-012). It is registered by the window itself, which replaces the shell's placeholder.
pub(crate) const VIEW_GIT_REPOSITORY: CommandId = CommandId::new("view.git-repository");
/// Opens the Git Repository window from the Git menu and the branch picker (GITBRANCH-010, GITMENU-001).
pub(crate) const MANAGE_BRANCHES: CommandId = CommandId::new("git.manage-branches");
/// Selects the next newer commit of the line (GITHISTORY-020).
pub(crate) const GO_TO_CHILD: CommandId = CommandId::new("git.go-to-child");
/// Selects the commit before the selected one (GITHISTORY-020).
pub(crate) const GO_TO_PARENT: CommandId = CommandId::new("git.go-to-parent");
/// Selects a branch or a tag in the tree, which shows its history (GITHISTORY-013, GITHISTORY-090).
pub(crate) const SELECT_BRANCH: CommandId = CommandId::new("git.select-branch");
/// Adds a branch to the history or takes it out again (GITHISTORY-015, GITHISTORY-090).
pub(crate) const TOGGLE_BRANCH_IN_HISTORY: CommandId = CommandId::new("git.toggle-branch-in-history");
/// Filters the history by its message or id, or by a file (GITHISTORY-022, GITHISTORY-090).
pub(crate) const SET_HISTORY_FILTER: CommandId = CommandId::new("git.set-history-filter");
/// Shows merges as single commits without their merged line (GITHISTORY-020).
pub(crate) const TOGGLE_FIRST_PARENT: CommandId = CommandId::new("git.toggle-first-parent");
/// Shows only the commits not exchanged with the server (GITHISTORY-020).
pub(crate) const TOGGLE_UNSYNCED_ONLY: CommandId = CommandId::new("git.toggle-unsynced-only");
/// Shows or hides the labels of local branches in the history (GITHISTORY-020).
pub(crate) const TOGGLE_LOCAL_BRANCH_LABELS: CommandId = CommandId::new("git.toggle-local-branch-labels");
/// Shows or hides the labels of branches of the server in the history (GITHISTORY-020).
pub(crate) const TOGGLE_REMOTE_BRANCH_LABELS: CommandId = CommandId::new("git.toggle-remote-branch-labels");
/// Shows or hides the labels of tags in the history (GITHISTORY-020).
pub(crate) const TOGGLE_TAG_LABELS: CommandId = CommandId::new("git.toggle-tag-labels");
/// Takes every branch out of the history that was added to it (GITHISTORY-015, GITHISTORY-020).
pub(crate) const CLEAR_TOGGLED_BRANCHES: CommandId = CommandId::new("git.clear-toggled-branches");
/// Selects a commit of the history (GITHISTORY-090).
pub(crate) const SELECT_COMMIT: CommandId = CommandId::new("git.select-commit");
/// Selects the commit that is selected and, with `extend`, adds or takes it out of a multiple selection (GITHISTORY-060).
pub(crate) const SELECT_COMMIT_WITH_CTRL: CommandId = CommandId::new("git.toggle-commit-selection");
/// Shows the commit's details below its row (GITHISTORY-050).
pub(crate) const SHOW_COMMIT_DETAILS: CommandId = CommandId::new("git.show-commit-details");
/// Hides the commit details (GITHISTORY-050).
pub(crate) const CLOSE_COMMIT_DETAILS: CommandId = CommandId::new("git.close-commit-details");
/// Gives the commit details the whole height, or gives the history its part back (GITHISTORY-050).
pub(crate) const TOGGLE_COMMIT_DETAILS_FULL_HEIGHT: CommandId = CommandId::new("git.toggle-commit-details-full-height");
/// Opens the commit details in a tab of their own (GITHISTORY-050).
pub(crate) const OPEN_COMMIT_DETAILS_IN_TAB: CommandId = CommandId::new("git.open-commit-details-in-new-tab");
/// Starts editing the message of the newest commit in its details (GITHISTORY-051).
pub(crate) const EDIT_COMMIT_MESSAGE: CommandId = CommandId::new("git.edit-commit-message");
/// Copies the whole id of a commit (GITHISTORY-050).
pub(crate) const COPY_COMMIT_ID: CommandId = CommandId::new("git.copy-commit-id");
/// Copies the whole details of a commit (GITHISTORY-050).
pub(crate) const COPY_COMMIT_DETAILS: CommandId = CommandId::new("git.copy-commit-details");
/// Opens the dialog that asks for the name and message of a new tag (GITHISTORY-060).
pub(crate) const SHOW_NEW_TAG_DIALOG: CommandId = CommandId::new("git.show-new-tag-dialog");
/// Puts the name into the New Tag dialog (GITHISTORY-060).
pub(crate) const SET_NEW_TAG_NAME: CommandId = CommandId::new("git.set-new-tag-name");
/// Puts the message into the New Tag dialog (GITHISTORY-060).
pub(crate) const SET_NEW_TAG_MESSAGE: CommandId = CommandId::new("git.set-new-tag-message");
/// Accepts the New Tag dialog (GITHISTORY-060).
pub(crate) const CONFIRM_NEW_TAG: CommandId = CommandId::new("git.confirm-new-tag");
/// Closes the New Tag dialog without creating a tag (GITHISTORY-060).
pub(crate) const CANCEL_NEW_TAG: CommandId = CommandId::new("git.cancel-new-tag");
/// Opens the dialog that edits the message of the commits to squash (GITHISTORY-062).
pub(crate) const SHOW_SQUASH_DIALOG: CommandId = CommandId::new("git.show-squash-commits-dialog");
/// Puts the message into the Squash Commits dialog (GITHISTORY-062).
pub(crate) const SET_SQUASH_MESSAGE: CommandId = CommandId::new("git.set-squash-message");
/// Accepts the Squash Commits dialog (GITHISTORY-062).
pub(crate) const CONFIRM_SQUASH: CommandId = CommandId::new("git.confirm-squash-commits");
/// Closes the Squash Commits dialog without squashing (GITHISTORY-062).
pub(crate) const CANCEL_SQUASH: CommandId = CommandId::new("git.cancel-squash-commits");
/// Collapses the branches part to its strip, or brings it back (GITHISTORY-003).
pub(crate) const TOGGLE_BRANCHES_PANE: CommandId = CommandId::new("git.toggle-branches-pane");
/// Puts the text into the branch filter box (GITHISTORY-016).
pub(crate) const SET_BRANCH_FILTER: CommandId = CommandId::new("git.set-branch-filter");
/// Expands or collapses a folder of the branch tree (GITHISTORY-011).
pub(crate) const TOGGLE_BRANCH_FOLDER: CommandId = CommandId::new("git.toggle-branch-folder");
/// Shows the history of a file or folder (GITCHANGES-083, GITLINK-025).
pub(crate) const VIEW_FILE_HISTORY: CommandId = CommandId::new("git.view-file-history");
/// Moves the branch back after a reset, a squash or an amend (GITHISTORY-063).
pub(crate) const UNDO_BRANCH_CHANGE: CommandId = CommandId::new("git.undo-branch-change");
/// Collapses or expands a band of the history, given as `band`: incoming or local (GITHISTORY-031).
pub(crate) const TOGGLE_HISTORY_BAND: CommandId = CommandId::new("git.toggle-history-band");
/// Leaves the editing of the message of the newest commit without amending it (GITHISTORY-051).
pub(crate) const CANCEL_EDIT_COMMIT_MESSAGE: CommandId = CommandId::new("git.cancel-edit-commit-message");
/// Checks a commit or tag out without a branch; registered with the operations (GITBRANCH-033).
pub(crate) const CHECKOUT_COMMIT: CommandId = CommandId::new("git.checkout-commit");
/// Reverts a commit; registered with the operations (GITHISTORY-060).
pub(crate) const REVERT_COMMIT: CommandId = CommandId::new("git.revert-commit");
/// Resets the branch; registered with the operations (GITHISTORY-061).
pub(crate) const RESET_BRANCH: CommandId = CommandId::new("git.reset-branch");
/// Cherry-picks a commit; registered with the operations (GITHISTORY-060).
pub(crate) const CHERRY_PICK_COMMIT: CommandId = CommandId::new("git.cherry-pick-commit");
/// Squashes commits; registered with the operations (GITHISTORY-062).
pub(crate) const SQUASH_COMMITS: CommandId = CommandId::new("git.squash-commits");
/// Creates a tag; registered with the operations (GITHISTORY-060).
pub(crate) const NEW_TAG: CommandId = CommandId::new("git.new-tag");
/// Deletes a tag; registered with the operations (GITHISTORY-064).
pub(crate) const DELETE_TAG: CommandId = CommandId::new("git.delete-tag");
/// Pushes a tag; registered with the operations (GITHISTORY-014).
pub(crate) const PUSH_TAG: CommandId = CommandId::new("git.push-tag");
/// Unsets the upstream branch; registered with the operations (GITBRANCH-011).
pub(crate) const UNSET_UPSTREAM_BRANCH: CommandId = CommandId::new("git.unset-upstream-branch");
/// Amends the message of the newest commit; registered with the operations (GITHISTORY-051).
pub(crate) const AMEND_COMMIT_MESSAGE: CommandId = CommandId::new("git.amend-commit-message");
/// Commands of other stages that the menus of this window name; they stay red until their stage arrives.
pub(crate) const CHECKOUT_BRANCH: CommandId = CommandId::new("git.checkout-branch");
/// Renames a branch (stage 3).
pub(crate) const RENAME_BRANCH: CommandId = CommandId::new("git.rename-branch");
/// Deletes a branch (stage 3).
pub(crate) const DELETE_BRANCH: CommandId = CommandId::new("git.delete-branch");
/// Creates a branch (stage 3).
pub(crate) const NEW_BRANCH: CommandId = CommandId::new("git.new-branch");
/// Merges a branch (stage 5).
pub(crate) const MERGE_BRANCH: CommandId = CommandId::new("git.merge-branch");
/// Rebases onto a branch (stage 5).
pub(crate) const REBASE_ONTO_BRANCH: CommandId = CommandId::new("git.rebase-onto-branch");
/// Fetches from the server (stage 4).
pub(crate) const FETCH: CommandId = CommandId::new("git.fetch");
/// Pulls from the server (stage 4).
pub(crate) const PULL: CommandId = CommandId::new("git.pull");
/// Pushes to the server (stage 4).
pub(crate) const PUSH: CommandId = CommandId::new("git.push");
/// Syncs with the server (stage 4).
pub(crate) const SYNC: CommandId = CommandId::new("git.sync");
/// Compares two branches (L1).
pub(crate) const COMPARE_BRANCHES: CommandId = CommandId::new("git.compare-branches");
/// Compares two commits (L1).
pub(crate) const COMPARE_COMMITS: CommandId = CommandId::new("git.compare-commits");
/// Compares a file of a commit with its version before (COMPARE-072).
pub(crate) const COMPARE_WITH_PREVIOUS: CommandId = CommandId::new("git.compare-with-previous");
/// Annotates a file (L4).
pub(crate) const TOGGLE_ANNOTATE: CommandId = CommandId::new("git.toggle-annotate");
/// Switches the default action for the files of a commit between opening and comparing, whose comparison does not exist yet (GITCHANGES-080, COMPARE-072).
pub(crate) const TOGGLE_OPEN_COMMIT_FILE_AS_DEFAULT_ACTION: CommandId = CommandId::new("git.toggle-open-commit-file-as-default-action");
/// Shows the files of a commit without folders (GITCHANGES-080).
pub(crate) const TOGGLE_CHANGES_LIST_VIEW: CommandId = CommandId::new("git.toggle-changes-list-view");
/// Shows or hides the filter box of the files of a commit (GITCHANGES-080).
pub(crate) const TOGGLE_CHANGES_FILTER: CommandId = CommandId::new("git.toggle-changes-filter");
/// Opens a changed file (GITLINK-010).
pub(crate) const OPEN_CHANGED_FILE: CommandId = CommandId::new("git.open-changed-file");

/// The colors of the labels of the history names, for the states (THEMEDARK-178).
pub(crate) const GRAPH_COLOR_NAMES: [&str; COLOR_COUNT] = ["first", "violet", "green", "orange"];

/// The branch and tag that commands of the window take.
const BRANCH_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "branch", description: "The branch's name, as the tree shows it.", kind: ParameterKind::Text, is_required: true }];

/// The optional commit of commands that act on the selected one when it is left out.
const OPTIONAL_COMMIT_ARGUMENT: &[CommandParameter] = &[CommandParameter {
    name: "commit",
    description: "The id of the commit; the selected commit when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The optional commit and file of the command that opens details in a tab of their own.
const OPTIONAL_SHOWN_COMMIT_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "commit",
        description: "The id of the commit, whole or its first digits; the commit whose details the Git Repository window shows when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "path",
        description: "The file to show, by its path below the repository's top folder, as git.commit-files gives it; the topmost file when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The text and field of the history filter.
const HISTORY_FILTER_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter { name: "text", description: "The text to look for; empty takes the filter away.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "field",
        description: "Where to look: all (the default) looks in the message and at the start of the id, message, id, author, or file for a path in the repository.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The optional branch, tag, commit and file of the command that opens the window.
const OPEN_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "branch",
        description: "The local or remote branch whose history is shown; the current branch when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "tag", description: "The tag whose history is shown.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "commit",
        description: "The commit whose history is shown, or that is selected when it is in the history.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "file",
        description: "A path in the repository whose history is shown (GITCHANGES-083); absolute or relative to the repository's top folder.",
        kind: ParameterKind::Path,
        is_required: false,
    },
];

/// The name of the folder or the branch to expand or collapse.
const FOLDER_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "folder", description: "The key of the folder in the branch tree.", kind: ParameterKind::Text, is_required: true }];

/// The band of the history to collapse or expand.
const BAND_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "band", description: "The band: incoming or local.", kind: ParameterKind::Text, is_required: true }];

/// The optional path of `git.view-file-history`.
const OPTIONAL_PATH: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of the file or folder; the selected row of the Git Changes section when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The commit argument of the dialogs of the window.
const TAG_DIALOG_ARGUMENTS: &[CommandParameter] = &[CommandParameter {
    name: "commit",
    description: "The commit that the tag will point at; the selected one when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The commits of the Squash Commits dialog and the commit it was opened from.
const SQUASH_DIALOG_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "commits",
        description: "The ids of the commits to squash, oldest first, separated by commas.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "commit",
        description: "The commit that the menu was opened on; the selected commit when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The name of the new tag.
const TAG_NAME_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The name of the tag.", kind: ParameterKind::Text, is_required: true }];

/// The message of the new tag.
const TAG_MESSAGE_ARGUMENT: &[CommandParameter] = &[CommandParameter {
    name: "message",
    description: "The message of the tag; empty makes a lightweight tag.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The message of the squashed commit.
const SQUASH_MESSAGE_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "message", description: "The message of the new commit.", kind: ParameterKind::Text, is_required: true }];

/// The commands of the Git Repository window itself (GITHISTORY-090), without the ones that start operations, which the Git service registers.
pub(crate) fn window_commands() -> Vec<Command> {
    vec![
        Command::new(VIEW_GIT_REPOSITORY, "Git Repository").with_shortcut("Ctrl+0, Ctrl+R").with_icon("view-history").with_parameters(OPEN_ARGUMENTS),
        Command::new(MANAGE_BRANCHES, "Manage Branches").with_icon("manage-branches"),
        Command::new(GO_TO_CHILD, "Go to Child").with_shortcut("Alt+PgUp").with_shortcut_context(KEY_CONTEXT).with_icon("go-to-child"),
        Command::new(GO_TO_PARENT, "Go to Parent").with_shortcut("Alt+PgDn").with_shortcut_context(KEY_CONTEXT).with_icon("go-to-parent"),
        Command::new(SELECT_BRANCH, "Select Branch").with_parameters(BRANCH_ARGUMENT),
        Command::new(TOGGLE_BRANCH_IN_HISTORY, "Toggle Branch in History").with_parameters(BRANCH_ARGUMENT),
        Command::new(SET_HISTORY_FILTER, "Filter History").with_parameters(HISTORY_FILTER_ARGUMENTS),
        Command::new(TOGGLE_FIRST_PARENT, "Show First Parent Only").with_icon("first-parent"),
        Command::new(TOGGLE_UNSYNCED_ONLY, "Show Outgoing / Incoming Only").with_icon("unsynced-only"),
        Command::new(TOGGLE_LOCAL_BRANCH_LABELS, "Show Local Branches").with_icon("branch"),
        Command::new(TOGGLE_REMOTE_BRANCH_LABELS, "Show Remote Branches").with_icon("branch-remote"),
        Command::new(TOGGLE_TAG_LABELS, "Show Tags").with_icon("tag"),
        Command::new(CLEAR_TOGGLED_BRANCHES, "Clear Toggled Branches in History").with_icon("clear-toggled-branches"),
        Command::new(SELECT_COMMIT, "Select Commit").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(SELECT_COMMIT_WITH_CTRL, "Toggle Commit Selection").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(SHOW_COMMIT_DETAILS, "View Commit Details").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(CLOSE_COMMIT_DETAILS, "Close Commit Details"),
        Command::new(TOGGLE_COMMIT_DETAILS_FULL_HEIGHT, "Show Commit Details in Full Height"),
        Command::new(OPEN_COMMIT_DETAILS_IN_TAB, "Open in New Tab").with_parameters(OPTIONAL_SHOWN_COMMIT_ARGUMENTS),
        Command::new(EDIT_COMMIT_MESSAGE, "Edit").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(COPY_COMMIT_ID, "Copy Commit ID").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(COPY_COMMIT_DETAILS, "Copy Commit Details").with_parameters(OPTIONAL_COMMIT_ARGUMENT),
        Command::new(SHOW_NEW_TAG_DIALOG, "New Tag...").with_icon("tag").with_parameters(TAG_DIALOG_ARGUMENTS),
        Command::new(SET_NEW_TAG_NAME, "Set Tag Name").with_parameters(TAG_NAME_ARGUMENT),
        Command::new(SET_NEW_TAG_MESSAGE, "Set Tag Message").with_parameters(TAG_MESSAGE_ARGUMENT),
        Command::new(CONFIRM_NEW_TAG, "Create Tag").with_agent_access(NEEDS_COMMIT),
        Command::new(CANCEL_NEW_TAG, "Cancel"),
        Command::new(SHOW_SQUASH_DIALOG, "Squash Commits...").with_parameters(SQUASH_DIALOG_ARGUMENTS),
        Command::new(SET_SQUASH_MESSAGE, "Set Squash Message").with_parameters(SQUASH_MESSAGE_ARGUMENT),
        Command::new(CONFIRM_SQUASH, "Squash").with_agent_access(NEEDS_COMMIT),
        Command::new(CANCEL_SQUASH, "Cancel"),
        Command::new(TOGGLE_BRANCHES_PANE, "Collapse Branches Pane"),
        Command::new(TOGGLE_BRANCH_FOLDER, "Toggle Branch Folder").with_parameters(FOLDER_ARGUMENT),
        Command::new(VIEW_FILE_HISTORY, "View History").with_icon("view-history").with_parameters(OPTIONAL_PATH),
        Command::new(TOGGLE_HISTORY_BAND, "Toggle History Band").with_parameters(BAND_ARGUMENT),
        Command::new(CANCEL_EDIT_COMMIT_MESSAGE, "Cancel"),
    ]
}

/// Returns the context menu of a local or remote branch (GITHISTORY-013), where `branch` is its name, `is_current` says whether it is checked out,
/// `is_remote` whether it belongs to the server, `follows_upstream` whether it follows a branch there, and `current_branch` names the current one for the
/// labels.
pub(crate) fn branch_context_menu(branch: &str, is_current: bool, is_remote: bool, follows_upstream: bool, current_branch: Option<&str>) -> Vec<MenuItem> {
    let current = current_branch.unwrap_or("HEAD");
    let mut rows = vec![
        MenuItem::CommandRow(MenuCommandRow::new(CHECKOUT_BRANCH).with_label("Checkout").with_argument("branch", branch).available_when(!is_current)),
        MenuItem::CommandRow(MenuCommandRow::new(CHECKOUT_COMMIT).with_label("Checkout Tip Commit (--detach)").with_argument("commit", branch)),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(NEW_BRANCH).with_own_label("New Local Branch From...".to_owned()).with_argument("based-on", branch)),
        MenuItem::CommandRow(
            MenuCommandRow::new(MERGE_BRANCH)
                .with_own_label(format!("Merge '{branch}' into '{current}'"))
                .with_argument("branch", branch)
                .available_when(!is_current),
        ),
        MenuItem::CommandRow(
            MenuCommandRow::new(REBASE_ONTO_BRANCH)
                .with_own_label(format!("Rebase '{current}' onto '{branch}'"))
                .with_argument("branch", branch)
                .available_when(!is_current),
        ),
        reset_submenu(branch),
        MenuItem::CommandRow(MenuCommandRow::new(CHERRY_PICK_COMMIT).with_label("Cherry-Pick").with_argument("commit", branch).available_when(!is_current)),
    ];
    if !is_remote && follows_upstream {
        rows.push(MenuItem::CommandRow(MenuCommandRow::new(UNSET_UPSTREAM_BRANCH).with_label("Unset Upstream Branch").with_argument("branch", branch)));
    }
    if !is_remote {
        rows.push(MenuItem::CommandRow(MenuCommandRow::new(RENAME_BRANCH).with_label("Rename").with_argument("branch", branch).available_when(!is_current)));
    }
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(DELETE_BRANCH).with_label("Delete").with_argument("branch", branch).available_when(!is_current)));
    rows.push(MenuItem::Separator);
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(VIEW_GIT_REPOSITORY).with_label("View History").with_argument("branch", branch)));
    rows.push(MenuItem::CommandRow(
        MenuCommandRow::new(COMPARE_BRANCHES)
            .with_own_label(format!("Compare '{branch}' with '{current}'..."))
            .with_argument("branch", branch)
            .available_when(!is_current),
    ));
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_BRANCH_IN_HISTORY).with_label("Toggle Branch in History").with_argument("branch", branch)));
    rows.push(MenuItem::Separator);
    if is_remote {
        rows.push(MenuItem::Command(FETCH));
        rows.push(MenuItem::DisabledCommand(PULL));
        rows.push(MenuItem::DisabledCommand(PUSH));
        rows.push(MenuItem::DisabledCommand(SYNC));
    } else {
        rows.push(MenuItem::Command(FETCH));
        rows.push(MenuItem::Command(PULL));
        rows.push(MenuItem::Command(PUSH));
        rows.push(MenuItem::Command(SYNC));
    }
    rows
}

/// Returns the context menu of a folder of branches of the server, where only Fetch works (GITHISTORY-013).
pub(crate) fn remote_folder_context_menu() -> Vec<MenuItem> {
    vec![MenuItem::Command(FETCH)]
}

/// Returns the context menu of a tag (GITHISTORY-014), with `tag` its name and `commit` the commit it points at.
pub(crate) fn tag_context_menu(tag: &str, commit: &str) -> Vec<MenuItem> {
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(CHECKOUT_COMMIT).with_label("Checkout Tip Commit (--detach)").with_argument("commit", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(NEW_BRANCH).with_own_label("New Local Branch From...".to_owned()).with_argument("based-on", tag)),
        MenuItem::CommandRow(MenuCommandRow::new(REBASE_ONTO_BRANCH).with_label("Rebase the current branch onto it").with_argument("branch", tag)),
        reset_submenu(commit),
        MenuItem::CommandRow(MenuCommandRow::new(CHERRY_PICK_COMMIT).with_label("Cherry-Pick").with_argument("commit", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(DELETE_TAG).with_label("Delete").with_argument("tag", tag)),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(VIEW_GIT_REPOSITORY).with_label("View History").with_argument("tag", tag)),
        MenuItem::CommandRow(MenuCommandRow::new(PUSH_TAG).with_label("Push").with_argument("tag", tag)),
    ]
}

/// Returns the context menu of a commit (GITHISTORY-060), where `commit` is its id, `is_head` whether it is the newest commit of the current branch,
/// `is_merge` whether it has more than one parent, and `selected` the commits of a multiple selection, oldest first, when there is one.
pub(crate) fn commit_context_menu(commit: &str, is_head: bool, is_merge: bool, selected: &[String]) -> Vec<MenuItem> {
    let many_selected = selected.len() > 1;
    let squash_commits = selected.join(",");
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(CHECKOUT_COMMIT).with_label("Checkout (--detach)").with_argument("commit", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_COMMIT_DETAILS).with_label("View Commit Details").with_argument("commit", commit)),
        MenuItem::Separator,
        compare_commits_row(selected),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(NEW_BRANCH).with_label("New Branch...").with_argument("based-on", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_NEW_TAG_DIALOG).with_label("New Tag...").with_argument("commit", commit)),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(REVERT_COMMIT).with_label("Revert").with_argument("commit", commit).available_when(!is_merge)),
        reset_submenu(commit),
        MenuItem::CommandRow(MenuCommandRow::new(CHERRY_PICK_COMMIT).with_label("Cherry-Pick").with_argument("commit", commit).available_when(!is_head)),
        MenuItem::CommandRow(
            MenuCommandRow::new(SHOW_SQUASH_DIALOG)
                .with_label("Squash Commits...")
                .with_argument("commits", &squash_commits)
                .available_when(many_selected && is_head),
        ),
        MenuItem::Separator,
        MenuItem::Command(GO_TO_CHILD),
        MenuItem::Command(GO_TO_PARENT),
        MenuItem::Separator,
        MenuItem::Command(REFRESH),
        MenuItem::Command(TOGGLE_UNSYNCED_ONLY),
    ]
}

/// Returns the row that compares the commits `selected`, when these are two (GITHISTORY-060, COMPARE-073).
fn compare_commits_row(selected: &[String]) -> MenuItem {
    let row = MenuCommandRow::new(COMPARE_COMMITS).with_label("Compare Commits...");
    MenuItem::CommandRow(match selected {
        [one, other] => row.with_argument("commit", one).with_argument("other-commit", other),
        _ => row.available_when(false),
    })
}

/// What decides which commands the context menu of a file in the commit details has to offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileOfDetails {
    /// The commit changes a file of the repository that is shown.
    Changed,
    /// The file begins with the commit, so that there is no version before to compare with (COMPARE-089).
    Begun,
    /// The commit changes a file of another repository than the one that is shown by now. The commands for the file as it is now are about the one that is
    /// shown.
    ChangedElsewhere,
    /// The file begins with a commit of such a repository.
    BegunElsewhere,
}

/// Returns the context menu of a file in the details of `commit` (GITHISTORY-050), with `path` its absolute path in the repository of the commit.
pub(crate) fn commit_file_context_menu(path: &str, commit: &str, file: FileOfDetails) -> Vec<MenuItem> {
    let has_version_before = matches!(file, FileOfDetails::Changed | FileOfDetails::ChangedElsewhere);
    let is_shown_here = matches!(file, FileOfDetails::Changed | FileOfDetails::Begun);
    let of_file = |id: CommandId, label: &'static str| {
        MenuItem::CommandRow(MenuCommandRow::new(id).with_label(label).with_argument("path", path).available_when(is_shown_here))
    };
    let compare = MenuCommandRow::new(COMPARE_WITH_PREVIOUS)
        .with_label("Compare with Previous...")
        .with_argument("path", path)
        .with_argument("commit", commit)
        .available_when(has_version_before);
    vec![
        of_file(OPEN_CHANGED_FILE, "Open"),
        of_file(VIEW_FILE_HISTORY, "View History"),
        MenuItem::CommandRow(compare),
        of_file(TOGGLE_ANNOTATE, "Blame (Annotate)"),
    ]
}

/// Returns the submenu of Reset with `commit` the commit the branch is reset to (GITHISTORY-050, GITHISTORY-060, GITHISTORY-061).
pub(crate) fn reset_submenu(commit: &str) -> MenuItem {
    MenuItem::Submenu {
        label: "Reset",
        items: vec![
            MenuItem::CommandRow(
                MenuCommandRow::new(RESET_BRANCH)
                    .with_label("Reset and Keep Changes (--mixed)")
                    .with_argument("commit", commit)
                    .with_argument("mode", "keep-changes"),
            ),
            MenuItem::CommandRow(
                MenuCommandRow::new(RESET_BRANCH)
                    .with_label("Reset and Delete Changes (--hard)")
                    .with_argument("commit", commit)
                    .with_argument("mode", "delete-changes"),
            ),
        ],
    }
}

/// Returns the rows that the "..." menu beside Reset in the commit details holds (GITHISTORY-050).
pub(crate) fn details_more_menu(commit: &str, is_head: bool) -> Vec<MenuItem> {
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_NEW_TAG_DIALOG).with_label("New Tag...").with_argument("commit", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(CHERRY_PICK_COMMIT).with_label("Cherry-Pick").with_argument("commit", commit).available_when(!is_head)),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(COPY_COMMIT_ID).with_argument("commit", commit)),
        MenuItem::CommandRow(MenuCommandRow::new(COPY_COMMIT_DETAILS).with_argument("commit", commit)),
        MenuItem::Separator,
        MenuItem::Command(GO_TO_PARENT),
    ]
}

/// Returns the rows of the "..." menu of the Changes section of the commit details (GITHISTORY-050, GITCHANGES-080).
pub(crate) fn details_changes_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_OPEN_COMMIT_FILE_AS_DEFAULT_ACTION).with_check_mark(true)),
        MenuItem::Separator,
        MenuItem::Command(TOGGLE_CHANGES_LIST_VIEW),
        MenuItem::Separator,
        MenuItem::Command(TOGGLE_CHANGES_FILTER),
    ]
}
