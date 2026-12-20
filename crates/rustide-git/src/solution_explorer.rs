//! Git's provider for the Solution Explorer (GITLINK-002, GITLINK-020, GITLINK-021, GITLINK-023 to GITLINK-025): the status of a file, the changed files and
//! the rows of the Git submenu, all from the one state of [`GitService`].

use std::{
    ffi::OsStr,
    path::{Component, Path},
    rc::Rc,
};

use gpui::{App, Subscription};
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_platform::{normalize_lexically, part_key};
use rustide_user_interface::{RegistrationError, SolutionExplorerProvider, TreeMenuNode, TreeStatus, register_solution_explorer_provider};
use rustide_workspace::NodeKind;

use crate::{
    ChangeKind, ChangeSection, GitService, RepositoryPath, RepositorySnapshot,
    changes_commands::{COMPARE_WITH_UNMODIFIED, IGNORE_AND_UNTRACK, STAGE, TOGGLE_ANNOTATE, UNDO_CHANGES, UNSTAGE, VIEW_FILE_HISTORY},
    changes_rows::absolute_path_text,
};

/// The identifier of the provider among the Solution Explorer's providers (GITLINK-001).
const PROVIDER_ID: &str = "git";

/// The command of Git > Commit or Stash... (GITMENU-001).
const COMMIT_OR_STASH: CommandId = CommandId::new("git.commit-or-stash");

/// Registers Git's provider for the Solution Explorer, whose answers come from `git_service`. It does not keep the service alive: once it is gone, the
/// provider answers nothing.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateProvider`] when a provider with Git's identifier is registered already.
pub(crate) fn register(app: &mut App, git_service: &gpui::Entity<GitService>) -> Result<(), RegistrationError> {
    let weak = git_service.downgrade();
    let status_service = weak.clone();
    let changes_service = weak.clone();
    let menu_service = weak.clone();
    let observed = weak;
    let provider = SolutionExplorerProvider {
        id: PROVIDER_ID,
        file_status: Rc::new(move |path, file_app| {
            let service = status_service.upgrade()?;
            let service = service.read(file_app);
            file_status(service.state().snapshot()?, path)
        }),
        changed_files: Rc::new(move |changes_app| {
            let service = changes_service.upgrade()?;
            let service = service.read(changes_app);
            service.state().changed_paths()
        }),
        context_menu_rows: Rc::new(move |node, menu_app| {
            let Some(service) = menu_service.upgrade() else { return Vec::new() };
            let service = service.read(menu_app);
            menu_rows(service, node)
        }),
        observe: Rc::new(move |obs_app: &mut App, callback: Rc<dyn Fn(&mut App)>| match observed.upgrade() {
            Some(observed_service) => obs_app.observe(&observed_service, move |_, changed_app| callback(changed_app)),
            None => Subscription::new(|| ()),
        }),
    };
    register_solution_explorer_provider(app, provider)
}

/// Returns the status of the file at `path` in `snapshot` (GITLINK-020), or `None` when the file lies outside the repository.
fn file_status(snapshot: &RepositorySnapshot, path: &Path) -> Option<TreeStatus> {
    let relative = repository_path(snapshot, path)?;
    let start = snapshot.files.partition_point(|file| file.path < relative);
    let mut status = None;
    for file in snapshot.files.get(start..).unwrap_or_default() {
        if file.path != relative {
            break;
        }
        status = Some(match (status, file.kind) {
            (Some(TreeStatus::InConflict), _) | (_, ChangeKind::InConflict(_)) => TreeStatus::InConflict,
            (_, ChangeKind::Added | ChangeKind::Copied) => TreeStatus::New,
            (Some(known), ChangeKind::Modified | ChangeKind::Renamed | ChangeKind::Deleted) => known,
            (None, ChangeKind::Modified | ChangeKind::Renamed | ChangeKind::Deleted) => TreeStatus::Modified,
        });
    }
    if let Some(status) = status {
        return Some(status);
    }
    Some(if is_ignored(snapshot, &relative) { TreeStatus::Ignored } else { TreeStatus::Unchanged })
}

/// Returns whether `relative` is an ignored file or lies in an ignored folder.
fn is_ignored(snapshot: &RepositorySnapshot, relative: &RepositoryPath) -> bool {
    let bytes = relative.as_bytes();
    if snapshot.ignored_files.binary_search_by(|file| file.as_bytes().cmp(bytes)).is_ok() {
        return true;
    }
    bytes.iter().enumerate().filter(|(_, byte)| **byte == b'/').any(|(index, _)| {
        let folder = bytes.get(..index).unwrap_or_default();
        snapshot.ignored_folders.binary_search_by(|known| known.as_bytes().cmp(folder)).is_ok()
    })
}

