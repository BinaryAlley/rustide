//! The [`ProjectEntries`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;
use rustide_text::EncodingDetection;

use crate::{
    TextFile, TextFileError,
    project_references::{is_for_msbuild_alone, without_escapes},
    solution_file::resolve_path,
    xml_elements::{XmlElements, list_parts, unescape_xml},
};

/// The element whose children are entries.
pub(crate) const ITEM_GROUP: &str = "ItemGroup";

/// The attributes of an entry that name files.
pub(crate) const NAMING_ATTRIBUTES: [&str; 4] = ["Include", "Exclude", "Update", "Remove"];

/// What ties the file of an entry to another file, as an attribute or an element in the entry (FILEOP-091).
pub(crate) const TIE: &str = "DependentUpon";

/// What separates the names of a path in a project file, on every system.
pub(crate) const SEPARATORS: [char; 2] = ['/', '\\'];

/// The entries of one project file, or of a file that projects import, that can be about a file with a certain name (FILEOP-091).
///
/// This is about text alone: MSBuild is not asked. An entry that only MSBuild can tell the folder of counts for every file with the name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ProjectEntries(Vec<NamingEntry>);

/// Why the entries of a file are not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntriesProblem {
    /// Something is there that cannot be read.
    Unreadable,
    /// What is there is no project file, so that no project can import it.
    NotAProject,
}

/// What one entry says about a file with the name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamingEntry {
    /// It names the file at this path, as it is written: from the folder of the project.
    At(String),
    /// It is tied to the file at `path`, which starts from the folder of the entry's own file `owner` or from that of the project.
    TiedTo {
        /// The path.
        path: String,
        /// The file of the entry.
        owner: String,
    },
    /// It can name the file in any folder.
    Anywhere,
}

impl ProjectEntries {
    /// Reads the entries that can be about a file called `name` from the file at `path`. One that is not there has none. This reads the disk, so it belongs on
    /// a background thread.
    ///
    /// # Errors
    ///
    /// Returns why they are not known.
    pub(crate) fn read(path: &Path, name: &str) -> Result<Self, EntriesProblem> {
        read_text(path, EncodingDetection::default())?.map_or_else(|| Ok(Self::default()), |file| Self::parse(&file.text, name))
    }

    /// Reads the entries that can be about a file called `name` from `text`.
    ///
    /// # Errors
    ///
    /// Returns [`EntriesProblem::NotAProject`] when the text has the name and is no valid XML.
    pub(crate) fn parse(text: &str, name: &str) -> Result<Self, EntriesProblem> {
        let name = name.to_lowercase();
        // Most files do not have the name at all, and a large solution has many. Characters that are written by their numbers can hide it.
        if !text.contains(['%', '&']) && !text.to_lowercase().contains(&name) {
            return Ok(Self::default());
        }
        let elements = XmlElements::of(text);
        elements.check().map_err(|_| EntriesProblem::NotAProject)?;
        Ok(Self(entries_of(&elements).flat_map(|index| naming_entries(&elements, index, &name)).collect()))
    }

    /// Returns whether one of the entries names the file at `path`, or is tied to it, in a project whose folder is `folder`.
    pub(crate) fn name(&self, folder: &Path, path: &Path) -> bool {
        self.0.iter().any(|entry| match entry {
            NamingEntry::Anywhere => true,
            NamingEntry::At(written) => is_same_path(&resolve_path(folder, written), path),
            NamingEntry::TiedTo { path: written, owner } => {
                let owner_path = resolve_path(folder, owner);
                let starts = [owner_path.parent(), Some(folder)];
                starts.into_iter().flatten().any(|start| is_same_path(&resolve_path(start, written), path))
            }
        })
    }
}

/// Reads the project file, or the file that projects import, at `path`, whose encoding is found as `detection` says. It is `None` when nothing is there. This
/// reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns why its text is not known.
pub(crate) fn read_text(path: &Path, detection: EncodingDetection) -> Result<Option<TextFile>, EntriesProblem> {
    match TextFile::read_as(path, detection) {
        Ok(file) => Ok(Some(file)),
        Err(TextFileError::NotText { .. }) => Err(EntriesProblem::NotAProject),
        Err(error) => {
            let is_nothing = path.is_dir() || path.try_exists().is_ok_and(|is_there| !is_there);
            if is_nothing {
                return Ok(None);
            }
            tracing::warn!(%error, "a project file cannot be read, so it counts as naming a file");
            Err(EntriesProblem::Unreadable)
        }
    }
}

/// Returns the indices of the entries in `elements`, in their order.
pub(crate) fn entries_of(elements: &XmlElements<'_>) -> impl Iterator<Item = usize> {
    let is_entry = |parent: Option<usize>| parent.and_then(|index| elements.get(index)).is_some_and(|group| group.name == ITEM_GROUP);
    elements.all().filter(move |(_, element)| is_entry(element.parent)).map(|(index, _)| index)
}

