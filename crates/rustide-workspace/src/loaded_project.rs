//! The [`LoadedProject`] type.

use std::{
    ops::Deref,
    path::{Path, PathBuf},
    slice,
    sync::OnceLock,
};

use rustide_host_protocol::{EvaluatedProject, ProjectItem};
use rustide_platform::{PathMap, is_same_path, normalize_lexically, path_after_rename};

use crate::{
    ChangedFiles, EntryRemoval, ProjectChange, ProjectContents, ProjectKind, ProjectModel,
    entry_rename::usual_kind,
    file_nesting::file_name_of,
    project_membership::patterns_after,
    project_patterns::ProjectPatterns,
    project_tree_builder::{ShownProject, project_files},
    solution_file::{file_stem_text, resolve_path},
    solution_tree::SharedFiles,
};

/// The type of the item that is an empty folder.
pub(crate) const FOLDER_ITEM: &str = "Folder";

/// A project as the language host evaluated it, with the items added since, which a session shares with its clones and reads like the evaluation.
#[derive(Debug)]
pub struct LoadedProject {
    /// The project file.
    path: PathBuf,
    /// What was evaluated, and the items added since.
    contents: ProjectContents,
    /// The files the project shows, once a tree needed them. Collecting them takes time that grows with the project, so it is
    /// left to whoever builds the tree, and done once for every tree.
    files: OnceLock<SharedFiles>,
}

impl LoadedProject {
    /// The type of the items that the language services compile.
    pub const COMPILED_ITEM: &'static str = "Compile";

    /// Creates the project at `path` from its evaluation. What the evaluation says of a container project as if it were a C# project is left out, so that
    /// nothing takes it for one (SETREE-047).
    pub(crate) fn new(path: PathBuf, mut project: EvaluatedProject) -> Self {
        if ProjectKind::is_container_project(&path) {
            project.is_web_project = false;
            project.is_test_project = false;
            project.start_target = None;
            project.package_references = Vec::new();
            project.restore = None;
        }
        Self::with_contents(path, ProjectContents::new(project))
    }

    /// Creates the project at `path` that consists of `contents`.
    const fn with_contents(path: PathBuf, contents: ProjectContents) -> Self {
        Self { path, contents, files: OnceLock::new() }
    }

    /// Returns whether Start can start the project: it builds a program, or it is a web project or a test project (STARTBAR-014).
    pub fn can_be_started(&self) -> bool {
        self.start_target.is_some() || self.is_web_project || self.is_test_project
    }

    /// Returns the normalized paths of the files the project shows, collecting them the first time.
    pub(crate) fn files(&self) -> &SharedFiles {
        self.files.get_or_init(|| project_files(&self.path, self.items.iter()).into())
    }

    /// Returns the project with those of `files` and of the empty `folders` that its patterns take and that it does not have yet, or `None` when there are
    /// none. All are absolute paths. The new project shares what it had with this one, so that this takes as long as there are `files` and `folders`, once
    /// [`ProjectItems::collect_paths`](crate::ProjectItems::collect_paths) was called (FILEOP-194).
    pub(crate) fn with_items(&self, files: &[PathBuf], folders: &[PathBuf]) -> Option<Self> {
        if self.item_patterns.is_empty() {
            return None;
        }
        let patterns = ProjectPatterns::of(&self.path, self);
        let taken_files = files.iter().filter_map(|path| patterns.item_type_of(path).map(|item_type| (path.as_path(), item_type)));
        let taken_folders = folders.iter().filter(|path| patterns.take_files_in(path)).map(|path| (path.as_path(), FOLDER_ITEM));
        let new_items = self.unknown_items(taken_files.chain(taken_folders));
        (!new_items.is_empty()).then(|| Self::with_contents(self.path.clone(), self.contents.with_items(new_items)))
    }

    /// Returns the project with references to the projects `added` and without those to `removed`, or `None` when that changes nothing.
    pub(crate) fn with_references(&self, added: &[PathBuf], removed: &[PathBuf]) -> Option<Self> {
        let has = |projects: &[PathBuf], reference: &str| projects.iter().any(|project| is_same_path(&normalize_lexically(Path::new(reference)), project));
        let mut references = self.project_references.clone();
        references.retain(|reference| !has(removed, reference));
        for path in added {
            if !references.iter().any(|reference| has(slice::from_ref(path), reference)) {
                references.push(path.to_string_lossy().into_owned());
            }
        }
        (references != self.project_references).then(|| Self::with_contents(self.path.clone(), self.contents.with_project_references(references)))
    }

