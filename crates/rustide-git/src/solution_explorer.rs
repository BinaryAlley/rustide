//! Git's provider for the Solution Explorer (GITLINK-002, GITLINK-020, GITLINK-021, GITLINK-023 to GITLINK-025): the status of a file, the changed files and
//! the rows of the Git submenu, all from the one state of [`GitService`].

use std::{
    ffi::OsStr,
    path::{Component, Path},
    rc::Rc,
};

use gpui::{App, Entity, Subscription};
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_editor_view::{EDITOR_GIT_ROWS, TextInUse};
use rustide_platform::{DISKS_USUALLY_IGNORE_CASE, normalize_lexically, part_key};
use rustide_user_interface::{
    DocumentEntry, FileAccess, RegistrationError, SolutionExplorerProvider, TreeMenuNode, TreeStatus, active_document, register_menu_group_rows,
    register_solution_explorer_provider,
};
use rustide_workspace::NodeKind;

use crate::{
    ChangeKind, GitService, RepositoryPath, RepositorySnapshot,
    changes_commands::{COMMIT_OR_STASH, COMPARE_WITH_UNMODIFIED, IGNORE_AND_UNTRACK, STAGE, TOGGLE_ANNOTATE, UNDO_CHANGES, UNSTAGE, VIEW_FILE_HISTORY},
    changes_rows::absolute_path_text,
    permalink::COPY_PERMALINK,
    range_commands::{REVERT_SELECTED_RANGE, STAGE_SELECTED_RANGE},
    solution_explorer_status::SolutionExplorerStatus,
};

/// The identifier of the provider among the Solution Explorer's providers (GITLINK-001).
const PROVIDER_ID: &str = "git";

/// Registers Git's provider for the Solution Explorer, whose answers come from `git_service`. It does not keep the service alive: once it is gone, the
/// provider answers nothing.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateProvider`] when a provider with Git's identifier is registered already.
pub(crate) fn register(app: &mut App, git_service: &Entity<GitService>) -> Result<(), RegistrationError> {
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
            let state = service.state();
            let snapshot = state.snapshot()?;
            let status = state.solution_explorer_status()?;
            file_status(snapshot, status, path)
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
fn file_status(snapshot: &RepositorySnapshot, status: &SolutionExplorerStatus, path: &Path) -> Option<TreeStatus> {
    let relative = repository_path(&snapshot.top_folder, path)?;
    Some(relative.to_path().map_or(TreeStatus::Unchanged, |relative| status.file_status(&relative)))
}

/// Returns `path` relative to `top_folder`, that of the repository, as Git writes it, or `None` when it lies outside the repository or is the top folder
/// itself.
fn repository_path(top_folder: &Path, path: &Path) -> Option<RepositoryPath> {
    let top = normalize_lexically(top_folder);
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
    same_bytes(first.as_os_str(), second.as_os_str()) || (DISKS_USUALLY_IGNORE_CASE && part_key(first) == part_key(second))
}

/// Returns whether two names are the same bytes.
fn same_bytes(first: &OsStr, second: &OsStr) -> bool {
    first.as_encoded_bytes() == second.as_encoded_bytes()
}

/// The repository as far as the rows of the menus need it.
#[derive(Clone, Copy)]
struct MenuRepository<'service> {
    /// Its top folder.
    top_folder: &'service Path,
    /// What was read of it, or `None` while it is still read. The rows are there already, and their commands say why they do not run (GITLINK-025).
    read: Option<(&'service RepositorySnapshot, &'service SolutionExplorerStatus)>,
}

impl<'service> MenuRepository<'service> {
    /// Returns the repository of `service`, or `None` when there is none that can be used, or it is not known yet where it lies.
    fn of(service: &'service GitService) -> Option<Self> {
        let state = service.state();
        Some(Self { top_folder: service.known_top_folder()?, read: state.snapshot().zip(state.solution_explorer_status()) })
    }
}

/// Returns the rows of the Git submenu of the context menu of `node` (GITLINK-025). Without a usable repository there are none, as if no provider answered
/// (GITBASE-004, GITLINK-001).
fn menu_rows(service: &GitService, node: TreeMenuNode<'_>) -> Vec<MenuItem> {
    let Some(repository) = MenuRepository::of(service) else { return Vec::new() };
    let Some(path) = node.path else { return Vec::new() };
    match node.kind {
        NodeKind::File(_) => file_menu(repository, path, true),
        NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder => under_menu(repository.top_folder, path),
        NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject => {
            path.parent().map_or_else(Vec::new, |folder| under_menu(repository.top_folder, folder))
        }
        NodeKind::Solution => path.parent().map_or_else(Vec::new, |folder| solution_menu(repository.top_folder, folder)),
        NodeKind::SolutionFolder | NodeKind::UnloadedProjectText | NodeKind::Dependencies | NodeKind::DependencyGroup(_) | NodeKind::Dependency(_) => {
            Vec::new()
        }
    }
}

