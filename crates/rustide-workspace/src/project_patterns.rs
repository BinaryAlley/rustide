//! The [`ProjectPatterns`] type.

use std::path::Path;

use rustide_host_protocol::EvaluatedProject;

use crate::{
    named_file::NamedFile,
    path_pattern::{PathPattern, path_names},
};

/// The patterns of one project, ready to be asked which files it takes by itself.
#[derive(Debug)]
pub(crate) struct ProjectPatterns {
    /// The [`path_names`] of the project's folder.
    folder: Vec<String>,
    /// The patterns, in the order the project evaluates them.
    patterns: Vec<TypedPatterns>,
}

/// An [`ItemPattern`](rustide_host_protocol::ItemPattern) resolved against the project's folder.
#[derive(Debug)]
struct TypedPatterns {
    /// The type of the items.
    item_type: String,
    /// What takes a file in.
    includes: Vec<PathPattern>,
    /// What leaves a file out again.
    excludes: Vec<PathPattern>,
}

impl ProjectPatterns {
    /// Returns the patterns of `project`, whose file is at `project_path`.
    pub(crate) fn of(project_path: &Path, project: &EvaluatedProject) -> Self {
        Self::of_kept(project_path, project, |_| true)
    }

    /// Returns the patterns of `project`, whose file is at `project_path`, with only those of what leaves files out that `is_kept` takes.
    pub(crate) fn of_kept(project_path: &Path, project: &EvaluatedProject, is_kept: impl Fn(&str) -> bool) -> Self {
        let folder = project_path.parent().map_or_default(path_names);
        let resolve = |patterns: &[String]| patterns.iter().filter_map(|pattern| PathPattern::new(pattern, &folder)).collect();
        let resolve_kept =
            |patterns: &[String]| patterns.iter().filter(|pattern| is_kept(pattern)).filter_map(|pattern| PathPattern::new(pattern, &folder)).collect();
        let patterns = project
            .item_patterns
            .iter()
            .map(|pattern| TypedPatterns {
                item_type: pattern.item_type.clone(),
                includes: resolve(&pattern.includes),
                excludes: resolve_kept(&pattern.excludes),
            })
            .collect();
        Self { folder, patterns }
    }

    /// Returns the type of the item that the file at `path` is by itself, or `None` when no pattern takes it.
    pub(crate) fn item_type_of(&self, path: &Path) -> Option<&str> {
        self.item_type_of_names(&path_names(path))
    }

    /// Returns the types of the items that the file at `path` is by itself, each once. It can be more than one when patterns of several types take it.
    pub(crate) fn item_types_of(&self, path: &Path) -> Vec<&str> {
        let names = path_names(path);
        let mut types: Vec<&str> = self.patterns.iter().filter(|patterns| patterns.take(&names)).map(|patterns| patterns.item_type.as_str()).collect();
        types.sort_unstable();
        types.dedup();
        types
    }

    /// Returns those of the sorted `files` that the patterns take, each once and with the type of its item. It looks only at files in the folders that the
    /// patterns are about, so asking every project of a large solution takes no longer than the files that they have.
    pub(crate) fn take_from<'files>(&self, files: &'files [NamedFile]) -> Vec<(&'files Path, &str)> {
        let mut folders: Vec<Vec<String>> = self.patterns.iter().flat_map(|patterns| &patterns.includes).map(PathPattern::leading_names).collect();
        folders.sort_unstable();
        // What lies in a folder comes right after it, and its files are looked at with that folder.
        folders.dedup_by(|inner, outer| inner.starts_with(outer));
        let candidates = folders.iter().flat_map(|folder| NamedFile::below(files, folder));
        candidates.filter_map(|file| self.item_type_of_names(file.names()).map(|item_type| (file.path(), item_type))).collect()
    }

    /// Returns whether the folder at `path` lies in the project's folder and the project takes at least some files in it. One where it takes none is left out
    /// as a whole, such as the folder of the build output.
    pub(crate) fn take_files_in(&self, path: &Path) -> bool {
        self.types_in(path).next().is_some()
    }

    /// Returns the types of the items that the project takes by itself in the folder at `path`, each once, as [`Self::take_files_in`] says.
    pub(crate) fn item_types_in(&self, path: &Path) -> Vec<&str> {
        let mut types: Vec<&str> = self.types_in(path).collect();
        types.sort_unstable();
        types.dedup();
        types
    }

    /// Returns the type of each pattern that takes files in the folder at `path`, when that lies in the project's folder.
    fn types_in(&self, path: &Path) -> impl Iterator<Item = &str> {
        let names = path_names(path);
        let is_inside = names.starts_with(&self.folder);
        let takes_some = move |patterns: &&TypedPatterns| {
            patterns.includes.iter().any(|include| patterns.take(&names.iter().cloned().chain([include.sample_name()]).collect::<Vec<_>>()))
        };
        self.patterns.iter().filter(move |_| is_inside).filter(takes_some).map(|patterns| patterns.item_type.as_str())
    }

    /// Returns the type of the item that the file whose [`path_names`] are `names` is by itself, or `None` when no pattern takes it.
    fn item_type_of_names(&self, names: &[String]) -> Option<&str> {
        self.patterns.iter().find(|patterns| patterns.take(names)).map(|patterns| patterns.item_type.as_str())
    }
}

impl TypedPatterns {
    /// Returns whether the patterns take the file whose [`path_names`] are `names`.
    fn take(&self, names: &[String]) -> bool {
        self.includes.iter().any(|pattern| pattern.matches(names)) && !self.excludes.iter().any(|pattern| pattern.matches(names))
    }
}
