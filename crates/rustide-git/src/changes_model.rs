//! The [`ChangeTrees`] type: the changed files of a [`RepositorySnapshot`] as the trees of the Git Changes window show them, built away from the user
//! interface thread (GITCHANGES-045 to GITCHANGES-047, GITCHANGES-081, GITCHANGES-082, GITBASE-020).

use std::{
    array,
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
};

use crate::{
    ChangeKind, ChangeSection, CommitFile, RepositoryPath, RepositorySnapshot,
    changed_file::{conflict_text, letter_of, status_text},
    changes_filter::ChangesFilter,
};

/// The sections that hold trees, in the order in which their rows are listed (GITCHANGES-091).
pub(crate) const TREE_SECTIONS: [ChangeSection; 3] = [ChangeSection::Unmerged, ChangeSection::Staged, ChangeSection::Changes];

/// Returns the index of `section` among the tree sections, from 0 to 2.
pub(crate) const fn section_index(section: ChangeSection) -> usize {
    match section {
        ChangeSection::Unmerged => 0,
        ChangeSection::Staged => 1,
        ChangeSection::Changes => 2,
    }
}

/// Returns the section at `index` among the tree sections.
pub(crate) const fn section_at(index: usize) -> ChangeSection {
    match index {
        0 => ChangeSection::Unmerged,
        1 => ChangeSection::Staged,
        _ => ChangeSection::Changes,
    }
}

/// Returns the identifier that states and commands use for `section`.
pub(crate) const fn section_name(section: ChangeSection) -> &'static str {
    match section {
        ChangeSection::Unmerged => "unmerged",
        ChangeSection::Staged => "staged",
        ChangeSection::Changes => "changes",
    }
}

/// Returns the section that the identifier `name` stands for, or `None` for any other or for a section without a tree.
pub(crate) fn section_of_name(name: &str) -> Option<ChangeSection> {
    TREE_SECTIONS.into_iter().find(|section| section_name(*section) == name)
}

/// What the list view of the sections sorts its files by (GITCHANGES-081).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortColumn {
    /// The file's name.
    Name,
    /// The file's path.
    Path,
}

impl SortColumn {
    /// Returns the identifier that states use.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Path => "path",
        }
    }

    /// Returns the column that `name` stands for, or `None` when it names none.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "name" => Some(Self::Name),
            "path" => Some(Self::Path),
            _ => None,
        }
    }
}

/// How one section's files are sorted in the list view (GITCHANGES-081).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SectionSort {
    /// The column the rows are sorted by.
    pub(crate) column: SortColumn,
    /// Whether the rows go up.
    pub(crate) is_ascending: bool,
}

impl SectionSort {
    /// Returns how the rows are sorted after a click on the heading of `column`: by it, or the other way around when they are sorted by it already
    /// (GITCHANGES-081).
    pub(crate) fn after_click_on(self, column: SortColumn) -> Self {
        Self { column, is_ascending: self.column != column || !self.is_ascending }
    }
}

impl Default for SectionSort {
    fn default() -> Self {
        Self { column: SortColumn::Path, is_ascending: true }
    }
}

/// How the sections show their files: as a tree or a list, filtered by the filter box, and sorted (GITCHANGES-080 to GITCHANGES-082).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ChangesLayout {
    /// Whether the sections show a list of files with columns instead of trees.
    pub(crate) is_list: bool,
    /// The text of the filter box, which is empty when nothing is filtered.
    pub(crate) filter: String,
    /// How each section is sorted in the list view, by [`TREE_SECTIONS`].
    pub(crate) sorts: [SectionSort; 3],
}

/// A row of a section's tree that is shown: the synthetic repository row, or a node of the section's tree (GITCHANGES-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisibleNode {
    /// The row of the repository, at the top of the section's tree.
    Repository,
    /// The node at this index of the section's tree.
    Node(usize),
}

/// One node of a section's tree: a folder row, which can be joined with the single folders inside it, or a file row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangeNode {
    /// How deep the row is; the repository row is 0 and top-level folders and files are 1.
    pub(crate) depth: usize,
    /// The name shown for the row: the file's name, or the names of the joined folders with the platform's separator between them.
    pub(crate) name: String,
    /// The path in the repository: a file's path, or the full path of the last folder of a joined folder row.
    pub(crate) path: RepositoryPath,
    /// Whether the row is a folder.
    pub(crate) is_folder: bool,
    /// What happened to the file, for a file row.
    pub(crate) file_kind: Option<ChangeKind>,
    /// The letter at the right end of a file row (GITCHANGES-049).
    pub(crate) letter: Option<&'static str>,
    /// The words for the conflict of a file row in conflict (GITCONFLICT-011).
    pub(crate) conflict: Option<&'static str>,
    /// The tooltip of the row (GITCHANGES-051).
    pub(crate) tooltip: String,
    /// The indices of the rows directly below this folder, in order.
    pub(crate) children: Vec<usize>,
}

