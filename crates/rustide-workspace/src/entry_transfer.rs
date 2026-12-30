//! The [`EntryTransfer`] and [`AddedEntry`] types.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_platform::{PathMap, path_after_rename};

use crate::{
    EntryChangeError, TextInsertions,
    project_entries::{ITEM_GROUP, NAMING_ATTRIBUTES, SEPARATORS, TIE, entries_of, plain, tie_elements},
    project_references::{exclusion_below, in_attribute, is_for_msbuild_alone, path_between},
    solution_file::resolve_path,
    xml_elements::{ChildPlace, XmlElements, list_parts, unescape_xml},
};

/// What says where a file that is only linked to stands in the tree, as an attribute or an element in the entry (FILEOP-036).
const LINK: &str = "Link";

/// The attribute that makes something count under a condition alone.
pub(crate) const CONDITION: &str = "Condition";

/// What separates the names of a path in a new entry where the file gives no example (FILEOP-093).
const USUAL_SEPARATOR: &str = "\\";

/// Files and folders that get other paths, links that get another place in the tree and files that are new, and what that changes in the entries of a project
/// file (FILEOP-036, FILEOP-091).
///
/// Like [`EntryRename`](crate::EntryRename) this is about text alone, and everything else stays to the byte (FILEOP-090). An entry that only MSBuild can
/// understand stays as it is, but for what is taken out of a folder that moves: whoever plans the change has to look for such ones before.
#[derive(Debug, Clone, Default)]
pub(crate) struct EntryTransfer {
    /// The new path of each file and folder that moves.
    moves: PathMap<PathBuf>,
    /// The new place in the tree of each file that is only linked to, with `/` between the names.
    links: PathMap<String>,
    /// The files that get an entry.
    added: Vec<AddedEntry>,
}

/// A file that gets an entry of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AddedEntry {
    /// Its path.
    pub(crate) path: PathBuf,
    /// The type of the item.
    pub(crate) kind: String,
    /// The name of the file in the same folder that it is tied to, if there is one.
    pub(crate) tied_to: Option<String>,
    /// Its place in the tree when it is only linked to, with `/` between the names.
    pub(crate) link: Option<String>,
}

impl EntryTransfer {
    /// Creates the change that gives the files and folders of `moves` their second path, puts the links of `links` to other places and adds `added`.
    pub(crate) fn new<'moves>(
        moves: impl IntoIterator<Item = &'moves (PathBuf, PathBuf)>,
        links: impl IntoIterator<Item = (PathBuf, String)>,
        added: Vec<AddedEntry>,
    ) -> Self {
        let mut transfer = Self { added, ..Self::default() };
        for (old, new) in moves {
            transfer.moves.insert(old, new.clone());
        }
        for (path, place) in links {
            transfer.links.insert(&path, place);
        }
        transfer
    }

    /// Returns whether nothing changes, whatever the text is.
    pub(crate) fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.links.is_empty() && self.added.is_empty()
    }

    /// Returns what `text`, that of the project file at `project_file`, is with the change, or `None` when it stays.
    ///
    /// # Errors
    ///
    /// Returns [`EntryChangeError::NotAProject`] when the text is no valid XML, or has no element that a new entry could be in.
    pub(crate) fn change(&self, project_file: &Path, text: &str) -> Result<Option<String>, EntryChangeError> {
        let refused = |reason: String| EntryChangeError::NotAProject { path: project_file.to_path_buf(), reason };
        let elements = XmlElements::of(text);
        elements.check().map_err(refused)?;
        let folder = project_file.parent().unwrap_or(project_file);
        let mut edits = TextInsertions::new(text);
        let separator = usual_separator(&elements);
        for index in entries_of(&elements) {
            for attribute in NAMING_ATTRIBUTES {
                let Some(place) = elements.attribute_place(index, attribute) else { continue };
                self.move_paths(&elements, (&place, attribute, separator), folder, &mut edits);
            }
            // The name alone stays right, since the files that are tied together go to the same folder.
            let ties = tie_elements(&elements, index).map(|(_, place)| place).chain(elements.attribute_place(index, TIE));
            for place in ties.filter(|place| elements.source(place.clone()).contains(SEPARATORS)) {
                self.move_paths(&elements, (&place, TIE, separator), folder, &mut edits);
            }
            if let Some(link) = self.link_of(&elements, index, folder) {
                set_link(&elements, index, &link.replace('/', separator), &mut edits);
            }
        }
        let lines = self.added.iter().map(|entry| Ok((entry.kind.as_str(), entry.line(folder, separator).ok_or_else(|| refused(unwritable(&entry.path)))?)));
        add_entries(&elements, &lines.collect::<Result<Vec<_>, EntryChangeError>>()?, &mut edits).ok_or_else(|| refused("it has no element".to_owned()))?;
        let changed = edits.finish();
        Ok((changed != text).then_some(changed))
    }

    /// Writes the new paths into the list of paths at `place` of `elements`, which stand in `attribute` and start from `folder`. `separator` separates the
    /// names of one that has no example in itself. A pattern that takes something in a folder out of the project follows that folder (FILEOP-223).
    fn move_paths(
        &self,
        elements: &XmlElements<'_>,
        (place, attribute, separator): (&Range<usize>, &str, &str),
        folder: &Path,
        edits: &mut TextInsertions<'_>,
    ) {
        if self.moves.is_empty() {
            return;
        }
        let is_in_single_quotes = elements.source(0..place.start).ends_with('\'');
        let mut part_start = place.start;
        for part in list_parts(elements.source(place.clone())) {
            let (start, written) = (part_start + part.len() - part.trim_start().len(), part.trim());
            part_start += part.len() + 1;
            let written = exclusion_below(attribute, written).map_or(written, |(excluded_folder, _)| excluded_folder);
            if written.is_empty() || is_for_msbuild_alone(unescape_xml(written).trim()) {
                continue;
            }
            let Some(moved) = self.moved(&resolve_path(folder, &plain(written))) else { continue };
            let own_separator = written.chars().find(|character| SEPARATORS.contains(character)).map(String::from);
            let Some(path) = path_between(folder, &moved, own_separator.as_deref().unwrap_or(separator)) else { continue };
            let mut new = in_attribute(&path);
            if is_in_single_quotes {
                new = new.replace('\'', "&apos;");
            }
            // An entry for a folder can end so.
            new.extend(written.chars().last().filter(|last| SEPARATORS.contains(last)));
            edits.replace(start..start + written.len(), new);
        }
    }

    /// Returns the path that what is at `path` gets, because it moves or lies in a folder that does.
    fn moved(&self, path: &Path) -> Option<PathBuf> {
        let (above, new) = path.ancestors().find_map(|above| Some((above, self.moves.get(above)?)))?;
        path_after_rename(path, above, new)
    }

    /// Returns the new place in the tree of the file that the entry at `index` of `elements` links to alone, if it gets one.
    fn link_of(&self, elements: &XmlElements<'_>, index: usize, folder: &Path) -> Option<&String> {
        if self.links.is_empty() {
            return None;
        }
        let include = elements.source(elements.attribute_place(index, "Include")?);
        self.links.get(&resolve_path(folder, &plain(include)))
    }
}

