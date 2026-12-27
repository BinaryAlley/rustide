//! The commands and menus of the Git Changes window (GITCHANGES-080, GITCHANGES-083, GITCHANGES-084, GITCHANGES-090 and GITREMOTE-020).

use gpui::App;
use rustide_commands::{Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};

use crate::{
    RepositorySnapshot, Stash,
    git_commands::{VIEW_GIT_CHANGES, VIEW_STASH_CHANGES},
    git_service::TOGGLE_TOOLBAR_ACTION,
    git_settings::{SHOW_TOOLBAR_FETCH, SHOW_TOOLBAR_PULL, SHOW_TOOLBAR_PUSH, SHOW_TOOLBAR_SYNC},
};

/// Selects a row of a section's tree (GITCHANGES-090).
pub(crate) const SELECT_CHANGE: CommandId = CommandId::new("git.select-change");
/// Expands or collapses a folder row or the repository row (GITCHANGES-090).
pub(crate) const TOGGLE_CHANGES_NODE: CommandId = CommandId::new("git.toggle-changes-node");
/// Expands or collapses a section (GITCHANGES-090).
pub(crate) const TOGGLE_CHANGES_SECTION: CommandId = CommandId::new("git.toggle-changes-section");
/// Opens a changed file in the editor (GITCHANGES-054, GITCHANGES-090).
pub(crate) const OPEN_CHANGED_FILE: CommandId = CommandId::new("git.open-changed-file");
/// Collapses every folder of a section (GITCHANGES-084).
pub(crate) const COLLAPSE_ALL_CHANGES: CommandId = CommandId::new("git.collapse-all-changes");
/// Expands every folder of a section (GITCHANGES-084).
pub(crate) const EXPAND_ALL_CHANGES: CommandId = CommandId::new("git.expand-all-changes");
/// Stages the selected row or a named file or folder (GITCHANGES-060).
pub(crate) const STAGE: CommandId = CommandId::new("git.stage");
/// Unstages the selected row or a named file or folder (GITCHANGES-061).
pub(crate) const UNSTAGE: CommandId = CommandId::new("git.unstage");
/// Stages all files of Changes (GITCHANGES-060).
pub(crate) const STAGE_ALL: CommandId = CommandId::new("git.stage-all");
/// Unstages all files of Staged Changes (GITCHANGES-061).
pub(crate) const UNSTAGE_ALL: CommandId = CommandId::new("git.unstage-all");
/// Commits everything when nothing is staged (GITCHANGES-034).
pub(crate) const COMMIT_ALL: CommandId = CommandId::new("git.commit-all");
/// Commits what is staged (GITCHANGES-034).
pub(crate) const COMMIT_STAGED: CommandId = CommandId::new("git.commit-staged");
/// The first row of the Commit button's menu, which commits and then pushes (GITCHANGES-039).
pub(crate) const COMMIT_AND_PUSH: CommandId = CommandId::new("git.commit-and-push");
/// The second row of the Commit button's menu, which commits and then syncs (GITCHANGES-039).
pub(crate) const COMMIT_AND_SYNC: CommandId = CommandId::new("git.commit-and-sync");
/// Undoes the changes of a file (GITCHANGES-062).
pub(crate) const UNDO_CHANGES: CommandId = CommandId::new("git.undo-changes");
/// Opens the history of a file, shown until stage 6 (GITCHANGES-083).
pub(crate) const VIEW_FILE_HISTORY: CommandId = CommandId::new("git.view-file-history");
/// Compares a file with its unmodified version, shown until L1 (GITCHANGES-083).
pub(crate) const COMPARE_WITH_UNMODIFIED: CommandId = CommandId::new("git.compare-with-unmodified");
/// Compares a file of a commit or a stash with its version before (COMPARE-072).
pub(crate) const COMPARE_WITH_PREVIOUS: CommandId = CommandId::new("git.compare-with-previous");
/// Annotates a file, shown until L4 (GITCHANGES-083).
pub(crate) const TOGGLE_ANNOTATE: CommandId = CommandId::new("git.toggle-annotate");
/// Annotates the version of a file that a commit has (GITLINK-043).
pub(crate) const ANNOTATE_VERSION: CommandId = CommandId::new("git.annotate-version");
/// Switches the default action between opening and comparing, shown until L1 (GITCHANGES-080).
pub(crate) const TOGGLE_OPEN_AS_DEFAULT_ACTION: CommandId = CommandId::new("git.toggle-open-as-default-action");
/// Switches the same for the files of a commit, whose comparison does not exist yet (COMPARE-072).
pub(crate) const TOGGLE_OPEN_COMMIT_FILE_AS_DEFAULT_ACTION: CommandId = CommandId::new("git.toggle-open-commit-file-as-default-action");
/// Shows the files of a section without folders (GITCHANGES-080).
pub(crate) const TOGGLE_CHANGES_LIST_VIEW: CommandId = CommandId::new("git.toggle-changes-list-view");
/// Shows or hides the filter box of a section (GITCHANGES-080).
pub(crate) const TOGGLE_CHANGES_FILTER: CommandId = CommandId::new("git.toggle-changes-filter");
/// Adds a file to `.gitignore` and stops tracking it (GITCHANGES-065).
pub(crate) const IGNORE_AND_UNTRACK: CommandId = CommandId::new("git.ignore-and-untrack");
/// Adds a file's path to `.gitignore` (GITCHANGES-083).
pub(crate) const IGNORE_FILE: CommandId = CommandId::new("git.ignore-file");
/// Adds a pattern for a file's extension to `.gitignore` (GITCHANGES-083).
pub(crate) const IGNORE_EXTENSION: CommandId = CommandId::new("git.ignore-extension");
/// Deletes a new file (GITCHANGES-083).
pub(crate) const DELETE_CHANGED_FILE: CommandId = CommandId::new("git.delete-changed-file");
/// Sets all changes aside in a stash, new files included (GITCHANGES-039, GITSTASH-010).
pub(crate) const STASH_ALL: CommandId = CommandId::new("git.stash-all");
/// Sets the changes aside and keeps what is staged (GITCHANGES-039, GITSTASH-010).
pub(crate) const STASH_ALL_KEEP_STAGED: CommandId = CommandId::new("git.stash-all-keep-staged");
/// Brings the changes of a stash back and keeps the stash (GITSTASH-021).
pub(crate) const APPLY_STASH: CommandId = CommandId::new("git.apply-stash");
/// Brings the changes of a stash back and removes the stash (GITSTASH-021).
pub(crate) const POP_STASH: CommandId = CommandId::new("git.pop-stash");
/// Deletes a stash (GITSTASH-024).
pub(crate) const DROP_STASH: CommandId = CommandId::new("git.drop-stash");
/// Deletes all stashes (GITSTASH-024).
pub(crate) const DROP_ALL_STASHES: CommandId = CommandId::new("git.drop-all-stashes");
/// Ticks or unticks the Amend check box (GITCHANGES-070).
pub(crate) const TOGGLE_AMEND: CommandId = CommandId::new("git.toggle-amend");
/// Stages both names of a rename that Rustide made (GITCHANGES-066).
pub(crate) const STAGE_RENAME: CommandId = CommandId::new("git.stage-rename");
/// Replaces the text of the filter box (GITCHANGES-082).
pub(crate) const SET_CHANGES_FILTER: CommandId = CommandId::new("git.set-changes-filter");
/// Fetches from a server, shown until stage 4 (GITREMOTE-001).
pub(crate) const FETCH: CommandId = CommandId::new("git.fetch");
/// Pulls from a server, shown until stage 4 (GITREMOTE-001).
pub(crate) const PULL: CommandId = CommandId::new("git.pull");
/// Pushes to a server, shown until stage 4 (GITREMOTE-001).
pub(crate) const PUSH_REMOTE: CommandId = CommandId::new("git.push");
/// Syncs with a server, shown until stage 4 (GITREMOTE-001).
pub(crate) const SYNC: CommandId = CommandId::new("git.sync");
/// Pushes all tags to a remote (GITREMOTE-046).
pub(crate) const PUSH_TAGS: CommandId = CommandId::new("git.push-tags");
/// Keeps the current side of a file in conflict (GITCONFLICT-022).
pub(crate) const KEEP_CURRENT: CommandId = CommandId::new("git.keep-current");
/// Takes the incoming side of a file in conflict (GITCONFLICT-022).
pub(crate) const TAKE_INCOMING: CommandId = CommandId::new("git.take-incoming");
/// Aborts the operation in progress (GITCONFLICT-030).
pub(crate) const ABORT_OPERATION: CommandId = CommandId::new("git.abort-operation");
/// Continues the operation in progress (GITCONFLICT-003).
pub(crate) const CONTINUE_OPERATION: CommandId = CommandId::new("git.continue-operation");
/// Skips the commit a rebase stopped at (GITCONFLICT-003).
pub(crate) const SKIP_COMMIT: CommandId = CommandId::new("git.skip-commit");
/// Opens the Manage Remotes dialog (GITREMOTE-020, GITREMOTE-060).
pub(crate) const MANAGE_REMOTES: CommandId = CommandId::new("git.manage-remotes");
/// The identifier of the button that opens the "..." menu beside the branch box (GITREMOTE-020).
pub(crate) const ADDITIONAL_OPERATIONS: CommandId = CommandId::new("git.additional-operations");
/// Adds a remote (GITREMOTE-070).
pub(crate) const ADD_REMOTE: CommandId = CommandId::new("git.add-remote");
/// Changes a remote (GITREMOTE-070).
pub(crate) const EDIT_REMOTE: CommandId = CommandId::new("git.edit-remote");
/// Removes a remote (GITREMOTE-070).
pub(crate) const REMOVE_REMOTE: CommandId = CommandId::new("git.remove-remote");
/// Creates a branch, shown until stage 3 (GITREMOTE-020).
pub(crate) const NEW_BRANCH: CommandId = CommandId::new("git.new-branch");
/// Opens the Git Repository window, shown until stage 6 (GITREMOTE-020).
pub(crate) const MANAGE_BRANCHES: CommandId = CommandId::new("git.manage-branches");
/// Opens the repository's page in a browser, shown until stage 4 (GITREMOTE-020).
pub(crate) const OPEN_IN_BROWSER: CommandId = CommandId::new("git.open-in-browser");
/// Opens the repository's folder in the file manager (GITREMOTE-022).
pub(crate) const OPEN_IN_FILE_MANAGER: CommandId = CommandId::new("git.open-in-file-manager");
/// Opens a terminal in the repository's folder (GITREMOTE-022).
pub(crate) const OPEN_IN_TERMINAL: CommandId = CommandId::new("git.open-in-terminal");
/// Offers to commit or to stash the changes (GITMENU-001).
pub(crate) const COMMIT_OR_STASH: CommandId = CommandId::new("git.commit-or-stash");
/// Creates a repository for the solution, shown until stage 7 (GITCHANGES-010).
pub(crate) const CREATE_REPOSITORY: CommandId = CommandId::new("git.create-repository");