/// The tree of one section of the changes, without the synthetic repository row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SectionTree {
    /// Every node, the parent before its children.
    pub(crate) nodes: Vec<ChangeNode>,
    /// The top-level rows, folders before files, each group sorted by name without regard to case (GITCHANGES-047), or the files of the list view.
    pub(crate) roots: Vec<usize>,
    /// Whether this is the flat list view, which has no folders and no repository row (GITCHANGES-081).
    pub(crate) is_flat: bool,
    /// How many files the tree holds, kept here so that a section header needs no scan of the nodes.
    pub(crate) file_count: usize,
}

/// The trees of all sections of one [`RepositorySnapshot`], built from it (GITCHANGES-045 to GITCHANGES-047).
#[derive(Debug, Clone)]
pub(crate) struct ChangeTrees {
    /// The trees, in the order of [`TREE_SECTIONS`].
    sections: [SectionTree; 3],
    /// The repository's top folder, for the full paths that rows and tooltips show.
    top_folder: PathBuf,
}

impl ChangeTrees {
    /// Builds the trees of `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot) -> Self {
        let mut per_section: [Vec<TreeFile>; 3] = array::from_fn(|_| Vec::new());
        for file in &snapshot.files {
            let index = section_index(file.section);
            let kind = file.kind;
            let conflict = match kind {
                ChangeKind::InConflict(kind) => Some(conflict_text(kind)),
                ChangeKind::Modified | ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Renamed | ChangeKind::Copied => None,
            };
            let name = shown_on_one_line(&String::from_utf8_lossy(file_name(&file.path)));
            let folder_display = absolute_display(&snapshot.top_folder, &parent_path(file.path.as_bytes()));
            let tooltip = format!("Name: {name}\nFolder: {folder_display}\nStatus: {}", status_text(file));
            if let Some(files) = per_section.get_mut(index) {
                files.push(TreeFile { path: file.path.clone(), file_kind: Some(kind), letter: Some(letter_of(kind)), conflict, tooltip });
            }
        }
        let sections = array::from_fn(|index| {
            per_section.get(index).map_or_else(SectionTree::default, |files| build_tree(files, false, SectionSort::default(), &snapshot.top_folder))
        });
        Self { sections, top_folder: snapshot.top_folder.clone() }
    }

    /// Builds the trees of the sections as `layout` shows them: filtered by the filter box and, in the list view, sorted per section by its column
    /// (GITCHANGES-081, GITCHANGES-082).
    pub(crate) fn derive(&self, layout: &ChangesLayout) -> Self {
        let filter = ChangesFilter::new(&layout.filter);
        let sections = array::from_fn(|index| {
            let section = section_at(index);
            let source = self.section(section);
            let files: Vec<TreeFile> = source
                .nodes
                .iter()
                .filter(|node| !node.is_folder && filter.matches(&node.path))
                .map(|node| TreeFile {
                    path: node.path.clone(),
                    file_kind: node.file_kind,
                    letter: node.letter,
                    conflict: node.conflict,
                    tooltip: node.tooltip.clone(),
                })
                .collect();
            let sort = layout.sorts.get(index).copied().unwrap_or_default();
            build_tree(&files, layout.is_list, sort, &self.top_folder)
        });
        Self { sections, top_folder: self.top_folder.clone() }
    }

    /// Returns the repository's top folder.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns the tree of `section`.
    pub(crate) fn section(&self, section: ChangeSection) -> &SectionTree {
        self.sections.get(section_index(section)).unwrap_or(&EMPTY_TREE)
    }
}

/// Builds the tree of the files that a commit or stash changes, for the stash details window (GITSTASH-026, GITHISTORY-091). The tree is always a tree
/// of joined folders, not the list view, and its rows are shown without the repository row.
pub(crate) fn committed_files_tree(files: &[CommitFile], top_folder: &Path) -> SectionTree {
    let tree_files: Vec<TreeFile> = files
        .iter()
        .map(|file| {
            let name = shown_on_one_line(&String::from_utf8_lossy(file_name(&file.path)));
            let folder_display = absolute_display(top_folder, &parent_path(file.path.as_bytes()));
            let tooltip = format!("Name: {name}\nFolder: {folder_display}\nStatus: {}", file.status_text());
            TreeFile { path: file.path.clone(), file_kind: Some(file.kind), letter: Some(file.letter()), conflict: None, tooltip }
        })
        .collect();
    build_tree(&tree_files, false, SectionSort::default(), top_folder)
}

