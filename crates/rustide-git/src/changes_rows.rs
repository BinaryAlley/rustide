//! The rows of the Git Changes window as the tree shows them and as automation reads them (GITCHANGES-045 to GITCHANGES-055, GITCHANGES-083, GITCHANGES-084,
//! GITCHANGES-091, GITCONFLICT-011).

use std::{
    array,
    collections::BTreeSet,
    ops::Range,
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
    sync::Arc,
};

use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_platform::with_own_separators;
use rustide_user_interface::{RowExpansion, TreeRow, TreeRowButton, file_icon};
use rustide_workspace::FileKind;
use serde_json::{Value, json};

use crate::{
    ChangeKind, ChangeSection, ConflictKind, RepositoryPath, RepositorySnapshot,
    changes_commands::{
        COLLAPSE_ALL_CHANGES, COMPARE_WITH_UNMODIFIED, DELETE_CHANGED_FILE, EXPAND_ALL_CHANGES, IGNORE_AND_UNTRACK, IGNORE_EXTENSION, IGNORE_FILE,
        KEEP_CURRENT, OPEN_CHANGED_FILE, STAGE, TAKE_INCOMING, TOGGLE_ANNOTATE, UNDO_CHANGES, UNSTAGE, VIEW_FILE_HISTORY,
    },
    changes_model::{ChangeNode, ChangeTrees, VisibleNode, section_at, section_index, section_name, shown_on_one_line},
    changes_view::{ChangesView, SelectedRow},
    compare_conflict::{COMPARE_CONFLICT, ConflictSides},
    merge_commands::MERGE_FILE,
};

/// The rows that the trees of the Git Changes window show, and what is collapsed, held apart from the window so that a tree can build its rows while the
/// window is busy (GITCHANGES-045 to GITCHANGES-052).
#[derive(Debug, Default)]
pub(crate) struct TreeRowSource {
    /// The trees that the rows were built from.
    trees: Option<Arc<ChangeTrees>>,
    /// What each section shows, by [`crate::changes_model::TREE_SECTIONS`].
    sections: [SectionRows; 3],
}

/// The shown rows of one section, with what decides how each row is drawn.
#[derive(Debug, Default)]
struct SectionRows {
    /// The rows that are shown, in order; `None` while the section is collapsed.
    rows: Option<Arc<[VisibleNode]>>,
    /// The collapsed folders of the section.
    collapsed: Arc<BTreeSet<RepositoryPath>>,
    /// Whether the repository row is expanded.
    is_root_expanded: bool,
    /// Whether the section shows its files in the list view with columns (GITCHANGES-081).
    is_list: bool,
}

impl TreeRowSource {
    /// Takes the rows and expansion that `view` holds now. The rows and the collapsed folders are shared with the view, so nothing is
    /// copied here.
    pub(crate) fn new(view: &ChangesView) -> Self {
        let trees = view.trees().cloned();
        let sections = array::from_fn(|index| {
            let section = section_at(index);
            SectionRows {
                rows: view.shown_rows_shared(section),
                collapsed: view.collapsed_folders_shared(section).unwrap_or_default(),
                is_root_expanded: view.is_root_expanded(section),
                is_list: view.is_list(),
            }
        });
        Self { trees, sections }
    }

    /// Returns the tree rows of `section` at `range` (GITCHANGES-045 to GITCHANGES-052).
    pub(crate) fn rows(&self, section: ChangeSection, range: Range<usize>) -> Vec<TreeRow> {
        let Some(trees) = self.trees.as_deref() else { return Vec::new() };
        let Some(section_rows) = self.sections.get(section_index(section)) else { return Vec::new() };
        let Some(rows) = section_rows.rows.as_deref() else { return Vec::new() };
        range
            .filter_map(|index| {
                rows.get(index).map(|row| tree_row(section, *row, trees, &section_rows.collapsed, section_rows.is_root_expanded, section_rows.is_list))
            })
            .collect()
    }
}

/// Returns the name of the repository as its row and its title show it (GITCHANGES-001).
pub(crate) fn repository_name(top_folder: &Path) -> String {
    top_folder.display().to_string()
}

/// Returns the tooltip of the row `row` of `section` (GITCHANGES-051).
fn row_tooltip(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees) -> String {
    match row {
        VisibleNode::Repository => shown_on_one_line(&repository_name(trees.top_folder())),
        VisibleNode::Node(index) => trees.section(section).node(index).map_or_else(String::new, |node| node.tooltip.clone()),
    }
}