/// Gives the Git submenu of the editor's context menu the rows of the file whose text has the keyboard, when it is one of the repository (GITLINK-025). In a
/// comparison that is the file that is compared, from either side (COMPARE-107). It does not keep `service` alive.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when a feature already gives that submenu its rows.
pub(crate) fn register_editor_rows(app: &mut App, service: &Entity<GitService>) -> Result<(), RegistrationError> {
    let known = service.downgrade();
    let rows = Rc::new(move |rows_app: &App| {
        let Some(upgraded) = known.upgrade() else { return Vec::new() };
        let text = TextInUse::find(rows_app);
        // A document without an editor for texts, such as a picture, has a file too.
        let file = text.as_ref().map(|shown| shown.file(rows_app)).or_else(|| {
            let entry = active_document(rows_app).filter(DocumentEntry::is_file_document)?;
            Some(entry.path().to_path_buf())
        });
        let Some(path) = file.filter(|path| FileAccess::now(rows_app).check(path, None).is_ok()) else { return Vec::new() };
        let has_file = text.as_ref().is_none_or(|shown| shown.has_document(rows_app));
        let has_lines_of_file = text.is_some_and(|shown| shown.is_document(rows_app));
        let repository = MenuRepository::of(upgraded.read(rows_app)).filter(|repository| repository_path(repository.top_folder, &path).is_some());
        repository.map_or_else(Vec::new, |repository| editor_menu(file_menu(repository, &path, has_file), has_lines_of_file))
    });
    register_menu_group_rows(app, EDITOR_GIT_ROWS, rows)
}

/// Returns `file_rows`, those of the file, with the ones that act on lines of it (GITLINK-025). These are dimmed unless `has_lines_of_file` is set.
fn editor_menu(file_rows: Vec<MenuItem>, has_lines_of_file: bool) -> Vec<MenuItem> {
    let row = |command: CommandId| MenuItem::CommandRow(MenuCommandRow::new(command).available_when(has_lines_of_file));
    let mut rows = file_rows;
    let ignore = rows.pop();
    rows.extend([row(STAGE_SELECTED_RANGE), row(REVERT_SELECTED_RANGE)]);
    rows.extend(ignore);
    rows.extend([MenuItem::Separator, row(COPY_PERMALINK)]);
    rows
}

/// Returns the rows of the Git submenu of a file (GITLINK-025). When `has_file` is not set, only versions of it are shown and not the file itself, so what
/// acts on the text of the file is dimmed (COMPARE-107).
fn file_menu(repository: MenuRepository<'_>, path: &Path, has_file: bool) -> Vec<MenuItem> {
    let text = command_path(repository.top_folder, path);
    let place = repository_path(repository.top_folder, path);
    let (snapshot, status) = repository.read.unzip();
    let relative = place.as_ref().and_then(RepositoryPath::to_path);
    let is_only_staged = status.zip(relative).is_some_and(|(known, relative)| known.has_only_staged_changes(&relative));
    let action = if is_only_staged { UNSTAGE } else { STAGE };
    // The last commit does not have a new file, and a deleted one has no lines (GITLINK-041).
    let has_no_lines = snapshot
        .zip(place)
        .is_some_and(|(read, place)| read.files.iter().any(|file| file.path == place && matches!(file.kind, ChangeKind::Added | ChangeKind::Deleted)));
    let row_of_text =
        |command: CommandId, is_possible: bool| MenuItem::CommandRow(MenuCommandRow::new(command).with_argument("path", &text).available_when(is_possible));
    let annotate = row_of_text(TOGGLE_ANNOTATE, has_file && !has_no_lines);
    vec![
        MenuItem::Command(COMMIT_OR_STASH),
        path_row(action, &text),
        row_of_text(UNDO_CHANGES, has_file),
        MenuItem::Separator,
        path_row(VIEW_FILE_HISTORY, &text),
        path_row(COMPARE_WITH_UNMODIFIED, &text),
        annotate,
        MenuItem::Separator,
        path_row(IGNORE_AND_UNTRACK, &text),
    ]
}

/// Returns the rows of the Git submenu that act on everything under a folder or a project (GITLINK-025).
fn under_menu(top_folder: &Path, folder: &Path) -> Vec<MenuItem> {
    let text = command_path(top_folder, folder);
    vec![path_row(STAGE, &text), path_row(UNDO_CHANGES, &text), MenuItem::Separator, path_row(VIEW_FILE_HISTORY, &text)]
}

/// Returns the rows of the Git submenu of the solution (GITLINK-025).
fn solution_menu(top_folder: &Path, folder: &Path) -> Vec<MenuItem> {
    let text = command_path(top_folder, folder);
    vec![MenuItem::Command(COMMIT_OR_STASH), path_row(STAGE, &text), path_row(UNDO_CHANGES, &text), MenuItem::Separator, path_row(VIEW_FILE_HISTORY, &text)]
}

/// Returns a row that runs `command` with the absolute path `text` (GITBASE-093).
fn path_row(command: CommandId, text: &str) -> MenuItem {
    MenuItem::CommandRow(MenuCommandRow::new(command).with_argument("path", text))
}

/// Returns the absolute path that commands take for `path`, in Git's quoted form when it is not valid text (GITBASE-090, GITBASE-093).
fn command_path(top_folder: &Path, path: &Path) -> String {
    if let Some(relative) = repository_path(top_folder, path) {
        return absolute_path_text(top_folder, Some(&relative));
    }
    path.to_string_lossy().into_owned()
}