/// A file while the tree or list of a section is built.
#[derive(Debug, Clone)]
struct TreeFile {
    /// The path in the repository.
    path: RepositoryPath,
    /// What happened to it.
    file_kind: Option<ChangeKind>,
    /// The letter shown for it.
    letter: Option<&'static str>,
    /// The words for its conflict.
    conflict: Option<&'static str>,
    /// Its tooltip.
    tooltip: String,
}

/// Builds a section either as a tree of joined folders or as the flat list view, sorted as `sort` says.
fn build_tree(files: &[TreeFile], is_list: bool, sort: SectionSort, top_folder: &Path) -> SectionTree {
    if is_list {
        let mut order: Vec<usize> = (0..files.len()).collect();
        order.sort_by(|one, other| compare_for_list(files.get(*one), files.get(*other), sort));
        let nodes: Vec<ChangeNode> = order.iter().filter_map(|index| files.get(*index).map(|file| file_node(file, 1))).collect();
        let roots = (0..nodes.len()).collect();
        return SectionTree { nodes, roots, is_flat: true, file_count: files.len() };
    }
    let mut raw = RawFolder::default();
    for (index, file) in files.iter().enumerate() {
        raw.insert(file.path.as_bytes(), index);
    }
    let mut builder = TreeBuilder { files, top_folder, nodes: Vec::new() };
    let roots = builder.flatten_children(&raw, b"", 1);
    let TreeBuilder { nodes, .. } = builder;
    SectionTree { nodes, roots, is_flat: false, file_count: files.len() }
}

/// Compares two files of the list view by `sort`.
fn compare_for_list(one: Option<&TreeFile>, other: Option<&TreeFile>, sort: SectionSort) -> Ordering {
    let (Some(one), Some(other)) = (one, other) else { return Ordering::Equal };
    compare_in_list(&one.path, &other.path, sort)
}

/// Compares the places of the files at `one` and `other` in a list that is sorted by `sort` (GITCHANGES-081).
pub(crate) fn compare_in_list(one: &RepositoryPath, other: &RepositoryPath, sort: SectionSort) -> Ordering {
    let ordering = match sort.column {
        SortColumn::Name => compare_names(file_name(one), file_name(other)).then_with(|| compare_names(one.as_bytes(), other.as_bytes())),
        SortColumn::Path => compare_names(one.as_bytes(), other.as_bytes()),
    };
    if sort.is_ascending { ordering } else { ordering.reverse() }
}

/// Returns the node of `file` at `depth`.
fn file_node(file: &TreeFile, depth: usize) -> ChangeNode {
    ChangeNode {
        depth,
        name: shown_on_one_line(&String::from_utf8_lossy(file_name(&file.path))),
        path: file.path.clone(),
        is_folder: false,
        file_kind: file.file_kind,
        letter: file.letter,
        conflict: file.conflict,
        tooltip: file.tooltip.clone(),
        children: Vec::new(),
    }
}

/// A tree that no section uses, for the lookup that cannot fail.
static EMPTY_TREE: SectionTree = SectionTree { nodes: Vec::new(), roots: Vec::new(), is_flat: false, file_count: 0 };

impl SectionTree {
    /// Returns whether the tree has no rows.
    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Returns how many files the tree holds.
    pub(crate) const fn file_count(&self) -> usize {
        self.file_count
    }

    /// Returns the rows of the tree that are visible: the repository row, unless it is collapsed, and each folder's children while it is expanded. In the
    /// list view there is neither, only the files in their order. A tree without rows has no rows at all, not even the repository row (GITCHANGES-012).
    pub(crate) fn visible(&self, is_root_collapsed: bool, collapsed: &BTreeSet<RepositoryPath>) -> Vec<VisibleNode> {
        if self.roots.is_empty() {
            return Vec::new();
        }
        if self.is_flat {
            return self.roots.iter().map(|index| VisibleNode::Node(*index)).collect();
        }
        let mut rows = vec![VisibleNode::Repository];
        if !is_root_collapsed {
            self.push_visible(&self.roots, collapsed, &mut rows);
        }
        rows
    }