/// Returns `path` relative to the top folder of `snapshot`, as Git writes it, or `None` when it lies outside the repository or is the top folder itself.
fn repository_path(snapshot: &RepositorySnapshot, path: &Path) -> Option<RepositoryPath> {
    let top = normalize_lexically(&snapshot.top_folder);
    let target = normalize_lexically(path);
    let mut target_parts = target.components();
    for top_part in top.components() {
        let target_part = target_parts.next()?;
        if !is_same_part(top_part, target_part) {
            return None;
        }
    }
    let rest: Vec<Component<'_>> = target_parts.collect();
    if rest.is_empty() {
        return None;
    }
    let mut bytes = Vec::new();
    for part in rest {
        let Component::Normal(name) = part else { return None };
        if !bytes.is_empty() {
            bytes.push(b'/');
        }
        bytes.extend_from_slice(name.as_encoded_bytes());
    }
    Some(RepositoryPath::from_bytes(bytes))
}

/// Returns whether two parts of paths name the same folder or file on this computer.
fn is_same_part(first: Component<'_>, second: Component<'_>) -> bool {
    if same_bytes(first.as_os_str(), second.as_os_str()) {
        return true;
    }
    part_key(first) == part_key(second)
}

/// Returns whether two names are the same bytes.
fn same_bytes(first: &OsStr, second: &OsStr) -> bool {
    first.as_encoded_bytes() == second.as_encoded_bytes()
}

/// Returns the rows of the Git submenu of the context menu of `node` (GITLINK-025).
fn menu_rows(service: &GitService, node: TreeMenuNode<'_>) -> Vec<MenuItem> {
    let state = service.state();
    let snapshot = state.snapshot();
    let Some(path) = node.path else { return Vec::new() };
    match node.kind {
        NodeKind::File(_) => file_menu(snapshot, path),
        NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => under_menu(snapshot, path),
        NodeKind::Project(_) | NodeKind::FailedProject => path.parent().map_or_else(Vec::new, |folder| under_menu(snapshot, folder)),
        NodeKind::Solution => path.parent().map_or_else(Vec::new, |folder| solution_menu(snapshot, folder)),
        NodeKind::SolutionFolder | NodeKind::Dependencies | NodeKind::DependencyGroup(_) | NodeKind::Dependency(_) => Vec::new(),
    }
}

/// Returns the rows of the Git submenu of a file (GITLINK-025).
fn file_menu(snapshot: Option<&RepositorySnapshot>, path: &Path) -> Vec<MenuItem> {
    let text = command_path(snapshot, path);
    let action = if has_only_staged_changes(snapshot, path) { UNSTAGE } else { STAGE };
    vec![
        MenuItem::Command(COMMIT_OR_STASH),
        path_row(action, &text),
        path_row(UNDO_CHANGES, &text),
        MenuItem::Separator,
        path_row(VIEW_FILE_HISTORY, &text),
        path_row(COMPARE_WITH_UNMODIFIED, &text),
        path_row(TOGGLE_ANNOTATE, &text),
        MenuItem::Separator,
        path_row(IGNORE_AND_UNTRACK, &text),
    ]
}

/// Returns whether the file at `path` has staged changes and none that are not staged, so that its row offers Unstage instead of Stage.
fn has_only_staged_changes(snapshot: Option<&RepositorySnapshot>, path: &Path) -> bool {
    let Some(snapshot) = snapshot else { return false };
    let Some(relative) = repository_path(snapshot, path) else { return false };
    let mut has_staged = false;
    let mut has_unstaged = false;
    let start = snapshot.files.partition_point(|file| file.path < relative);
    for file in snapshot.files.get(start..).unwrap_or_default() {
        if file.path != relative {
            break;
        }
        match file.section {
            ChangeSection::Staged => has_staged = true,
            ChangeSection::Changes | ChangeSection::Unmerged => has_unstaged = true,
        }
    }
    has_staged && !has_unstaged
}

/// Returns the rows of the Git submenu that act on everything under a folder or a project (GITLINK-025).
fn under_menu(snapshot: Option<&RepositorySnapshot>, folder: &Path) -> Vec<MenuItem> {
    let text = command_path(snapshot, folder);
    vec![path_row(STAGE, &text), path_row(UNDO_CHANGES, &text), MenuItem::Separator, path_row(VIEW_FILE_HISTORY, &text)]
}

/// Returns the rows of the Git submenu of the solution (GITLINK-025).
fn solution_menu(snapshot: Option<&RepositorySnapshot>, folder: &Path) -> Vec<MenuItem> {
    let text = command_path(snapshot, folder);
    vec![MenuItem::Command(COMMIT_OR_STASH), path_row(STAGE, &text), path_row(UNDO_CHANGES, &text), MenuItem::Separator, path_row(VIEW_FILE_HISTORY, &text)]
}

/// Returns a row that runs `command` with the absolute path `text` (GITBASE-093).
fn path_row(command: CommandId, text: &str) -> MenuItem {
    MenuItem::CommandRow(MenuCommandRow::new(command).with_argument("path", text))
}

/// Returns the absolute path that commands take for `path`, in Git's quoted form when it is not valid text (GITBASE-090, GITBASE-093).
fn command_path(snapshot: Option<&RepositorySnapshot>, path: &Path) -> String {
    if let Some(snapshot) = snapshot
        && let Some(relative) = repository_path(snapshot, path)
    {
        return absolute_path_text(&snapshot.top_folder, Some(&relative));
    }
    path.to_string_lossy().into_owned()
}
