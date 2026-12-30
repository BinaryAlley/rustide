//! The [`EntryRemoval`] type.

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_platform::PathSet;

use crate::{
    EntryChangeError, TextInsertions,
    project_entries::{EntriesProblem, NAMING_ATTRIBUTES, TIE, entries_of, has_name, names_after_properties, plain, starts_of_ties, tie_elements},
    project_properties::{holds_nothing_but, remove_with_blank_line},
    project_references::is_for_msbuild_alone,
    solution_file::resolve_path,
    xml_elements::{XmlElements, list_parts, unescape_xml},
};

/// The attribute that takes files out of what the others of its entry name, so that the entry stays without it.
const EXCEPTIONS: &str = "Exclude";

/// Files and folders that go, and what that changes in the entries of a project file that name one of them or something in one of the folders (FILEOP-091).
///
/// Like [`EntryRename`](crate::EntryRename) this is about text alone, and what is not about one of them stays to the byte (FILEOP-090). An entry goes with its
/// line, and a group that is then empty goes too. A list of several files loses those that go. A pattern stays as it is, also when it covers a file.
#[derive(Debug, Clone, Default)]
pub struct EntryRemoval {
    /// The paths of the files and folders.
    items: PathSet,
    /// Their names, by the same in lower case.
    names: HashMap<String, String>,
    /// Which entries go.
    scope: RemovalScope,
}

/// Which entries that name something go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RemovalScope {
    /// All of them, and what ties other files to it.
    #[default]
    Everything,
    /// Only those that include it (FILEOP-220).
    Includes,
}

/// What becomes of an entry.
enum EntryFate {
    /// It goes.
    Goes,
    /// It stays, without what is at these places.
    Stays(Vec<Range<usize>>),
}

/// What of a list of files goes.
struct ListChange {
    /// The parts that go, each with the separator that goes with it.
    gone: Vec<Range<usize>>,
    /// Whether a file is left.
    is_any_left: bool,
}