/// Returns the name that the row `row` of `section` has in the state `git.changes`: a file's or folder's shown name, or the repository's path.
pub(crate) fn row_name(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees) -> String {
    match row {
        VisibleNode::Repository => repository_name(trees.top_folder()),
        VisibleNode::Node(index) => trees.section(section).node(index).map_or_else(String::new, |node| node.name.clone()),
    }
}

/// Returns the path that the row `row` of `section` has in the state `git.changes` (GITCHANGES-091).
pub(crate) fn row_path(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees) -> String {
    match row {
        VisibleNode::Repository => repository_name(trees.top_folder()),
        VisibleNode::Node(index) => trees.section(section).node(index).map_or_else(String::new, |node| node.path.to_text()),
    }
}

/// Returns the kind of the row `row` of `section` in the state (GITCHANGES-091).
pub(crate) fn row_kind(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees) -> &'static str {
    match row {
        VisibleNode::Repository => "repository",
        VisibleNode::Node(index) => match trees.section(section).node(index) {
            Some(node) if node.is_folder => "folder",
            Some(_) => "file",
            None => "",
        },
    }
}

/// Returns the row `row` of `section` as the state `git.changes` shows it (GITCHANGES-091).
pub(crate) fn row_state(section: ChangeSection, row: VisibleNode, view: &ChangesView, trees: &ChangeTrees) -> Value {
    let node = match row {
        VisibleNode::Node(index) => trees.section(section).node(index),
        VisibleNode::Repository => None,
    };
    let is_expanded = match row {
        VisibleNode::Repository => view.is_root_expanded(section),
        VisibleNode::Node(_) => node.is_some_and(|node| view.is_node_expanded(section, node)),
    };
    let depth = match row {
        VisibleNode::Repository => 0,
        VisibleNode::Node(_) => node.map_or(0, |node| node.depth),
    };
    let is_selected = view.selected(section).is_some_and(|selected| selected_row_matches(section, row, selected, trees));
    json!({
        "section": section_name(section),
        "kind": row_kind(section, row, trees),
        "name": row_name(section, row, trees),
        "path": row_path(section, row, trees),
        "depth": depth,
        "letter": node.and_then(|node| node.letter),
        "tooltip": row_tooltip(section, row, trees),
        "conflict": node.and_then(|node| node.conflict),
        "isExpanded": is_expanded,
        "isSelected": is_selected,
    })
}

/// Returns whether the selected row `selected` is the row `row` of `section`.
fn selected_row_matches(section: ChangeSection, row: VisibleNode, selected: &SelectedRow, trees: &ChangeTrees) -> bool {
    match (row, selected) {
        (VisibleNode::Repository, SelectedRow::Repository) => true,
        (VisibleNode::Node(index), SelectedRow::Folder(path) | SelectedRow::File(path)) => {
            trees.section(section).node(index).is_some_and(|node| node.path == *path && node.is_folder == matches!(selected, SelectedRow::Folder(_)))
        }
        (VisibleNode::Repository, SelectedRow::Folder(_) | SelectedRow::File(_)) | (VisibleNode::Node(_), SelectedRow::Repository) => false,
    }
}

/// Returns the buttons that the row `row` of `section` shows under the pointer (GITCHANGES-052).
fn row_buttons(section: ChangeSection, node: Option<&ChangeNode>) -> Vec<TreeRowButton> {
    let unstage = TreeRowButton::new(UNSTAGE, "unstage", "Unstage");
    let stage = TreeRowButton::new(STAGE, "stage", "Stage");
    let undo = TreeRowButton::new(UNDO_CHANGES, "undo", "Undo Changes");
    match section {
        ChangeSection::Unmerged => Vec::new(),
        ChangeSection::Staged => vec![unstage],
        ChangeSection::Changes => match node {
            None => vec![undo, stage],
            Some(node) if node.is_folder => vec![undo, stage],
            Some(node) => {
                if node.file_kind == Some(ChangeKind::Added) {
                    vec![stage]
                } else {
                    vec![undo, stage]
                }
            }
        },
    }
}

