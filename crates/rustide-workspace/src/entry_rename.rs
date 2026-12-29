//! The [`EntryRename`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;

use crate::{
    EntryRenameError, LoadedProject, TextInsertions,
    project_entries::{EntriesProblem, ITEM_GROUP, NAMING_ATTRIBUTES, TIE},
    project_references::{in_attribute, is_for_msbuild_alone, without_escapes},
    solution_file::resolve_path,
    xml_elements::{XmlElements, list_parts, unescape_xml},
};

/// What separates the names of a path in a project file, on every system.
const SEPARATORS: [char; 2] = ['/', '\\'];

/// The type of the items that are resources.
const RESOURCE_ITEM: &str = "EmbeddedResource";

/// The type of the items that a build does nothing with.
const OTHER_ITEM: &str = "None";

/// A new name for a file or a folder, and what it changes in the entries of a project file that name the file or something in the folder (FILEOP-091).
///
/// This is about text alone: neither the disk nor MSBuild is asked. Only the old name is replaced, where it stands, so the rest of each path keeps its
/// separators and its spelling (FILEOP-090, FILEOP-093). A pattern stays as it is, also when it covers the file. Entries under a condition are changed as any
/// other (FILEOP-092).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRename {
    /// The path that the file or folder has.
    old: PathBuf,
    /// The name that it gets.
    new_name: String,
    /// Whether an entry gets another kind when the new extension stands for one.
    changes_kinds: bool,
}

/// A change of a text: the bytes that go, and what comes in their place.
type Edit = (Range<usize>, String);

impl EntryRename {
    /// Creates the rename of the file or folder at `old`, an absolute path, to `new_name`, in a project that takes its files by patterns.
    pub const fn new(old: PathBuf, new_name: String) -> Self {
        Self { old, new_name, changes_kinds: false }
    }

    /// Returns the rename in a project that lists each of its files: an entry of the usual kind for the old extension becomes one of the usual kind for the new
    /// one (FILEOP-091).
    #[must_use]
    pub const fn in_listing_project(mut self) -> Self {
        self.changes_kinds = true;
        self
    }

    /// Returns what `text`, that of the project file at `project_file`, is with the new name, or `None` when nothing in it has to change.
    ///
    /// # Errors
    ///
    /// Returns [`EntryRenameError::NotAProject`] when the text is no valid XML, and [`EntryRenameError::Unclear`] when an entry names the file or folder in a
    /// way that only MSBuild can tell.
    pub fn change(&self, project_file: &Path, text: &str) -> Result<Option<String>, EntryRenameError> {
        let elements = XmlElements::of(text);
        elements.check().map_err(|reason| EntryRenameError::NotAProject { path: project_file.to_path_buf(), reason })?;
        let folder = project_file.parent().unwrap_or(project_file);
        let is_entry = |parent: Option<usize>| parent.and_then(|index| elements.get(index)).is_some_and(|group| group.name == ITEM_GROUP);
        let mut edits = TextInsertions::new(text);
        for (index, _) in elements.all().filter(|(_, element)| is_entry(element.parent)) {
            let changes = self.changes_of_entry(&elements, index, folder);
            for (place, new) in changes.ok_or_else(|| self.unclear(project_file))? {
                edits.replace(place, new);
            }
        }
        let changed = edits.finish();
        Ok((changed != text).then_some(changed))
    }

