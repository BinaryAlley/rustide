//! Building a project's part of the [`SolutionTree`] from its MSBuild evaluation.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    iter,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{EvaluatedProject, PackageReference, ProjectItem};
use rustide_platform::{is_in_rustide_folder, is_same_path, is_temporary_file, normalize_lexically};

use crate::{
    DependencyGroupKind, FileKind, NodeId, NodeKey, NodeKind, ShownDisk, SolutionTree,
    file_nesting::{NestingRules, nest_files},
    name_order::NameOrder,
    solution_file::file_stem_text,
};

/// The name of a web project's web root folder.
const WEB_ROOT_FOLDER: &str = "wwwroot";

/// What a tree needs to know of a project: its evaluation, and its items, which a [`LoadedProject`](crate::LoadedProject) keeps apart from that.
pub(crate) trait ShownProject {
    /// Returns what was evaluated. Its items may be missing: they are in [`Self::shown_items`].
    fn evaluation(&self) -> &EvaluatedProject;

    /// Returns the files and folders the project shows.
    fn shown_items(&self) -> impl Iterator<Item = &ProjectItem>;
}

impl ShownProject for EvaluatedProject {
    fn evaluation(&self) -> &EvaluatedProject {
        self
    }

    fn shown_items(&self) -> impl Iterator<Item = &ProjectItem> {
        self.items.iter()
    }
}

/// Adds the contents of the project at `project_path` under its node `project_node`: the Dependencies node, the
/// properties folder, the web root folder, then the other folders and the files, nested as the tree's choice says. What the
/// project does not include is among them when the tree shows all its files (SETOOL-024).
pub(crate) fn add_project_contents(tree: &mut SolutionTree, project_node: NodeId, project_key: &NodeKey, project_path: &Path, shown: &impl ShownProject) {
    let mut root = FolderContents::of_items(project_path, shown.shown_items());
    let project = shown.evaluation();
    let shown_disk = Arc::clone(tree.shown_disk());
    if shown_disk.is_shown_for(project_path) {
        root.add_from_disk(project_path.parent().unwrap_or_else(|| Path::new("")), &shown_disk, project_path);
        if root.has_unread_contents {
            tree.mark_unread(project_node);
        }
    }
    let rules = tree.file_nesting().rules_for(project_path, project.is_web_project);
    if project.is_sdk_style {
        add_dependencies(tree, project_node, project_key, project);
    }
    if let Some(properties_folder) = project.properties_folder.as_deref()
        && let Some((name, path, contents)) = root.take_folder(properties_folder)
    {
        let node = tree.add_child(project_node, project_key.child(&name), NodeKind::PropertiesFolder, name.clone(), Some(path));
        contents.mark(tree, node);
        add_folder_contents(tree, node, &project_key.child(&name), &contents, rules);
    }
    if project.is_web_project
        && let Some((name, path, contents)) = root.take_folder(WEB_ROOT_FOLDER)
    {
        let node = tree.add_child(project_node, project_key.child(&name), NodeKind::WebRootFolder, name.clone(), Some(path));
        contents.mark(tree, node);
        add_folder_contents(tree, node, &project_key.child(&name), &contents, rules);
    }
    add_folder_contents(tree, project_node, project_key, &root, rules);
}

/// Returns the normalized paths of the files that [`add_project_contents`] adds a node for when the project at `project_path` shows `items`.
pub(crate) fn project_files<'items>(project_path: &Path, items: impl Iterator<Item = &'items ProjectItem>) -> HashSet<PathBuf> {
    let mut files = HashSet::new();
    let mut pending = vec![FolderContents::of_items(project_path, items)];
    while let Some(folder) = pending.pop() {
        files.extend(folder.files.into_iter().map(|file| file.path));
        pending.extend(folder.folders.into_values().map(|(_, _, contents)| contents));
    }
    files
}