/// Returns the row `row` of `section` as the tree view draws it (GITCHANGES-045 to GITCHANGES-052, GITCHANGES-081).
pub(crate) fn tree_row(
    section: ChangeSection,
    row: VisibleNode,
    trees: &ChangeTrees,
    collapsed: &BTreeSet<RepositoryPath>,
    is_root_expanded: bool,
    is_list: bool,
) -> TreeRow {
    let tooltip = row_tooltip(section, row, trees);
    match row {
        VisibleNode::Repository => {
            let expansion = if is_root_expanded { RowExpansion::Expanded } else { RowExpansion::Collapsed };
            let shown = shown_on_one_line(&repository_name(trees.top_folder()));
            TreeRow { expansion, ..TreeRow::new(0, shown, "repository") }.with_dimmed_text().with_buttons(row_buttons(section, None)).with_tooltip(tooltip)
        }
        VisibleNode::Node(index) => {
            let Some(node) = trees.section(section).node(index) else { return TreeRow::new(0, "", "file") };
            let is_expanded = node.is_folder && !collapsed.contains(&node.path);
            let expansion = if !node.is_folder {
                RowExpansion::None
            } else if is_expanded {
                RowExpansion::Expanded
            } else {
                RowExpansion::Collapsed
            };
            let icon =
                if node.is_folder { if is_expanded { "folder-open" } else { "folder-closed" } } else { file_icon(FileKind::of_path(Path::new(&node.name))) };
            let mut tree_row = TreeRow { expansion, ..TreeRow::new(node.depth, shown_on_one_line(&node.name), icon) };
            tree_row = tree_row.with_tooltip(tooltip).with_buttons(row_buttons(section, Some(node)));
            if node.is_folder {
                return tree_row.with_dimmed_text();
            }
            if is_list {
                tree_row = tree_row.with_second_text(shown_on_one_line(&list_path(trees.top_folder(), &node.path)));
            }
            match node.file_kind {
                Some(ChangeKind::Deleted) => tree_row = tree_row.with_struck_through_text(),
                Some(ChangeKind::InConflict(_)) => {
                    if let Some(conflict) = node.conflict {
                        tree_row = tree_row.with_dimmed_suffix(format!(" [{conflict}]"));
                    }
                }
                Some(ChangeKind::Modified | ChangeKind::Added | ChangeKind::Renamed | ChangeKind::Copied) | None => {}
            }
            if let Some(letter) = node.letter {
                tree_row = tree_row.with_letter(letter);
            }
            tree_row
        }
    }
}

/// Returns the text of the Path column for the file at `path` below `top_folder`: the repository folder's name and the file's folder, divided by the platform's
/// separator (GITCHANGES-081).
pub(crate) fn list_path(top_folder: &Path, path: &RepositoryPath) -> String {
    let repository = top_folder.file_name().map_or_else(|| repository_name(top_folder), |name| name.to_string_lossy().into_owned());
    let shown = path.to_shown_text();
    match shown.rsplit_once('/') {
        Some((folder, _)) if !folder.is_empty() => {
            format!("{repository}{MAIN_SEPARATOR_STR}{}", folder.replace('/', MAIN_SEPARATOR_STR))
        }
        Some(_) | None => repository,
    }
}

/// Returns the absolute path as commands take it for the row `row` of `section` (GITBASE-093).
pub(crate) fn row_command_path(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees) -> String {
    match row {
        VisibleNode::Repository => trees.top_folder().to_string_lossy().into_owned(),
        VisibleNode::Node(index) => match trees.section(section).node(index) {
            Some(node) => absolute_path_text(trees.top_folder(), Some(&node.path)),
            None => String::new(),
        },
    }
}

/// Returns the absolute path as commands take it for `relative_path` below `top_folder`, or the top folder itself for `None`. A path that is not valid text
/// is in the quoted form that Git prints (GITBASE-090, GITBASE-093).
pub(crate) fn absolute_path_text(top_folder: &Path, relative_path: Option<&RepositoryPath>) -> String {
    let Some(relative_path) = relative_path else { return top_folder.to_string_lossy().into_owned() };
    let mut bytes = top_folder.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(b'/');
    bytes.extend_from_slice(relative_path.as_bytes());
    RepositoryPath::from_bytes(bytes).to_text()
}

/// Returns the path on disk of the file with `relative_path` below `top_folder`, or `None` when no file on this computer can have that name. It is written as
/// the system writes paths, because the language services know a file by the text of its path.
pub(crate) fn absolute_os_path(top_folder: &Path, relative_path: &RepositoryPath) -> Option<PathBuf> {
    let relative = rustide_platform::path_from_bytes(relative_path.as_bytes())?;
    Some(with_own_separators(&top_folder.join(relative)))
}