/// The `section` argument of the commands that act on one section.
const SECTION: &[CommandParameter] =
    &[CommandParameter { name: "section", description: "The section: changes, staged or unmerged.", kind: ParameterKind::Text, is_required: true }];

/// The arguments of the commands that act on a row, which name it by its absolute path.
const SECTION_AND_PATH: &[CommandParameter] = &[
    CommandParameter { name: "section", description: "The section of the row: changes, staged or unmerged.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "path",
        description: "The absolute path of the row's file or folder; the repository's top folder for the repository row.",
        kind: ParameterKind::Path,
        is_required: true,
    },
];

/// The input of the command that opens a changed file.
const OPENED_FILE: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The absolute path of the changed file; the selected row of the section that had the focus last when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "preview",
        description: "true to open the file in the preview tab, as a double click does; an ordinary tab when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Returns the command that shows the Git Changes window (GITCHANGES-002).
pub(crate) fn show_command() -> Command {
    Command::new(VIEW_GIT_CHANGES, "Git Changes").with_shortcut("Ctrl+0, Ctrl+G")
}

/// Returns the command of Git > Commit or Stash..., which shows the Git Changes window with the focus in its message box (GITMENU-001).
pub(crate) fn commit_or_stash_command() -> Command {
    Command::new(COMMIT_OR_STASH, "Commit or Stash...")
}