impl EntryRemoval {
    /// Creates the removal of the files and folders at `paths`, all absolute.
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut removal = Self::default();
        for path in paths {
            let name = name_of(&path);
            removal.names.insert(name.to_lowercase(), name);
            removal.items.extend([path]);
        }
        removal
    }

    /// Creates the removal of the entries alone that include the files and folders at `paths`, all absolute, while these stay on the disk (FILEOP-220). What
    /// else is said about them stays, such as an exclusion by which one is no item of another type.
    pub(crate) fn of_includes(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self { scope: RemovalScope::Includes, ..Self::new(paths) }
    }

    /// Returns whether the file or folder at `path` is one of those that go, or lies in one.
    pub fn covers(&self, path: &Path) -> bool {
        self.item_of(path).is_some()
    }

    /// Returns what `text`, that of the project file at `project_file`, is without the entries, or `None` when nothing in it has to change.
    ///
    /// # Errors
    ///
    /// Returns [`EntryChangeError::NotAProject`] when the text is no valid XML, and [`EntryChangeError::Unclear`] when an entry names one of the files and
    /// folders in a way that only MSBuild can tell.
    pub fn change(&self, project_file: &Path, text: &str) -> Result<Option<String>, EntryChangeError> {
        let elements = XmlElements::of(text);
        elements.check().map_err(|reason| EntryChangeError::NotAProject { path: project_file.to_path_buf(), reason })?;
        let folder = project_file.parent().unwrap_or(project_file);
        let mut edits = TextInsertions::new(text);
        let mut gone = Vec::new();
        for index in entries_of(&elements) {
            match self.fate_of(&elements, index, folder).map_err(|item| EntryChangeError::Unclear { path: project_file.to_path_buf(), item })? {
                EntryFate::Goes => gone.push(index),
                EntryFate::Stays(places) => places.into_iter().for_each(|place| edits.replace(place, String::new())),
            }
        }
        remove_entries(&elements, text, &mut edits, &gone);
        let changed = edits.finish();
        Ok((changed != text).then_some(changed))
    }

    /// Returns whether an entry in `text`, that of a project file or of a file that projects import, has one of the names in a path, wherever that path leads.
    /// When none has, [`Self::change`] changes nothing in the text for any project.
    ///
    /// # Errors
    ///
    /// Returns [`EntriesProblem::NotAProject`] when the text is no valid XML.
    pub(crate) fn is_name_in(&self, text: &str) -> Result<bool, EntriesProblem> {
        let elements = XmlElements::of(text);
        elements.check().map_err(|_| EntriesProblem::NotAProject)?;
        Ok(has_name(&elements, |name| self.names.contains_key(&name.to_lowercase())))
    }

    /// Returns the name of the first of the files and folders that `text`, read for the project file at `project_file`, has an entry for, whether or not only
    /// MSBuild can tell. What is no valid XML has none.
    pub(crate) fn first_named_in(&self, project_file: &Path, text: &str) -> Option<String> {
        let elements = XmlElements::of(text);
        elements.check().ok()?;
        let folder = project_file.parent().unwrap_or(project_file);
        entries_of(&elements).find_map(|index| {
            let own =
                self.attributes().iter().filter_map(|attribute| elements.attribute_place(index, attribute)).map(|place| (place, vec![folder.to_path_buf()]));
            let ties = tie_elements(&elements, index).map(|(_, place)| place).chain(elements.attribute_place(index, TIE));
            let ties = ties.filter(|_| self.scope == RemovalScope::Everything);
            let starts = starts_of_ties(&elements, index, folder);
            own.chain(ties.map(|place| (place, starts.clone()))).find_map(|(place, from)| {
                let parts = list_parts(elements.source(place));
                parts.into_iter().find_map(|part| self.item_named_by(part, &from).map_or_else(Some, |named| named))
            })
        })
    }

    /// Returns the paths that the entries in `text`, that of the project file at `project_file`, give files that go, as far as they are written plainly.
    pub(crate) fn paths_named_in(&self, project_file: &Path, text: &str) -> PathSet {
        let elements = XmlElements::of(text);
        let folder = project_file.parent().unwrap_or(project_file);
        let includes = entries_of(&elements).filter_map(|index| elements.attribute_place(index, "Include"));
        let written = includes.flat_map(|place| list_parts(elements.source(place))).filter(|part| !is_for_msbuild_alone(unescape_xml(part).trim()));
        written.map(|part| resolve_path(folder, &plain(part))).filter(|path| self.covers(path)).collect()
    }

    /// Returns the name of the file or folder that goes and that `path` is or lies in.
    pub(crate) fn item_of(&self, path: &Path) -> Option<String> {
        path.ancestors().find(|above| self.items.contains(above)).map(name_of)
    }

    /// Returns the attributes whose paths are looked at.
    const fn attributes(&self) -> &'static [&'static str] {
        match self.scope {
            RemovalScope::Everything => &NAMING_ATTRIBUTES,
            RemovalScope::Includes => &["Include"],
        }
    }

    /// Returns what becomes of the entry at `index` of `elements` in a project whose folder is `folder`.
    ///
    /// # Errors
    ///
    /// Returns the name of the item that it names in a way that only MSBuild can tell.
    fn fate_of(&self, elements: &XmlElements<'_>, index: usize, folder: &Path) -> Result<EntryFate, String> {
        let mut places = Vec::new();
        for attribute in self.attributes().iter().copied() {
            let Some(place) = elements.attribute_place(index, attribute) else { continue };
            let list = self.change_of_list(elements, &place, &[folder.to_path_buf()])?;
            if list.gone.is_empty() || list.is_any_left {
                places.extend(list.gone);
            } else if attribute == EXCEPTIONS {
                places.push(whole_attribute(elements, index, attribute, &place));
            } else {
                return Ok(EntryFate::Goes);
            }
        }
        if self.scope == RemovalScope::Includes {
            return Ok(EntryFate::Stays(places));
        }
        let starts = starts_of_ties(elements, index, folder);
        for (tie, place) in tie_elements(elements, index) {
            if !self.change_of_list(elements, &place, &starts)?.gone.is_empty() {
                places.extend(elements.place_with_line(tie));
            }
        }
        if let Some(place) = elements.attribute_place(index, TIE)
            && !self.change_of_list(elements, &place, &starts)?.gone.is_empty()
        {
            places.push(whole_attribute(elements, index, TIE, &place));
        }
        Ok(EntryFate::Stays(places))
    }

    /// Returns what goes of the list of paths at `place`, which start from one of `starts`.
    ///
    /// # Errors
    ///
    /// Returns the name of the item that it names in a way that only MSBuild can tell.
    fn change_of_list(&self, elements: &XmlElements<'_>, place: &Range<usize>, starts: &[PathBuf]) -> Result<ListChange, String> {
        let mut gone = Vec::new();
        let mut start = place.start;
        // Where the last file that stays ends. What goes behind it takes the separator before it along.
        let mut kept_end = None;
        for part in list_parts(elements.source(place.clone())) {
            let end = start + part.len();
            if self.item_named_by(part, starts)?.is_some() {
                gone.push(start..place.end.min(end + 1));
            } else if !part.trim().is_empty() {
                kept_end = Some(end);
            }
            start = end + 1;
        }
        if let Some(kept_end) = kept_end
            && gone.last().is_some_and(|last| last.start > kept_end)
        {
            gone.retain(|part| part.start < kept_end);
            gone.push(kept_end..place.end);
        }
        Ok(ListChange { gone, is_any_left: kept_end.is_some() })
    }

    /// Returns the name of the item that `part`, a path as a project file has it that starts from one of `starts`, leads to or into, or `None` when it leads
    /// elsewhere.
    ///
    /// # Errors
    ///
    /// Returns the name of the item that it seems to name when only MSBuild can tell.
    fn item_named_by(&self, part: &str, starts: &[PathBuf]) -> Result<Option<String>, String> {
        let value = unescape_xml(part);
        if is_for_msbuild_alone(value.trim()) {
            return names_after_properties(&value).find_map(|name| self.names.get(&name.to_lowercase())).map_or(Ok(None), |name| Err(name.clone()));
        }
        let written = plain(part);
        if written.is_empty() {
            return Ok(None);
        }
        Ok(starts.iter().find_map(|start| self.item_of(&resolve_path(start, &written))))
    }
}