/// Returns the rows of the context menu of the row `row` of `section` (GITCHANGES-083, GITCHANGES-084, GITCONFLICT-020).
pub(crate) fn context_menu(section: ChangeSection, row: VisibleNode, trees: &ChangeTrees, snapshot: Option<&RepositorySnapshot>) -> Vec<MenuItem> {
    let path = row_command_path(section, row, trees);
    let on_row = |command: CommandId| MenuItem::CommandRow(MenuCommandRow::new(command).with_argument("path", &path));
    let node = match row {
        VisibleNode::Node(index) => trees.section(section).node(index),
        VisibleNode::Repository => None,
    };
    let file_kind = node.filter(|node| !node.is_folder).and_then(|node| node.file_kind);
    if let Some(ChangeKind::InConflict(conflict)) = file_kind {
        return conflict_menu(&path, conflict, snapshot);
    }
    let Some(file_kind) = file_kind else {
        return folder_menu(section, &on_row, &path);
    };
    file_menu(section, file_kind, &on_row, &path)
}

/// Returns the context menu of a file that is not in conflict (GITCHANGES-083).
fn file_menu(section: ChangeSection, file_kind: ChangeKind, on_row: &impl Fn(CommandId) -> MenuItem, path: &str) -> Vec<MenuItem> {
    let is_untracked = section == ChangeSection::Changes && file_kind == ChangeKind::Added;
    let is_deleted = file_kind == ChangeKind::Deleted;
    let open = if is_deleted { MenuItem::DisabledCommand(OPEN_CHANGED_FILE) } else { on_row(OPEN_CHANGED_FILE) };
    let mut rows = vec![open];
    match section {
        ChangeSection::Staged => rows.push(MenuItem::CommandRow(MenuCommandRow::new(UNSTAGE).with_argument("path", path))),
        ChangeSection::Changes | ChangeSection::Unmerged => {
            rows.push(MenuItem::CommandRow(MenuCommandRow::new(STAGE).with_argument("path", path)));
            if !is_untracked {
                rows.push(on_row(UNDO_CHANGES));
            }
        }
    }
    rows.push(MenuItem::Separator);
    // The last commit does not have a new file, staged or not, and a deleted one has no lines to put notes beside (GITLINK-041).
    let has_no_notes = is_deleted || file_kind == ChangeKind::Added;
    let annotate = if has_no_notes { MenuItem::DisabledCommand(TOGGLE_ANNOTATE) } else { on_row(TOGGLE_ANNOTATE) };
    let compare =
        MenuItem::CommandRow(MenuCommandRow::new(COMPARE_WITH_UNMODIFIED).with_argument("path", path).with_argument("section", section_name(section)));
    if is_untracked {
        rows.extend([MenuItem::DisabledCommand(VIEW_FILE_HISTORY), MenuItem::DisabledCommand(COMPARE_WITH_UNMODIFIED), annotate]);
    } else {
        rows.extend([MenuItem::Command(VIEW_FILE_HISTORY), compare, annotate]);
    }
    rows.push(MenuItem::Separator);
    if is_untracked {
        rows.extend([on_row(DELETE_CHANGED_FILE), on_row(IGNORE_FILE), on_row(IGNORE_EXTENSION)]);
    } else {
        rows.push(on_row(IGNORE_AND_UNTRACK));
    }
    rows
}

/// Returns the context menu of a folder or of the repository row (GITCHANGES-084).
fn folder_menu(section: ChangeSection, on_row: &impl Fn(CommandId) -> MenuItem, path: &str) -> Vec<MenuItem> {
    let mut rows = Vec::new();
    match section {
        ChangeSection::Changes => {
            rows.push(MenuItem::CommandRow(MenuCommandRow::new(STAGE).with_argument("path", path)));
            rows.push(on_row(UNDO_CHANGES));
            rows.push(MenuItem::Separator);
            rows.push(MenuItem::Command(VIEW_FILE_HISTORY));
        }
        ChangeSection::Staged => {
            rows.push(MenuItem::CommandRow(MenuCommandRow::new(UNSTAGE).with_argument("path", path)));
            rows.push(MenuItem::Separator);
            rows.push(MenuItem::Command(VIEW_FILE_HISTORY));
        }
        ChangeSection::Unmerged => rows.push(MenuItem::Command(VIEW_FILE_HISTORY)),
    }
    rows.push(MenuItem::Separator);
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(COLLAPSE_ALL_CHANGES).with_argument("section", section_name(section))));
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(EXPAND_ALL_CHANGES).with_argument("section", section_name(section))));
    rows
}