    /// Adds the nodes at `indices` and, while they are expanded, their children to `rows`.
    fn push_visible(&self, indices: &[usize], collapsed: &BTreeSet<RepositoryPath>, rows: &mut Vec<VisibleNode>) {
        for index in indices {
            rows.push(VisibleNode::Node(*index));
            if let Some(node) = self.nodes.get(*index).filter(|node| node.is_folder && !collapsed.contains(&node.path)) {
                self.push_visible(&node.children, collapsed, rows);
            }
        }
    }

    /// Returns the index of the folder node with the path `path`.
    pub(crate) fn find_folder(&self, path: &RepositoryPath) -> Option<usize> {
        self.nodes.iter().position(|node| node.is_folder && node.path == *path)
    }

    /// Returns the index of the node with the path `path` that is a folder when `is_folder` and a file otherwise.
    pub(crate) fn find_node(&self, path: &RepositoryPath, is_folder: bool) -> Option<usize> {
        self.nodes.iter().position(|node| node.is_folder == is_folder && node.path == *path)
    }

    /// Returns whether the tree has a node with the path `path` that is a folder when `is_folder` and a file otherwise.
    pub(crate) fn contains_node(&self, path: &RepositoryPath, is_folder: bool) -> bool {
        self.find_node(path, is_folder).is_some()
    }

    /// Returns the paths of every folder of the tree.
    pub(crate) fn folder_paths(&self) -> impl Iterator<Item = &RepositoryPath> {
        self.nodes.iter().filter(|node| node.is_folder).map(|node| &node.path)
    }

    /// Returns the node at `index`.
    pub(crate) fn node(&self, index: usize) -> Option<&ChangeNode> {
        self.nodes.get(index)
    }
}

/// A folder while the tree is built, before the folders with a single folder inside them are joined (GITCHANGES-046).
#[derive(Debug, Default)]
struct RawFolder {
    /// The folders below, by the bytes of their names.
    folders: BTreeMap<Vec<u8>, Self>,
    /// The indices of the files directly in this folder.
    files: Vec<usize>,
}

impl RawFolder {
    /// Adds the file at `file_index` under the names of `path`, which are divided by slashes.
    fn insert(&mut self, path: &[u8], file_index: usize) {
        let names: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
        let Some((_, folders)) = names.split_last() else { return };
        let mut folder = self;
        for name in folders {
            folder = folder.folders.entry(name.to_vec()).or_default();
        }
        folder.files.push(file_index);
    }
}

/// What lies in a folder while it is built: the bytes of the name and whether it is a folder.
struct RawEntry<'raw> {
    /// The name of the entry.
    name: &'raw [u8],
    /// The folder, when the entry is one.
    folder: Option<&'raw RawFolder>,
    /// The index of the file in the section's files, when the entry is one.
    file: Option<usize>,
}

/// Builds the tree of a section from the files at the paths of the folder tree.
struct TreeBuilder<'a> {
    /// The files of the section.
    files: &'a [TreeFile],
    /// The repository's top folder, for the full paths of folder rows.
    top_folder: &'a Path,
    /// The nodes as they are added, the parent before its children.
    nodes: Vec<ChangeNode>,
}

impl TreeBuilder<'_> {
    /// Adds the rows of the entries in `folder`, whose path in the repository is `prefix`, at `depth`, and returns their indices.
    fn flatten_children(&mut self, folder: &RawFolder, prefix: &[u8], depth: usize) -> Vec<usize> {
        let mut entries: Vec<RawEntry<'_>> = folder
            .folders
            .iter()
            .map(|(name, child)| RawEntry { name: name.as_slice(), folder: Some(child), file: None })
            .chain(folder.files.iter().filter_map(|index| {
                let file = self.files.get(*index)?;
                Some(RawEntry { name: file_name(&file.path), folder: None, file: Some(*index) })
            }))
            .collect();
        entries.sort_by(|one, other| compare_entries(one, other));
        entries
            .into_iter()
            .filter_map(|entry| match entry.folder {
                Some(child_folder) => self.flatten_folder(entry.name, child_folder, prefix, depth),
                None => entry.file.and_then(|file_index| {
                    let file = self.files.get(file_index)?;
                    let index = self.nodes.len();
                    self.nodes.push(file_node(file, depth));
                    Some(index)
                }),
            })
            .collect()
    }

    /// Adds one row for the folder `folder`, joined with each folder that holds nothing but one folder (GITCHANGES-046), starting with the name
    /// `name` under the path `prefix`, and returns the index of the row.
    fn flatten_folder(&mut self, name: &[u8], folder: &RawFolder, prefix: &[u8], depth: usize) -> Option<usize> {
        let mut names = vec![name];
        let mut path = join_path(prefix, name);
        let mut last = folder;
        while last.files.is_empty() && last.folders.len() == 1 {
            let (child_name, child) = last.folders.iter().next()?;
            names.push(child_name.as_slice());
            path = join_path(&path, child_name);
            last = child;
        }
        let shown: String = names.iter().map(|part| String::from_utf8_lossy(part)).collect::<Vec<_>>().join(MAIN_SEPARATOR_STR);
        let folder_path = RepositoryPath::from_bytes(path.clone());
        let folder_display = absolute_display(self.top_folder, &folder_path);
        let index = self.nodes.len();
        self.nodes.push(ChangeNode {
            depth,
            name: shown,
            path: folder_path,
            is_folder: true,
            file_kind: None,
            letter: None,
            conflict: None,
            tooltip: folder_display,
            children: Vec::new(),
        });
        let children = self.flatten_children(last, &path, depth.saturating_add(1));
        if let Some(node) = self.nodes.get_mut(index) {
            node.children = children;
        }
        Some(index)
    }
}