    /// Returns whether an entry in `text`, that of a project file or of a file that projects import, has the old name in a path, wherever that path leads. When
    /// none has, [`Self::change`] changes nothing in the text for any project, so that it need not be asked for each.
    ///
    /// # Errors
    ///
    /// Returns [`EntriesProblem::NotAProject`] when the text has the name and is no valid XML.
    pub(crate) fn is_name_in(&self, text: &str) -> Result<bool, EntriesProblem> {
        let name = self.old.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        // Most files do not have the name at all. Characters that are written by their numbers can hide it.
        if !text.contains(['%', '&']) && !text.to_lowercase().contains(&name) {
            return Ok(false);
        }
        let elements = XmlElements::of(text);
        elements.check().map_err(|_| EntriesProblem::NotAProject)?;
        let has_name = |place: Range<usize>| {
            let mut parts = list_parts(elements.source(place)).into_iter();
            // What follows a property can be a name too.
            parts.any(|part| plain(part).split([SEPARATORS[0], SEPARATORS[1], ')']).any(|written| self.is_old_name(written.trim())))
        };
        let is_entry = |parent: Option<usize>| parent.and_then(|index| elements.get(index)).is_some_and(|group| group.name == ITEM_GROUP);
        Ok(elements.all().filter(|(_, element)| is_entry(element.parent)).any(|(index, _)| {
            let attributes = NAMING_ATTRIBUTES.iter().chain([&TIE]).filter_map(|attribute| elements.attribute_place(index, attribute));
            let ties = elements.children(index).filter(|(_, child)| child.name == TIE);
            let tie_places = ties.filter_map(|(_, child)| Some(child.tag.end..child.end_tag.as_ref()?.start));
            attributes.chain(tie_places).any(has_name)
        }))
    }

    /// Returns the changes of the entry at `index` of `elements` in a project whose folder is `folder`, or `None` when only MSBuild can tell them.
    fn changes_of_entry(&self, elements: &XmlElements<'_>, index: usize, folder: &Path) -> Option<Vec<Edit>> {
        let mut changes = Vec::new();
        for place in NAMING_ATTRIBUTES.iter().filter_map(|attribute| elements.attribute_place(index, attribute)) {
            changes.extend(self.changes_of_list(elements, &place, &[folder])?);
        }
        if self.changes_kinds {
            changes.extend(self.changes_of_kind(elements, index, folder));
        }
        let owners = ["Include", "Update"].into_iter().filter_map(|attribute| elements.attribute_place(index, attribute));
        let owner_paths = owners.flat_map(|place| list_parts(elements.source(place))).map(|owner| resolve_path(folder, &plain(owner)));
        let mut starts: Vec<PathBuf> = owner_paths.filter_map(|path| path.parent().map(Path::to_path_buf)).collect();
        starts.push(folder.to_path_buf());
        let starts: Vec<&Path> = starts.iter().map(PathBuf::as_path).collect();
        let tie_elements = elements.children(index).filter(|(_, child)| child.name == TIE);
        let tie_places = tie_elements.filter_map(|(_, child)| Some(child.tag.end..child.end_tag.as_ref()?.start));
        for place in tie_places.chain(elements.attribute_place(index, TIE)) {
            changes.extend(self.changes_of_list(elements, &place, &starts)?);
        }
        Some(changes)
    }

    /// Returns the changes in the list of paths at `place`, which start from one of `starts`, or `None` when only MSBuild can tell them.
    fn changes_of_list(&self, elements: &XmlElements<'_>, place: &Range<usize>, starts: &[&Path]) -> Option<Vec<Edit>> {
        let is_in_single_quotes = elements.source(0..place.start).ends_with('\'');
        let mut changes = Vec::new();
        let mut part_start = place.start;
        for part in list_parts(elements.source(place.clone())) {
            if let Some(name) = self.name_in(part, starts).ok()? {
                let written = in_attribute(&self.new_name);
                let written = if is_in_single_quotes { written.replace('\'', "&apos;") } else { written };
                changes.push((part_start + name.start..part_start + name.end, written));
            }
            part_start += part.len() + 1;
        }
        Some(changes)
    }