/// Returns the commands of the window that act on its rows and sections (GITCHANGES-090).
pub(crate) fn window_commands() -> [Command; 9] {
    [
        Command::new(SELECT_CHANGE, "Select Change").with_parameters(SECTION_AND_PATH),
        Command::new(TOGGLE_CHANGES_NODE, "Toggle Changes Node").with_parameters(SECTION_AND_PATH),
        Command::new(TOGGLE_CHANGES_SECTION, "Toggle Changes Section").with_parameters(SECTION),
        Command::new(OPEN_CHANGED_FILE, "Open").with_icon("go-to").with_parameters(OPENED_FILE),
        Command::new(COLLAPSE_ALL_CHANGES, "Collapse All").with_parameters(SECTION),
        Command::new(EXPAND_ALL_CHANGES, "Expand All").with_parameters(SECTION),
        Command::new(TOGGLE_CHANGES_LIST_VIEW, "Switch to List View").with_icon("list-view"),
        Command::new(TOGGLE_CHANGES_FILTER, "Show Filter"),
        Command::new(SET_CHANGES_FILTER, "Set Changes Filter").with_parameters(FILTER_TEXT),
    ]
}

/// The `text` argument of `git.set-changes-filter`.
const FILTER_TEXT: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "The whole text of the filter box.", kind: ParameterKind::Text, is_required: true }];