/// Returns the elements in the entry at `index` of `elements` that tie its file to others, each with its index and where these are named.
pub(crate) fn tie_elements(elements: &XmlElements<'_>, index: usize) -> impl Iterator<Item = (usize, Range<usize>)> {
    let ties = elements.children(index).filter(|(_, child)| child.name == TIE);
    ties.filter_map(|(tie, child)| Some((tie, child.tag.end..child.end_tag.as_ref()?.start)))
}

/// Returns the folders that the path of a tie in the entry at `index` of `elements` can start from: those of the files of the entry, then `folder`, that of
/// the project.
pub(crate) fn starts_of_ties(elements: &XmlElements<'_>, index: usize, folder: &Path) -> Vec<PathBuf> {
    let owners = ["Include", "Update"].into_iter().filter_map(|attribute| elements.attribute_place(index, attribute));
    let owner_paths = owners.flat_map(|place| list_parts(elements.source(place))).map(|owner| resolve_path(folder, &plain(owner)));
    let mut starts: Vec<PathBuf> = owner_paths.filter_map(|path| path.parent().map(Path::to_path_buf)).collect();
    starts.push(folder.to_path_buf());
    starts
}

/// Returns the path or name `written` in a project file as it is meant.
pub(crate) fn plain(written: &str) -> String {
    without_escapes(unescape_xml(written).trim())
}

/// Returns the names behind the properties in `value`, a path with something in it that only MSBuild can tell. A pattern names nothing by itself.
pub(crate) fn names_after_properties(value: &str) -> impl Iterator<Item = String> {
    let after_properties = if value.contains(['*', '?']) { "" } else { value.rsplit(')').next().unwrap_or_default() };
    after_properties.split(SEPARATORS).map(|name| without_escapes(name.trim()))
}

/// Returns whether `is_wanted` takes a name in one of the paths that the entries of `elements` have, wherever these lead.
pub(crate) fn has_name(elements: &XmlElements<'_>, is_wanted: impl Fn(&str) -> bool) -> bool {
    let has_in = |place: Range<usize>| {
        let mut parts = list_parts(elements.source(place)).into_iter();
        // What follows a property can be a name too.
        parts.any(|part| plain(part).split([SEPARATORS[0], SEPARATORS[1], ')']).any(|written| is_wanted(written.trim())))
    };
    entries_of(elements).any(|index| {
        let attributes = NAMING_ATTRIBUTES.iter().chain([&TIE]).filter_map(|attribute| elements.attribute_place(index, attribute));
        attributes.chain(tie_elements(elements, index).map(|(_, place)| place)).any(has_in)
    })
}

/// Returns what the entry at `index` of `elements` says about a file called `name`, which is in lower case.
fn naming_entries(elements: &XmlElements<'_>, index: usize, name: &str) -> Vec<NamingEntry> {
    let values = |attribute: &str| elements.attribute_place(index, attribute).map_or("", |place| elements.source(place));
    let named = NAMING_ATTRIBUTES.iter().flat_map(|attribute| parts_with_name(values(attribute), name));
    let mut entries: Vec<NamingEntry> = named.map(|path| path.map_or(NamingEntry::Anywhere, NamingEntry::At)).collect();
    let written_ties = tie_elements(elements, index).map(|(_, place)| elements.source(place));
    for tie in written_ties.chain([values(TIE)]).flat_map(|written| parts_with_name(written, name)) {
        let owners = ["Include", "Update"].into_iter().flat_map(|attribute| list_parts(values(attribute)));
        match tie {
            Some(path) => entries.extend(owners.map(|owner| NamingEntry::TiedTo { path: path.clone(), owner: without_escapes(unescape_xml(owner).trim()) })),
            None => entries.push(NamingEntry::Anywhere),
        }
    }
    entries
}

/// Returns the paths in the list `written` whose last part is `name`, which is in lower case, each as `None` when only MSBuild can tell its folder.
fn parts_with_name(written: &str, name: &str) -> Vec<Option<String>> {
    let path_with_name = |part: &str| {
        let value = unescape_xml(part).trim().to_owned();
        let is_unclear = is_for_msbuild_alone(&value);
        let last = value.rsplit(['/', '\\']).next().unwrap_or_default();
        // A property can end with a separator, as the one with the folder of an imported file does.
        let last = if is_unclear { last.rsplit(')').next().unwrap_or_default() } else { last };
        (without_escapes(last).to_lowercase() == name).then(|| (!is_unclear).then(|| without_escapes(&value)))
    };
    list_parts(written).into_iter().filter_map(path_with_name).collect()
}

#[cfg(test)]
#[path = "../tests/unit/project_entries.rs"]
mod tests;