    /// Returns where the old name stands in `part`, a path as a project file has it that starts from one of `starts`, or `None` when the path leads elsewhere.
    ///
    /// # Errors
    ///
    /// Returns that only MSBuild can tell where it leads.
    fn name_in(&self, part: &str, starts: &[&Path]) -> Result<Option<Range<usize>>, OnlyForMsbuild> {
        let value = unescape_xml(part);
        if is_for_msbuild_alone(value.trim()) {
            return if self.may_be_named_by(&value) { Err(OnlyForMsbuild) } else { Ok(None) };
        }
        let written = without_escapes(value.trim());
        if written.is_empty() {
            return Ok(None);
        }
        let depth_below = |start: &&Path| resolve_path(start, &written).ancestors().position(|above| is_same_path(above, &self.old));
        let Some(depth) = starts.iter().find_map(depth_below) else { return Ok(None) };
        let mut names = Vec::new();
        let mut name_start = 0;
        for name in part.split(SEPARATORS) {
            let leading = name.len() - name.trim_start().len();
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                names.push((name_start + leading, trimmed));
            }
            name_start += name.len() + 1;
        }
        // With steps up behind the name, it does not stand where the path says.
        let (start, name) = names.into_iter().rev().nth(depth).ok_or(OnlyForMsbuild)?;
        if self.is_old_name(&plain(name)) { Ok(Some(start..start + name.len())) } else { Err(OnlyForMsbuild) }
    }

    /// Returns whether `value`, a path with something in it that only MSBuild can tell, can be that of the file or folder. A pattern names nothing by itself.
    fn may_be_named_by(&self, value: &str) -> bool {
        let after_properties = value.rsplit(')').next().unwrap_or_default();
        !value.contains(['*', '?']) && after_properties.split(SEPARATORS).any(|name| self.is_old_name(&without_escapes(name.trim())))
    }

    /// Returns whether `name` is the old name. The letter case makes no difference, as in MSBuild.
    fn is_old_name(&self, name: &str) -> bool {
        self.old.file_name().is_some_and(|old| old.to_string_lossy().to_lowercase() == name.to_lowercase())
    }

    /// Returns what gives the entry at `index` of `elements` another kind, if it is that of the file alone and has the usual kind for the old extension.
    fn changes_of_kind(&self, elements: &XmlElements<'_>, index: usize, folder: &Path) -> Vec<Edit> {
        let (old_kind, new_kind) = (usual_kind(&self.old), usual_kind(Path::new(&self.new_name)));
        let include = elements.attribute_place(index, "Include").map_or("", |place| elements.source(place));
        let is_of_file = is_same_path(&resolve_path(folder, &plain(include)), &self.old);
        let Some(element) = elements.get(index).filter(|element| is_of_file && old_kind != new_kind && element.name == old_kind) else { return Vec::new() };
        let name_after = |start: usize| (start..start + old_kind.len(), new_kind.to_owned());
        let end_name = element.end_tag.as_ref().map(|tag| name_after(tag.start + "</".len()));
        [name_after(element.tag.start + "<".len())].into_iter().chain(end_name).collect()
    }

    /// Returns the error that says that only MSBuild can tell what the project file at `project_file` names.
    fn unclear(&self, project_file: &Path) -> EntryRenameError {
        let item = self.old.file_name().unwrap_or_default().to_string_lossy().into_owned();
        EntryRenameError::Unclear { path: project_file.to_path_buf(), item }
    }
}

/// Only MSBuild can tell what a path in a project file names.
#[derive(Debug)]
struct OnlyForMsbuild;

/// Returns the path or name `written` in a project file as it is meant.
fn plain(written: &str) -> String {
    without_escapes(unescape_xml(written).trim())
}

/// Returns the type of the item that a file with the name of `path` usually is.
pub(crate) fn usual_kind(path: &Path) -> &'static str {
    let extension = path.extension().unwrap_or_default();
    if extension.eq_ignore_ascii_case("cs") {
        LoadedProject::COMPILED_ITEM
    } else if extension.eq_ignore_ascii_case("resx") {
        RESOURCE_ITEM
    } else {
        OTHER_ITEM
    }
}

#[cfg(test)]
#[path = "../tests/unit/entry_rename.rs"]
mod tests;