/// Returns the commands that belong to later stages, which are shown and marked as not implemented (GITBASE-070). The commands that the Git menu registers
/// too (Fetch, Pull, Push, Sync, New Branch..., Manage Branches, Manage Remotes..., Open in ..., Create Git Repository...) are registered there alone, so that
/// each command has one registration.
pub(crate) fn placeholder_commands() -> Vec<Command> {
    let mut commands: Vec<Command> = undecided_commands().into_iter().map(Command::not_implemented).collect();
    commands.extend(
        [(TOGGLE_OPEN_COMMIT_FILE_AS_DEFAULT_ACTION, "Open File as Default Action", None), (VIEW_FILE_HISTORY, "View History", Some("view-history"))]
            .into_iter()
            .map(|(id, label, icon)| match icon {
                Some(icon) => Command::new(id, label).with_icon(icon),
                None => Command::new(id, label),
            })
            .map(Command::not_implemented),
    );
    commands
}

/// Returns the commands of later stages whose danger nobody has decided yet, which are shown as not implemented (GITCHANGES-080, GITBASE-070).
fn undecided_commands() -> Vec<Command> {
    let commands: Vec<(&'static str, &'static str, Option<&'static str>)> = Vec::new();
    commands
        .into_iter()
        .map(|(id, label, icon)| {
            let command = Command::new(CommandId::new(id), label);
            match icon {
                Some(icon) => command.with_icon(icon),
                None => command,
            }
        })
        .collect()
}

/// Returns the rows of the "..." menu of a section, with a check mark at the first while opening is the default action (GITCHANGES-080).
pub(crate) fn section_menu(opens_files: bool) -> Vec<MenuItem> {
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_OPEN_AS_DEFAULT_ACTION).with_check_mark(opens_files)),
        MenuItem::Separator,
        MenuItem::Command(TOGGLE_CHANGES_LIST_VIEW),
        MenuItem::Separator,
        MenuItem::Command(TOGGLE_CHANGES_FILTER),
    ]
}

/// Returns the rows of the Commit button's menu, for the state `has_staged` (GITCHANGES-039).
pub(crate) fn commit_menu(has_staged: bool) -> Vec<MenuItem> {
    let commit = if has_staged { COMMIT_STAGED } else { COMMIT_ALL };
    vec![
        MenuItem::Command(commit),
        MenuItem::Command(COMMIT_AND_PUSH),
        MenuItem::Command(COMMIT_AND_SYNC),
        MenuItem::Separator,
        MenuItem::Command(STASH_ALL),
        MenuItem::Command(STASH_ALL_KEEP_STAGED),
    ]
}

