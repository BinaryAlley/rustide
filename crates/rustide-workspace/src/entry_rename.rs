//! The [`EntryRename`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;

use crate::{
    EntryChangeError, LoadedProject, TextInsertions,
    project_entries::{EntriesProblem, NAMING_ATTRIBUTES, SEPARATORS, TIE, entries_of, has_name, names_after_properties, plain, starts_of_ties, tie_elements},
    project_references::{exclusion_below, in_attribute, is_for_msbuild_alone, without_escapes},
    solution_file::resolve_path,
    xml_elements::{XmlElements, list_parts, unescape_xml},
};

/// The type of the items that are resources.
const RESOURCE_ITEM: &str = "EmbeddedResource";

/// The type of the items that a build does nothing with.
const OTHER_ITEM: &str = "None";

/// A new name for a file or a folder, and what it changes in the entries of a project file that name the file or something in the folder (FILEOP-091).
///
/// This is about text alone: neither the disk nor MSBuild is asked. Only the old name is replaced, where it stands, so the rest of each path keeps its
/// separators and its spelling (FILEOP-090, FILEOP-093). A pattern stays as it is, also when it covers the file, but for one that takes something in the folder
/// out of the project: that follows the name of the folder (FILEOP-223). Entries under a condition are changed as any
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
    /// Returns [`EntryChangeError::NotAProject`] when the text is no valid XML, and [`EntryChangeError::Unclear`] when an entry names the file or folder in a
    /// way that only MSBuild can tell.
    pub fn change(&self, project_file: &Path, text: &str) -> Result<Option<String>, EntryChangeError> {
        let elements = XmlElements::of(text);
        elements.check().map_err(|reason| EntryChangeError::NotAProject { path: project_file.to_path_buf(), reason })?;
        let folder = project_file.parent().unwrap_or(project_file);
        let mut edits = TextInsertions::new(text);
        for index in entries_of(&elements) {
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
        Ok(has_name(&elements, |found| self.is_old_name(found)))
    }

    /// Returns the changes of the entry at `index` of `elements` in a project whose folder is `folder`, or `None` when only MSBuild can tell them.
    fn changes_of_entry(&self, elements: &XmlElements<'_>, index: usize, folder: &Path) -> Option<Vec<Edit>> {
        let mut changes = Vec::new();
        for attribute in NAMING_ATTRIBUTES {
            let Some(place) = elements.attribute_place(index, attribute) else { continue };
            changes.extend(self.changes_of_list(elements, (&place, attribute), &[folder])?);
        }
        if self.changes_kinds {
            changes.extend(self.changes_of_kind(elements, index, folder));
        }
        let starts = starts_of_ties(elements, index, folder);
        let starts: Vec<&Path> = starts.iter().map(PathBuf::as_path).collect();
        let tie_places = tie_elements(elements, index).map(|(_, place)| place);
        for place in tie_places.chain(elements.attribute_place(index, TIE)) {
            changes.extend(self.changes_of_list(elements, (&place, TIE), &starts)?);
        }
        Some(changes)
    }

    /// Returns the changes in the list of paths at `place`, which stand in `attribute` and start from one of `starts`, or `None` when only MSBuild can tell
    /// them.
    fn changes_of_list(&self, elements: &XmlElements<'_>, (place, attribute): (&Range<usize>, &str), starts: &[&Path]) -> Option<Vec<Edit>> {
        let is_in_single_quotes = elements.source(0..place.start).ends_with('\'');
        let mut changes = Vec::new();
        let mut part_start = place.start;
        for part in list_parts(elements.source(place.clone())) {
            if let Some(name) = self.name_in(part, attribute, starts).ok()? {
                let written = in_attribute(&self.new_name);
                let written = if is_in_single_quotes { written.replace('\'', "&apos;") } else { written };
                changes.push((part_start + name.start..part_start + name.end, written));
            }
            part_start += part.len() + 1;
        }
        Some(changes)
    }

    /// Returns where the old name stands in `part`, a path as a project file has it in `attribute` that starts from one of `starts`, or `None` when the path
    /// leads elsewhere.
    ///
    /// # Errors
    ///
    /// Returns that only MSBuild can tell where it leads.
    fn name_in(&self, part: &str, attribute: &str, starts: &[&Path]) -> Result<Option<Range<usize>>, OnlyForMsbuild> {
        let value = unescape_xml(part);
        if is_for_msbuild_alone(value.trim()) && exclusion_below(attribute, value.trim()).is_none() {
            let may_be_named = names_after_properties(&value).any(|name| self.is_old_name(&name));
            return if may_be_named { Err(OnlyForMsbuild) } else { Ok(None) };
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
    fn unclear(&self, project_file: &Path) -> EntryChangeError {
        let item = self.old.file_name().unwrap_or_default().to_string_lossy().into_owned();
        EntryChangeError::Unclear { path: project_file.to_path_buf(), item }
    }
}

/// Only MSBuild can tell what a path in a project file names.
#[derive(Debug)]
struct OnlyForMsbuild;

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