/// Adds the Dependencies node and its non-empty groups.
fn add_dependencies(tree: &mut SolutionTree, project_node: NodeId, project_key: &NodeKey, project: &EvaluatedProject) {
    let dependencies_key = project_key.child("|dependencies");
    let dependencies_node = tree.add_child(project_node, dependencies_key.clone(), NodeKind::Dependencies, "Dependencies".to_owned(), None);
    let without_path = |name: String| (name, None::<PathBuf>);
    let package_text =
        |package: &PackageReference| package.version.as_ref().map_or_else(|| package.name.clone(), |version| format!("{} ({version})", package.name));
    // Only a project reference stands for a file of the user's, whose path can be copied (SECTX-033).
    let project_reference = |path: &String| (file_stem_text(Path::new(path)), Some(normalize_lexically(Path::new(path))));
    let groups = [
        (DependencyGroupKind::Analyzers, project.analyzers.iter().map(|path| without_path(file_stem_text(Path::new(path)))).collect::<Vec<_>>()),
        (DependencyGroupKind::Frameworks, project.framework_references.iter().cloned().map(without_path).collect()),
        (DependencyGroupKind::Packages, project.package_references.iter().map(package_text).map(without_path).collect()),
        (DependencyGroupKind::Projects, project.project_references.iter().map(project_reference).collect()),
    ];
    for (group_kind, mut dependencies) in groups {
        if dependencies.is_empty() {
            continue;
        }
        dependencies.sort_by_cached_key(|(name, _)| NameOrder::of(name));
        dependencies.dedup_by(|(name, _), (earlier_name, _)| name == earlier_name);
        let group_key = dependencies_key.child(group_kind.label());
        let group_node = tree.add_child(dependencies_node, group_key.clone(), NodeKind::DependencyGroup(group_kind), group_kind.label().to_owned(), None);
        for (name, path) in dependencies {
            tree.add_child(group_node, group_key.child(&name), NodeKind::Dependency(group_kind), name, path);
        }
    }
}

/// Adds the folders, then the files, of `contents` under `parent`, each group in the order of names (SETREE-038). The files nest by `rules`, or not at all when
/// there are none.
fn add_folder_contents(tree: &mut SolutionTree, parent: NodeId, parent_key: &NodeKey, contents: &FolderContents, rules: Option<NestingRules>) {
    for (name, path, folder) in contents.folders.values() {
        let key = parent_key.child(name);
        let node = tree.add_child(parent, key.clone(), NodeKind::Folder, name.clone(), Some(path.clone()));
        folder.mark(tree, node);
        add_folder_contents(tree, node, &key, folder, rules);
    }
    add_files(tree, parent, parent_key, &nested_files(&contents.files, rules), None);
}

/// The files of one folder by the index of the file they nest under, or `None` for those directly in the folder, each group in the order of names and each file
/// with its own index.
type NestedFiles<'files> = HashMap<Option<usize>, Vec<(usize, &'files ProjectFile)>>;

/// Returns `files`, those of one folder, by the file they nest under: by `rules`, or not at all when there are none. Those that the project does not include,
/// which come last, neither nest nor have others nested under them.
fn nested_files(files: &[ProjectFile], rules: Option<NestingRules>) -> NestedFiles<'_> {
    let parents = rules.map_or_else(Vec::new, |rules| {
        let included = files.iter().filter(|file| !file.is_excluded);
        let nesting_input: Vec<(&str, Option<&str>)> = included.map(|file| (file.name.as_str(), file.dependent_upon.as_deref())).collect();
        nest_files(&nesting_input, rules)
    });
    let mut nested = NestedFiles::new();
    for ((index, file), nesting_parent) in files.iter().enumerate().zip(parents.into_iter().chain(iter::repeat(None))) {
        nested.entry(nesting_parent).or_default().push((index, file));
    }
    for group in nested.values_mut() {
        group.sort_by_cached_key(|(_, file)| NameOrder::of(&file.name));
    }
    nested
}

/// Adds the files of `files` that nest under the one with the index `nesting_parent`, whose node is `parent`, and recursively the files nested under each of
/// them. The key of each is that of its folder, `folder_key`, with its name, whatever it nests under, so that it stays the same when the nesting changes
/// (SENEST-005).
fn add_files(tree: &mut SolutionTree, parent: NodeId, folder_key: &NodeKey, files: &NestedFiles<'_>, nesting_parent: Option<usize>) {
    for (index, file) in files.get(&nesting_parent).into_iter().flatten() {
        let node =
            tree.add_child(parent, folder_key.child(&file.name), NodeKind::File(FileKind::of_path(&file.path)), file.name.clone(), Some(file.path.clone()));
        if file.is_linked {
            tree.mark_linked(node);
        }
        if file.is_excluded {
            tree.mark_excluded(node);
        }
        add_files(tree, node, folder_key, files, Some(*index));
    }
}

/// The folders and files of one folder of a project, as its items place them.
#[derive(Debug, Default)]
struct FolderContents {
    /// The subfolders in the order of their names, with their display name and path.
    folders: BTreeMap<NameOrder, (String, PathBuf, Self)>,
    /// The files directly in this folder.
    files: Vec<ProjectFile>,
    /// The names of `files` with the letters A to Z in lower case, since a name that differs in nothing else counts once.
    file_names: HashSet<String>,
    /// Whether the project does not include this folder.
    is_excluded: bool,
    /// Whether something is in the folder on the disk, which was not read yet.
    has_unread_contents: bool,
}