    /// Returns the project as its patterns are once its file, which has the text `before`, has the text `after`, or `None` when they stay. Its items are the
    /// same.
    pub(crate) fn with_file_text(&self, before: &str, after: &str) -> Option<Self> {
        let item_patterns = patterns_after(&self.item_patterns, before, after)?;
        Some(Self::with_contents(self.path.clone(), self.contents.with_item_patterns(item_patterns)))
    }

    /// Returns the project as it is expected to be with those of `files` that are there and without those that are gone, as far as its patterns take them, and
    /// the new files that it compiles; or `None` when nothing changes (OUTSIDE-066). An item of another type than the pattern gives the file is one that the
    /// project names itself, so it stays, under its new name when it was renamed.
    pub(crate) fn following(&self, files: &ChangedFiles) -> Option<(Self, Vec<PathBuf>)> {
        let without = self.without_entries(files);
        let added = without.as_ref().unwrap_or(self).with_added_entries(files);
        let (changed, mut new_sources) = match (added, without) {
            (Some(added), _) => added,
            (None, Some(without)) => (without, Vec::new()),
            (None, None) => return self.following_names(files),
        };
        let Some((followed, further_sources)) = changed.following_names(files) else { return Some((changed, new_sources)) };
        new_sources.extend(further_sources);
        Some((followed, new_sources))
    }

    /// Returns the project with the items that its file has a new entry for, and those of them that it compiles and did not have; or `None` when it has them.
    fn with_added_entries(&self, files: &ChangedFiles) -> Option<(Self, Vec<PathBuf>)> {
        let mut added: PathMap<ProjectItem> = PathMap::default();
        for item in files.added_entries(&self.path) {
            added.insert(Path::new(&item.path), item.clone());
        }
        if added.is_empty() || self.items.iter().filter(|item| added.get(Path::new(&item.path)) == Some(item)).count() == added.len() {
            return None;
        }
        let is_new = |item: &&ProjectItem| !self.items.contains(Path::new(&item.path));
        let new_items: Vec<ProjectItem> = files.added_entries(&self.path).filter(is_new).cloned().collect();
        let new_sources = new_items.iter().filter(|item| item.item_type == Self::COMPILED_ITEM).map(|item| PathBuf::from(&item.path)).collect();
        let known = self.items.iter().map(|item| added.get(Path::new(&item.path)).unwrap_or(item)).cloned();
        Some((Self::with_contents(self.path.clone(), self.contents.with_all_items(known.chain(new_items).collect())), new_sources))
    }

    /// Returns the project without the items that its file has no entry for any more, or `None` when that are none.
    fn without_entries(&self, files: &ChangedFiles) -> Option<Self> {
        let removals: Vec<&EntryRemoval> = files.removed_entries(&self.path).collect();
        let is_removed = |item: &ProjectItem| removals.iter().any(|removal| removal.covers(Path::new(&item.path)));
        if removals.is_empty() || !self.items.iter().any(is_removed) {
            return None;
        }
        let left = self.items.iter().filter(|item| !is_removed(item)).cloned().collect();
        Some(Self::with_contents(self.path.clone(), self.contents.with_all_items(left)))
    }

    /// Does what [`Self::following`] says for the files that are there or gone or have another name.
    fn following_names(&self, files: &ChangedFiles) -> Option<(Self, Vec<PathBuf>)> {
        let (mut changed, mut new_sources) =
            self.with_renamed_entries(files.renames()).map_or((None, Vec::new()), |(renamed, sources)| (Some(renamed), sources));
        for change in files.project_files(&self.path) {
            // What an entry takes out from now on must not join by its pattern, and what none takes out any more can.
            let known = changed.as_ref().unwrap_or(self);
            changed = known.with_file_text(change.before(), change.after()).map(|project| project.without_excluded(known, files)).or(changed);
        }
        if let Some((followed, further_sources)) = changed.as_ref().unwrap_or(self).following_patterns(files) {
            new_sources.extend(further_sources);
            changed = Some(followed);
        }
        changed.map(|project| (project, new_sources))
    }