/// Returns the command that opens the details of a stash in their tool window (GITSTASH-026).
pub(crate) fn view_stash_changes_command() -> Command {
    Command::new(VIEW_STASH_CHANGES, "View Changes").with_parameters(OPTIONAL_STASH)
}

/// The `stash` argument of the commands that act on one stash (GITSTASH-030).
pub(crate) const OPTIONAL_STASH: &[CommandParameter] = &[CommandParameter {
    name: "stash",
    description: "The commit id of the stash; the selected stash row when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// Returns the context menu of the stash row `stash` (GITSTASH-020).
pub(crate) fn stash_context_menu(stash: &Stash) -> Vec<MenuItem> {
    let on_stash = |command: CommandId, index: Option<bool>, label: &'static str| {
        let mut row = MenuCommandRow::new(command).with_argument("stash", &stash.id).with_label(label);
        if let Some(index) = index {
            row = row.with_argument("index", if index { "true" } else { "false" });
        }
        MenuItem::CommandRow(row)
    };
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(VIEW_STASH_CHANGES).with_argument("stash", &stash.id)),
        MenuItem::Separator,
        MenuItem::Submenu {
            label: "Apply",
            items: vec![on_stash(APPLY_STASH, Some(true), "Apply and Restore Staged (--index)"), on_stash(APPLY_STASH, Some(false), "Apply All as Unstaged")],
        },
        MenuItem::Submenu {
            label: "Pop",
            items: vec![on_stash(POP_STASH, Some(true), "Pop and Restore Staged (--index)"), on_stash(POP_STASH, Some(false), "Pop All as Unstaged")],
        },
        MenuItem::Separator,
        on_stash(DROP_STASH, None, "Drop"),
    ]
}

/// Returns the rows of the "..." menu beside the branch box (GITREMOTE-020), as `app` and the repository `snapshot` show it now.
pub(crate) fn toolbar_menu(app: &App, snapshot: Option<&RepositorySnapshot>) -> Vec<MenuItem> {
    let remotes = snapshot.map_or(&[][..], |snapshot| snapshot.remotes.as_slice());
    let remote_rows = |command: CommandId| -> Vec<MenuItem> {
        let is_enabled = CommandDispatcher::is_enabled(app, command);
        remotes
            .iter()
            .map(|remote| {
                MenuItem::CommandRow(
                    MenuCommandRow::new(command).with_own_label(remote.name.clone()).with_argument("remote", &remote.name).available_when(is_enabled),
                )
            })
            .collect()
    };
    let submenu = |label, command| MenuItem::Submenu { label, items: remote_rows(command) };
    let toolbar_rows =
        [("fetch", "Fetch", SHOW_TOOLBAR_FETCH), ("pull", "Pull", SHOW_TOOLBAR_PULL), ("push", "Push", SHOW_TOOLBAR_PUSH), ("sync", "Sync", SHOW_TOOLBAR_SYNC)]
            .into_iter()
            .map(|(action, label, setting)| {
                MenuItem::CommandRow(
                    MenuCommandRow::new(TOGGLE_TOOLBAR_ACTION)
                        .with_argument("action", action)
                        .with_label(label)
                        .with_check_mark(SettingsRegistry::get(app, &setting)),
                )
            })
            .collect();
    vec![
        submenu("Fetch from", FETCH),
        submenu("Pull from", PULL),
        submenu("Push to", PUSH_REMOTE),
        submenu("Sync (Pull then Push) with", SYNC),
        submenu("Push All Tags (--tags) to", PUSH_TAGS),
        MenuItem::Command(MANAGE_REMOTES),
        MenuItem::Separator,
        MenuItem::Command(NEW_BRANCH),
        MenuItem::Command(MANAGE_BRANCHES),
        MenuItem::Separator,
        MenuItem::Command(OPEN_IN_BROWSER),
        MenuItem::Command(OPEN_IN_FILE_MANAGER),
        MenuItem::Command(OPEN_IN_TERMINAL),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Show Toolbar Actions", items: toolbar_rows },
    ]
}