/// A file of a project, as one item gives it.
#[derive(Debug)]
struct ProjectFile {
    /// The file name shown.
    name: String,
    /// The file's path on disk.
    path: PathBuf,
    /// Whether the file lies outside the folder of the project.
    is_linked: bool,
    /// The file it nests under, from the `DependentUpon` metadata.
    dependent_upon: Option<String>,
    /// Whether the project does not include the file.
    is_excluded: bool,
}

impl FolderContents {
    /// Returns the folders and files at the top of the project at `project_path`, as its `items` place them.
    fn of_items<'items>(project_path: &Path, items: impl Iterator<Item = &'items ProjectItem>) -> Self {
        let project_folder = project_path.parent().unwrap_or_else(|| Path::new(""));
        let mut root = Self::default();
        // MSBuild takes the temporary file of a save that was cut off for one of the user's (FILECMD-042), and what Rustide itself keeps too (SOLSTATE-002).
        let is_of_the_user = |path: &Path| !is_temporary_file(path) && !is_in_rustide_folder(path);
        for item in items.filter(|item| is_of_the_user(Path::new(&item.path))) {
            root.add_item(project_folder, item);
        }
        root
    }

    /// Places `item` where it shows in the project: at its `Link` path, or at its path relative to `project_folder`, or
    /// at the top by its file name when it lies outside the project folder.
    fn add_item(&mut self, project_folder: &Path, item: &ProjectItem) {
        let path = normalize_lexically(Path::new(&item.path));
        let shown_path = item.link.as_ref().map_or_else(
            || path.strip_prefix(project_folder).map_or_else(|_| PathBuf::from(path.file_name().unwrap_or_default()), Path::to_path_buf),
            PathBuf::from,
        );
        let segments: Vec<String> = shown_path
            .to_string_lossy()
            .split(['\\', '/'])
            .map(str::to_owned)
            .filter(|segment| !segment.is_empty() && Path::new(segment).components().all(|component| matches!(component, Component::Normal(_))))
            .collect();
        let is_folder = item.item_type == "Folder";
        let (folder_segments, file_name) =
            if is_folder { (segments.as_slice(), None) } else { segments.split_last().map_or((&[][..], None), |(last, rest)| (rest, Some(last))) };
        let mut folder = self;
        let mut folder_path = project_folder.to_path_buf();
        for segment in folder_segments {
            folder_path.push(segment);
            let entry = folder.folders.entry(NameOrder::of(segment)).or_insert_with(|| (segment.clone(), folder_path.clone(), Self::default()));
            folder = &mut entry.2;
        }
        if let Some(name) = file_name
            && folder.file_names.insert(name.to_ascii_lowercase())
        {
            let is_linked = !path.starts_with(project_folder);
            folder.files.push(ProjectFile { name: name.clone(), path, is_linked, dependent_upon: item.dependent_upon.clone(), is_excluded: false });
        }
    }

    /// Adds what `shown_disk` knows of `folder`, the one that these are the contents of, and that the project at `project_path` does not include, and the
    /// same for the folders in it. Everything that the project includes has to be there already.
    fn add_from_disk(&mut self, folder: &Path, shown_disk: &ShownDisk, project_path: &Path) {
        let Some(listing) = shown_disk.listing(folder) else {
            self.has_unread_contents = true;
            return;
        };
        for name in listing.files() {
            let path = folder.join(name);
            if !is_same_path(&path, project_path) && self.file_names.insert(name.to_ascii_lowercase()) {
                self.files.push(ProjectFile { name: name.clone(), path, is_linked: false, dependent_upon: None, is_excluded: true });
            }
        }
        for listed in listing.folders() {
            let excluded = || (listed.name.clone(), folder.join(&listed.name), Self { is_excluded: true, ..Self::default() });
            let (_, path, contents) = self.folders.entry(NameOrder::of(&listed.name)).or_insert_with(excluded);
            if listed.has_contents {
                contents.add_from_disk(path, shown_disk, project_path);
            }
        }
    }

    /// Notes at the node `node`, which shows this folder in `tree`, whether the project does not include it and whether something in it was not read yet.
    fn mark(&self, tree: &mut SolutionTree, node: NodeId) {
        if self.is_excluded {
            tree.mark_excluded(node);
        }
        if self.has_unread_contents {
            tree.mark_unread(node);
        }
    }

    /// Removes the top-level folder `name`, matched ignoring case, if the project includes it, and returns its display name, path and contents.
    fn take_folder(&mut self, name: &str) -> Option<(String, PathBuf, Self)> {
        let place = NameOrder::of(name.trim_matches(['\\', '/']));
        if self.folders.get(&place)?.2.is_excluded { None } else { self.folders.remove(&place) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_tree_builder.rs"]
mod tests;