/// Returns the bytes of `prefix` with `name` below it, divided by a slash.
fn join_path(prefix: &[u8], name: &[u8]) -> Vec<u8> {
    let mut joined = Vec::with_capacity(prefix.len().saturating_add(name.len()).saturating_add(1));
    if !prefix.is_empty() {
        joined.extend_from_slice(prefix);
        joined.push(b'/');
    }
    joined.extend_from_slice(name);
    joined
}

/// Returns the name of the file with `path`.
fn file_name(path: &RepositoryPath) -> &[u8] {
    path.as_bytes().rsplit(|byte| *byte == b'/').next().unwrap_or_default()
}

/// Returns the path of the folder that holds the file with `path`.
fn parent_path(path: &[u8]) -> RepositoryPath {
    let end = path.iter().rposition(|byte| *byte == b'/').unwrap_or_default();
    RepositoryPath::from_bytes(path.get(..end).unwrap_or_default().to_vec())
}

/// Returns the absolute path shown for the folder with `relative_path` below `top_folder`.
fn absolute_display(top_folder: &Path, relative_path: &RepositoryPath) -> String {
    let shown = relative_path.to_shown_text();
    let mut path = top_folder.to_path_buf();
    for part in shown.split('/').filter(|part| !part.is_empty()) {
        path.push(part);
    }
    shown_on_one_line(&path.display().to_string())
}

/// Returns `text` with a replacement character for each character that cannot be shown on one line, such as a line break, and for each that turns the direction
/// of writing (GITCHANGES-051, GITBASE-090); the state and commands keep the exact text.
pub(crate) fn shown_on_one_line(text: &str) -> String {
    if text.contains(is_unshowable) { text.replace(is_unshowable, "\u{FFFD}") } else { text.to_owned() }
}

/// Returns `text` as [`shown_on_one_line`] does, but with its line breaks and tabs, for texts of several lines such as the message of a commit (GITBASE-090).
pub(crate) fn shown_in_lines(text: &str) -> String {
    let is_replaced = |character: char| is_unshowable(character) && !matches!(character, '\n' | '\t');
    text.replace("\r\n", "\n").replace(is_replaced, "\u{FFFD}")
}

/// Returns whether `character` controls how a text is written instead of being a part of it. With one that turns the direction of writing a name can look like
/// another.
const fn is_unshowable(character: char) -> bool {
    let ends_line = matches!(character, '\u{2028}' | '\u{2029}');
    let turns_direction = matches!(character, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    character.is_control() || ends_line || turns_direction
}

/// Compares two entries of a folder: folders before files, and each by name without regard to case, then by its bytes (GITCHANGES-047).
fn compare_entries(one: &RawEntry<'_>, other: &RawEntry<'_>) -> Ordering {
    let is_folder = |entry: &RawEntry<'_>| entry.folder.is_some();
    is_folder(other).cmp(&is_folder(one)).then_with(|| compare_names(one.name, other.name))
}

/// Compares two names without regard to case, then by their bytes.
fn compare_names(one: &[u8], other: &[u8]) -> Ordering {
    let lowered = |name: &[u8]| String::from_utf8_lossy(name).to_lowercase();
    lowered(one).cmp(&lowered(other)).then_with(|| one.cmp(other))
}

#[cfg(test)]
#[path = "../tests/unit/changes_model.rs"]
mod tests;