    /// Returns the project without the items that only a pattern of `before`, the project as it was, took and that no pattern takes any more. A watch of the
    /// folders can have reported a file before the entry was known that takes it out (FILEOP-223). What `files` have a new entry for stays.
    fn without_excluded(self, before: &Self, files: &ChangedFiles) -> Self {
        let (patterns_before, patterns) = (ProjectPatterns::of(&before.path, before), ProjectPatterns::of(&self.path, &self));
        let is_excluded = |item: &ProjectItem| {
            let path = Path::new(&item.path);
            patterns_before.item_type_of(path) == Some(item.item_type.as_str())
                && patterns.item_type_of(path).is_none()
                && !files.added_entries(&self.path).any(|added| is_same_path(Path::new(&added.path), path))
        };
        if !self.items.iter().any(is_excluded) {
            return self;
        }
        let left = self.items.iter().filter(|item| !is_excluded(item)).cloned().collect();
        Self::with_contents(self.path.clone(), self.contents.with_all_items(left))
    }

    /// Returns the project with the second path of each of `renames` for the items that it names itself and that had the first one, and those of them that it
    /// compiles; or `None` when it names none. In a project that lists its files an item gets the kind of its new extension, as its entry does (FILEOP-091).
    fn with_renamed_entries(&self, renames: &[(PathBuf, PathBuf)]) -> Option<(Self, Vec<PathBuf>)> {
        if renames.is_empty() {
            return None;
        }
        let mut new_paths = PathMap::default();
        for (old, new) in renames {
            new_paths.insert(old, new);
        }
        let patterns = ProjectPatterns::of(&self.path, self);
        let is_listing = self.item_patterns.is_empty();
        let mut new_sources = Vec::new();
        let mut is_any_renamed = false;
        let mut items: Vec<ProjectItem> = self.items.iter().cloned().collect();
        for item in &mut items {
            let old = PathBuf::from(&item.path);
            let tied_to = item.dependent_upon.as_deref().zip(old.parent()).and_then(|(tie, folder)| new_paths.get(&resolve_path(folder, tie)));
            if let Some((tie, owner)) = item.dependent_upon.as_mut().zip(tied_to) {
                let start = tie.len() - file_name_of(tie).len();
                tie.replace_range(start.., &owner.file_name().unwrap_or_default().to_string_lossy());
                is_any_renamed = true;
            }
            let Some(new) = new_paths.get(&old).filter(|_| patterns.item_type_of(&old) != Some(item.item_type.as_str())) else { continue };
            item.path = new.to_string_lossy().into_owned();
            if is_listing && item.item_type == usual_kind(&old) {
                usual_kind(new).clone_into(&mut item.item_type);
            }
            if item.item_type == Self::COMPILED_ITEM {
                new_sources.push((*new).clone());
            }
            is_any_renamed = true;
        }
        is_any_renamed.then(|| (Self::with_contents(self.path.clone(), self.contents.with_all_items(items)), new_sources))
    }

    /// Does what [`Self::following`] says for the files that a pattern takes.
    fn following_patterns(&self, files: &ChangedFiles) -> Option<(Self, Vec<PathBuf>)> {
        if self.item_patterns.is_empty() {
            return None;
        }
        let patterns = ProjectPatterns::of(&self.path, self);
        let mut gone = PathMap::default();
        for (path, item_type) in patterns.take_from(files.gone()) {
            gone.insert(path, item_type);
        }
        let is_gone = |item: &ProjectItem| {
            let path = Path::new(&item.path);
            let is_gone_folder = item.item_type == FOLDER_ITEM && files.gone_folders().iter().any(|folder| is_same_path(folder, path));
            is_gone_folder || gone.get(path).is_some_and(|item_type| *item_type == item.item_type)
        };
        let new_folders = files.present_folders().iter().filter(|path| patterns.take_files_in(path)).map(|path| (path.as_path(), FOLDER_ITEM));
        let new_items = self.unknown_items(patterns.take_from(files.present()).into_iter().chain(new_folders));
        let is_any_gone = !(gone.is_empty() && files.gone_folders().is_empty()) && self.items.iter().any(is_gone);
        if new_items.is_empty() && !is_any_gone {
            return None;
        }
        let new_sources = new_items.iter().filter(|item| item.item_type == Self::COMPILED_ITEM).map(|item| PathBuf::from(&item.path)).collect();
        let contents = if is_any_gone {
            self.contents.with_all_items(self.items.iter().filter(|item| !is_gone(item)).cloned().chain(new_items).collect())
        } else {
            self.contents.with_items(new_items)
        };
        Some((Self::with_contents(self.path.clone(), contents), new_sources))
    }