/// Takes the entries `gone` of `elements`, whose text is `text`, out with their lines, and each group that has nothing else.
pub(crate) fn remove_entries(elements: &XmlElements<'_>, text: &str, edits: &mut TextInsertions<'_>, gone: &[usize]) {
    let group_of = |entry: usize| elements.get(entry).and_then(|element| element.parent);
    for entries in gone.chunk_by(|one, next| group_of(*one) == group_of(*next)) {
        let emptied = entries.first().and_then(|entry| group_of(*entry)).filter(|group| holds_nothing_but(elements, *group, entries));
        match emptied {
            Some(group) => remove_with_blank_line(elements, text, edits, group),
            None => entries.iter().for_each(|entry| elements.remove(edits, *entry)),
        }
    }
}

/// Returns where the attribute `name` of the element at `index` is, whose value is at `value`, with the white space before it.
fn whole_attribute(elements: &XmlElements<'_>, index: usize, name: &str, value: &Range<usize>) -> Range<usize> {
    let tag_start = elements.get(index).map_or(value.start, |element| element.tag.start);
    let before = elements.source(tag_start..value.start);
    let start = before.rfind(name).and_then(|position| before.get(..position)).map_or(value.start, |kept| tag_start + kept.trim_end().len());
    start..value.end + 1
}

/// Returns the last name in `path`.
fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/entry_removal.rs"]
mod tests;