impl AddedEntry {
    /// Returns the entry as it is written in a project whose folder is `folder`, with `separator` between the names of its paths, or `None` when a name cannot
    /// be written.
    fn line(&self, folder: &Path, separator: &str) -> Option<String> {
        let kind = &self.kind;
        let include = in_attribute(&path_between(folder, &self.path, separator)?);
        let link = self.link.as_ref().map(|place| format!(" {LINK}=\"{}\"", in_attribute(&place.replace('/', separator)))).unwrap_or_default();
        Some(match &self.tied_to {
            Some(owner) => format!("<{kind} Include=\"{include}\"{link}><{TIE}>{}</{TIE}></{kind}>", in_attribute(owner)),
            None => format!("<{kind} Include=\"{include}\"{link} />"),
        })
    }
}

/// Returns why the file at `path` gets no entry.
fn unwritable(path: &Path) -> String {
    format!("the name of {} cannot be written into it", path.file_name().unwrap_or_default().to_string_lossy())
}

/// Returns what separates the names of the paths in the entries of `elements`.
pub(crate) fn usual_separator(elements: &XmlElements<'_>) -> &'static str {
    let includes: Vec<&str> = entries_of(elements).filter_map(|index| elements.attribute_place(index, "Include")).map(|place| elements.source(place)).collect();
    let has = |separator: char| includes.iter().any(|include| include.contains(separator));
    if has('/') && !has('\\') { "/" } else { USUAL_SEPARATOR }
}

/// Gives the file of the entry at `index` of `elements` the place `link` in the tree.
fn set_link(elements: &XmlElements<'_>, index: usize, link: &str, edits: &mut TextInsertions<'_>) {
    if let Some(place) = elements.attribute_place(index, LINK) {
        let is_in_single_quotes = elements.source(0..place.start).ends_with('\'');
        let written = in_attribute(link);
        edits.replace(place, if is_in_single_quotes { written.replace('\'', "&apos;") } else { written });
        return;
    }
    let element = elements.children(index).find(|(_, child)| child.name == LINK).map(|(_, child)| child);
    if let Some((element, end_tag)) = element.and_then(|child| Some((child, child.end_tag.as_ref()?))) {
        edits.replace(element.tag.end..end_tag.start, in_attribute(link));
    } else if let Some(include) = elements.attribute_place(index, "Include") {
        // The quote behind the value is one byte.
        let end = include.end + 1;
        edits.replace(end..end, format!(" {LINK}=\"{}\"", in_attribute(link)));
    }
}

/// Puts `lines`, each given with the type of its item, into `elements`: after the last entry of the same type in a group that always counts, or else into the
/// last such group, or else into a new one at the end. Returns `None` when there is no element at all.
fn add_entries(elements: &XmlElements<'_>, lines: &[(&str, String)], edits: &mut TextInsertions<'_>) -> Option<()> {
    let is_free = |index: usize| elements.attribute_place(index, CONDITION).is_none();
    let groups: Vec<usize> =
        elements.all().filter(|(index, element)| element.name == ITEM_GROUP && element.parent == Some(0) && is_free(*index)).map(|(index, _)| index).collect();
    let mut homeless = Vec::new();
    for (kind, line) in lines {
        let mut entries = groups.iter().rev().flat_map(|group| elements.children(*group).filter(|(_, entry)| entry.name == *kind).last());
        match entries.next() {
            Some((neighbor, _)) => elements.insert_after(edits, neighbor, line),
            None => homeless.push(line.clone()),
        }
    }
    if homeless.is_empty() {
        return Some(());
    }
    if let Some(group) = groups.last() {
        elements.insert_child(edits, *group, ChildPlace::Last, &homeless);
        return Some(());
    }
    elements.get(0)?;
    let inner = homeless.into_iter().map(|line| format!("{}{line}", elements.step()));
    let block: Vec<String> = [format!("<{ITEM_GROUP}>")].into_iter().chain(inner).chain([format!("</{ITEM_GROUP}>")]).collect();
    elements.insert_child(edits, 0, ChildPlace::Last, &block);
    Some(())
}

#[cfg(test)]
#[path = "../tests/unit/entry_transfer.rs"]
mod tests;