/// Returns what the current and the incoming side are called in the rows of a menu (GITCONFLICT-020). Without an operation in progress, the conflict can only
/// have come from applying stashed changes, which keeps the stash.
fn names_of_sides(snapshot: Option<&RepositorySnapshot>) -> (&str, &str) {
    let Some(known) = snapshot else { return ("Local", "Remote") };
    match &known.ongoing_operation {
        Some(operation) => (&operation.current, &operation.incoming),
        None if known.stashes.is_empty() => ("Local", "Remote"),
        None => ("Ours", "Theirs"),
    }
}

/// Returns the context menu of a file in conflict (GITCONFLICT-020, GITCONFLICT-022, GITCONFLICT-023).
fn conflict_menu(path: &str, conflict: ConflictKind, snapshot: Option<&RepositorySnapshot>) -> Vec<MenuItem> {
    let compare = |sides: ConflictSides, label: String| {
        let row = MenuCommandRow::new(COMPARE_CONFLICT).with_argument("path", path).with_argument("sides", sides.name());
        MenuItem::CommandRow(row.with_own_label(label))
    };
    let ongoing = snapshot.and_then(|snapshot| snapshot.ongoing_operation.as_ref());
    let (current, incoming) = names_of_sides(snapshot);
    // A side without the file is taken by deleting the file.
    let [keep_label, take_label] = match conflict {
        ConflictKind::DeletedByIncoming | ConflictKind::AddedByCurrent => ["Keep File", "Delete File"],
        ConflictKind::DeletedByCurrent | ConflictKind::AddedByIncoming => ["Delete File", "Keep File"],
        ConflictKind::BothModified | ConflictKind::BothAdded | ConflictKind::BothDeleted => ["Keep Current", "Take Incoming"],
    };
    let keep = MenuCommandRow::new(KEEP_CURRENT).with_argument("path", path).with_own_label(format!("{keep_label} ({current})"));
    let take = MenuCommandRow::new(TAKE_INCOMING).with_argument("path", path).with_own_label(format!("{take_label} ({incoming})"));
    let (keep, take) = match ongoing {
        Some(operation) => (
            keep.with_tooltip(format!("Replace the file with the current version, from {}.", operation.current)),
            take.with_tooltip(format!("Replace the file with the incoming version, from {}.", operation.incoming)),
        ),
        None => (keep, take),
    };
    let mut rows = vec![MenuItem::CommandRow(MenuCommandRow::new(OPEN_CHANGED_FILE).with_argument("path", path)), MenuItem::Separator];
    match conflict {
        ConflictKind::DeletedByIncoming | ConflictKind::AddedByCurrent => {
            rows.push(compare(ConflictSides::Current, format!("Compare Current ({current})")));
            rows.push(compare(ConflictSides::Incoming, format!("View Incoming ({incoming})")));
        }
        ConflictKind::DeletedByCurrent | ConflictKind::AddedByIncoming => {
            rows.push(compare(ConflictSides::Current, format!("View Current ({current})")));
            rows.push(compare(ConflictSides::Incoming, format!("Compare Incoming ({incoming})")));
        }
        ConflictKind::BothModified | ConflictKind::BothAdded | ConflictKind::BothDeleted => rows.extend([
            MenuItem::CommandRow(MenuCommandRow::new(MERGE_FILE).with_argument("path", path).with_label("Merge...")),
            MenuItem::Separator,
            compare(ConflictSides::CurrentAndIncoming, "Compare Current and Incoming".to_owned()),
            compare(ConflictSides::Current, format!("Compare Current ({current})")),
            compare(ConflictSides::Incoming, format!("Compare Incoming ({incoming})")),
        ]),
    }
    let stage = MenuItem::CommandRow(MenuCommandRow::new(STAGE).with_argument("path", path));
    rows.extend([MenuItem::Separator, MenuItem::CommandRow(keep), MenuItem::CommandRow(take), MenuItem::Separator, stage]);
    rows
}

#[cfg(test)]
#[path = "../tests/unit/changes_rows.rs"]
mod tests;