    /// Returns whether the file at `path` is an item of the project that no pattern takes, so that an entry somewhere must name it.
    pub(crate) fn has_by_entry(&self, path: &Path) -> bool {
        self.items.contains(path) && ProjectPatterns::of(&self.path, self).item_type_of(path).is_none()
    }

    /// Returns the paths that `is_wanted` takes of the files that are items of the project and that no pattern takes, so that entries somewhere must name them.
    pub(crate) fn paths_by_entry(&self, is_wanted: impl Fn(&Path) -> bool) -> Vec<&Path> {
        let patterns = ProjectPatterns::of(&self.path, self);
        let files = self.items.iter().filter(|item| item.item_type != FOLDER_ITEM).map(|item| Path::new(&item.path));
        files.filter(|path| is_wanted(path) && patterns.item_type_of(path).is_none()).collect()
    }

    /// Returns whether a file below the folder at `folder` is an item of the project that no pattern takes, so that an entry somewhere must name it. A folder
    /// without files is no such item: Rustide may have made it.
    pub(crate) fn has_by_entry_below(&self, folder: &Path) -> bool {
        let patterns = ProjectPatterns::of(&self.path, self);
        let is_below = |item: &ProjectItem| path_after_rename(Path::new(&item.path), folder, folder).is_some();
        self.items.iter().any(|item| item.item_type != FOLDER_ITEM && is_below(item) && patterns.item_type_of(Path::new(&item.path)).is_none())
    }

    /// Returns whether the folder at `folder` is one that the project does not include, so that what comes into it is not in the project either (SECTX-041): no
    /// pattern of it takes anything there, and a project that lists its files has neither the folder nor anything in it.
    pub fn leaves_folder_out(&self, folder: &Path) -> bool {
        if !self.item_patterns.is_empty() {
            return !ProjectPatterns::of(&self.path, self).take_files_in(folder);
        }
        let is_own = self.path.parent().is_some_and(|own| is_same_path(own, folder));
        !is_own && !self.items.iter().any(|item| path_after_rename(Path::new(&item.path), folder, folder).is_some())
    }

    /// Returns the items for those of `files`, each given with the type of its item, that the project does not have yet.
    fn unknown_items<'files>(&self, files: impl Iterator<Item = (&'files Path, &'files str)>) -> Vec<ProjectItem> {
        let new_files = files.filter(|(path, _)| !self.items.contains(path));
        let new_item = |(path, item_type): (&Path, &str)| ProjectItem {
            item_type: item_type.to_owned(),
            path: path.to_string_lossy().into_owned(),
            link: None,
            dependent_upon: None,
        };
        new_files.map(new_item).collect()
    }
}

impl Deref for LoadedProject {
    type Target = ProjectContents;

    fn deref(&self) -> &ProjectContents {
        &self.contents
    }
}

impl ShownProject for LoadedProject {
    fn evaluation(&self) -> &EvaluatedProject {
        &self.contents.evaluation
    }

    fn shown_items(&self) -> impl Iterator<Item = &ProjectItem> {
        self.contents.items.iter()
    }
}

impl ProjectModel for LoadedProject {
    fn change_for_adding(&self, files: &[PathBuf], folders: &[PathBuf]) -> ProjectChange {
        if files.is_empty() && folders.is_empty() {
            return ProjectChange::Nothing;
        }
        let entry_needed = ProjectChange::Files { paths: vec![self.path.clone()] };
        if self.item_patterns.is_empty() {
            return entry_needed;
        }
        let patterns = ProjectPatterns::of(&self.path, self);
        let not_taken: Vec<&PathBuf> = files.iter().filter(|path| patterns.item_type_of(path).is_none()).collect();
        let folders_of_not_taken = not_taken.iter().filter_map(|path| path.parent());
        if folders.iter().map(PathBuf::as_path).chain(folders_of_not_taken).any(|folder| !patterns.take_files_in(folder)) {
            return ProjectChange::Impossible { reason: format!("{} leaves this folder out.", file_stem_text(&self.path)) };
        }
        if not_taken.is_empty() { ProjectChange::Nothing } else { entry_needed }
    }

    fn first_file_name(&self, number: usize) -> String {
        let is_csharp = self.path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"));
        if is_csharp { format!("Class{number}.cs") } else { format!("File{number}.txt") }
    }
}

impl Eq for LoadedProject {}

impl PartialEq for LoadedProject {
    /// Compares what was evaluated. The files follow from it, so whether they were collected yet makes no difference.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.contents == other.contents
    }
}

#[cfg(test)]
#[path = "../tests/unit/loaded_project.rs"]
mod tests;
