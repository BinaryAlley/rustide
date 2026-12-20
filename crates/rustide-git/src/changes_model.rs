//! The [`ChangeTrees`] type: the changed files of a [`RepositorySnapshot`] as the trees of the Git Changes window show them, built away from the user
//! interface thread (GITCHANGES-045 to GITCHANGES-047, GITBASE-020).

use std::{
    array,
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
};

use crate::{
    ChangeKind, ChangeSection, RepositoryPath, RepositorySnapshot,
    changed_file::{conflict_text, letter_of, status_text},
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
    /// The top-level rows, folders before files, each group sorted by name without regard to case (GITCHANGES-047).
    pub(crate) roots: Vec<usize>,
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
        let mut raw: [RawFolder; 3] = array::from_fn(|_| RawFolder::default());
        for (index, file) in snapshot.files.iter().enumerate() {
            let section = section_index(file.section);
            if let Some(raw_folder) = raw.get_mut(section) {
                raw_folder.insert(file.path.as_bytes(), index);
            }
        }
        let inputs = TreeInputs { top_folder: &snapshot.top_folder, snapshot };
        let sections = array::from_fn(|index| {
            let raw_folder = raw.get(index);
            let mut tree = SectionTree::default();
            if let Some(folder) = raw_folder {
                tree.roots = flatten_children(folder, b"", 1, &inputs, &mut tree.nodes);
            }
            tree
        });
        Self { sections, top_folder: snapshot.top_folder.clone() }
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

/// A tree that no section uses, for the lookup that cannot fail.
static EMPTY_TREE: SectionTree = SectionTree { nodes: Vec::new(), roots: Vec::new() };

impl SectionTree {
    /// Returns whether the tree has no rows.
    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Returns the rows of the tree that are visible: the repository row, unless it is collapsed, and each folder's children while it is expanded.
    /// A tree without rows has no rows at all, not even the repository row (GITCHANGES-012).
    pub(crate) fn visible(&self, is_root_collapsed: bool, collapsed: &BTreeSet<RepositoryPath>) -> Vec<VisibleNode> {
        if self.roots.is_empty() {
            return Vec::new();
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
    /// The index of the file in the snapshot, when the entry is one.
    file: Option<usize>,
}

/// What the tree is built from: the snapshot and its top folder.
struct TreeInputs<'snapshot> {
    /// The repository's top folder, for the full paths of tooltips.
    top_folder: &'snapshot Path,
    /// The changed files.
    snapshot: &'snapshot RepositorySnapshot,
}

/// Adds the rows of the entries in `folder`, whose path in the repository is `prefix`, at `depth`, and returns their indices.
fn flatten_children(folder: &RawFolder, prefix: &[u8], depth: usize, inputs: &TreeInputs<'_>, nodes: &mut Vec<ChangeNode>) -> Vec<usize> {
    let snapshot = inputs.snapshot;
    let mut entries: Vec<RawEntry<'_>> = folder
        .folders
        .iter()
        .map(|(name, child)| RawEntry { name: name.as_slice(), folder: Some(child), file: None })
        .chain(folder.files.iter().filter_map(|index| {
            let file = snapshot.files.get(*index)?;
            Some(RawEntry { name: file_name(&file.path), folder: None, file: Some(*index) })
        }))
        .collect();
    entries.sort_by(|one, other| compare_entries(one, other));
    entries
        .into_iter()
        .filter_map(|entry| match entry.folder {
            Some(child_folder) => flatten_folder(entry.name, child_folder, prefix, depth, inputs, nodes),
            None => entry.file.and_then(|file_index| {
                let file = snapshot.files.get(file_index)?;
                let path = file.path.clone();
                let name = String::from_utf8_lossy(file_name(&path)).into_owned();
                let shown_name = shown_on_one_line(&name);
                let folder_display = absolute_display(inputs.top_folder, &parent_path(path.as_bytes()));
                let tooltip = format!("Name: {shown_name}\nFolder: {folder_display}\nStatus: {}", status_text(file));
                let conflict = match file.kind {
                    ChangeKind::InConflict(conflict) => Some(conflict_text(conflict)),
                    ChangeKind::Modified | ChangeKind::Added | ChangeKind::Deleted | ChangeKind::Renamed | ChangeKind::Copied => None,
                };
                let index = nodes.len();
                nodes.push(ChangeNode {
                    depth,
                    name,
                    path,
                    is_folder: false,
                    file_kind: Some(file.kind),
                    letter: Some(letter_of(file.kind)),
                    conflict,
                    tooltip,
                    children: Vec::new(),
                });
                Some(index)
            }),
        })
        .collect()
}

/// Adds one row for the folder `folder`, joined with each folder that holds nothing but one folder (GITCHANGES-046), starting with the name
/// `name` under the path `prefix`, and returns the index of the row.
fn flatten_folder(name: &[u8], folder: &RawFolder, prefix: &[u8], depth: usize, inputs: &TreeInputs<'_>, nodes: &mut Vec<ChangeNode>) -> Option<usize> {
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
    let index = nodes.len();
    let folder_path = RepositoryPath::from_bytes(path.clone());
    let folder_display = absolute_display(inputs.top_folder, &folder_path);
    nodes.push(ChangeNode {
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
    let children = flatten_children(last, &path, depth.saturating_add(1), inputs, nodes);
    if let Some(node) = nodes.get_mut(index) {
        node.children = children;
    }
    Some(index)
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

/// Returns `text` with a replacement character for each character that cannot be shown on one line, such as a line break
/// (GITCHANGES-051); the state and commands keep the exact name.
pub(crate) fn shown_on_one_line(text: &str) -> String {
    let is_unshowable = |character: char| character.is_control() || matches!(character, '\u{85}' | '\u{2028}' | '\u{2029}');
    if text.contains(is_unshowable) { text.replace(is_unshowable, "\u{FFFD}") } else { text.to_owned() }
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
