//! What Exclude From Project and Include In Project write into a project file (FILEOP-096, FILEOP-220, FILEOP-221). The disk stays as it is.

use std::path::{Path, PathBuf};

use rustide_host_protocol::ProjectItem;
use rustide_platform::{PathSet, is_same_path, path_after_rename};
use rustide_text::EncodingDetection;

use crate::{
    EntryChangeError, EntryRemoval, ItemPlanError, LoadedProject, ProjectFileChange, SolutionSession, TextInsertions, TransferPlan,
    entry_removal::remove_entries,
    entry_rename::usual_kind,
    entry_transfer::{CONDITION, usual_separator},
    loaded_project::FOLDER_ITEM,
    project_entries::{ITEM_GROUP, SEPARATORS, entries_of, plain, read_text},
    project_patterns::ProjectPatterns,
    project_references::{in_attribute, is_for_msbuild_alone, path_between},
    solution_file::resolve_path,
    xml_elements::{ChildPlace, XmlElements, list_parts, unescape_xml},
};

/// The attribute that takes something out of what the project has.
const REMOVE: &str = "Remove";

/// The attribute that takes something in.
const INCLUDE: &str = "Include";

/// The types of the items that an excluded folder is taken out of in any case (FILEOP-220).
const KINDS_OF_FOLDER: [&str; 3] = ["Compile", "EmbeddedResource", "None"];

/// How the pattern for everything in a folder can end.
const EVERYTHING_BELOW: [&str; 3] = ["**/*.*", "**/*", "**"];

/// New entries that stand in one item group, each with the type of its item and its value.
type EntryGroup = Vec<(String, String)>;

/// The project whose entries change.
struct MembershipChange<'session> {
    /// Its file.
    path: &'session Path,
    /// What was evaluated.
    project: &'session LoadedProject,
    /// The text of the file.
    text: String,
}

impl TransferPlan {
    /// Creates the plan that takes `items` out of the project at `project_path`, each a file or a folder of it with whether it is a folder. An entry that
    /// includes one goes, and what a pattern takes gets an entry that takes it out (FILEOP-220). This reads project files, so it belongs on a background
    /// thread, with a clone of the session.
    ///
    /// # Errors
    ///
    /// Returns why the entries cannot change: a file that the project imports names one (FILEOP-092), or the project file cannot be read (FILEOP-097).
    pub fn of_exclusion(
        session: &SolutionSession,
        project_path: &Path,
        items: &[(PathBuf, bool)],
        detection: EncodingDetection,
    ) -> Result<Self, ItemPlanError> {
        let removal = EntryRemoval::of_includes(items.iter().map(|(path, _)| path.clone()));
        let without_includes = ProjectFileChange::of_project_removal(session, project_path, &removal, detection)?;
        let change = MembershipChange::read(session, project_path, detection)?;
        let left = without_includes.map_or_else(|| change.text.clone(), |without| without.after().to_owned());
        let patterns = ProjectPatterns::of(project_path, change.project);
        let is_in_other = |path: &Path| items.iter().any(|(other, is_folder)| *is_folder && other != path && path_after_rename(path, other, other).is_some());
        let mut by_kind: Vec<EntryGroup> = Vec::new();
        let mut of_folders: Vec<EntryGroup> = Vec::new();
        for (path, is_folder) in items.iter().filter(|(path, _)| !is_in_other(path)) {
            if *is_folder {
                of_folders.extend(change.exclusion_of_folder(&patterns, path)?);
            } else if let Some(kind) = patterns.item_type_of(path) {
                let entry = (kind.to_owned(), change.value_of(path, "")?);
                match by_kind.iter_mut().find(|group| group.first().is_some_and(|(known, _)| known == kind)) {
                    Some(group) => group.push(entry),
                    None => by_kind.push(vec![entry]),
                }
            }
        }
        by_kind.extend(of_folders);
        let kept_folders = change.folders_to_keep(&patterns, items);
        let folder_entries = kept_folders.iter().map(|folder| Ok((FOLDER_ITEM.to_owned(), change.value_of(folder, "\\")?)));
        let includes = folder_entries.collect::<Result<EntryGroup, ItemPlanError>>()?;
        let after = change.with_groups(&change.with_groups(&left, REMOVE, &by_kind)?, INCLUDE, &[includes])?;
        let kept = kept_folders.iter().map(|folder| item_at(folder, FOLDER_ITEM)).collect();
        Ok(change.into_plan(after, Some(EntryRemoval::new(items.iter().map(|(path, _)| path.clone()))), kept))
    }

    /// Creates the plan that takes `items` into the project at `project_path`, each a file or a folder below its folder with whether it is a folder. An entry
    /// that takes one out goes, and what no pattern takes even then gets an entry that includes it (FILEOP-221). This reads project files, so it belongs on a
    /// background thread, with a clone of the session.
    ///
    /// # Errors
    ///
    /// Returns that the project file cannot be read (FILEOP-097).
    pub fn of_inclusion(
        session: &SolutionSession,
        project_path: &Path,
        items: &[(PathBuf, bool)],
        detection: EncodingDetection,
    ) -> Result<Self, ItemPlanError> {
        let change = MembershipChange::read(session, project_path, detection)?;
        let folder = change.folder();
        let excluding = |value: &str| items.iter().find(|(path, is_folder)| is_exclusion_of(value, folder, path, *is_folder)).map(|(path, _)| path);
        let (left, taken_back) = without_exclusions(&change.text, excluding);
        // An exclusion that stands in an imported file still holds afterwards.
        let is_gone = |value: &str| excluding(value).is_some_and(|path| taken_back.contains(path));
        let patterns = ProjectPatterns::of_kept(project_path, change.project, |exclusion| !is_gone(exclusion));
        let mut groups: Vec<EntryGroup> = Vec::new();
        let mut included = Vec::new();
        for (path, is_folder) in items {
            let taken_kind = if *is_folder { patterns.take_files_in(path).then_some(FOLDER_ITEM) } else { patterns.item_type_of(path) };
            let kind = taken_kind.unwrap_or_else(|| if *is_folder { FOLDER_ITEM } else { usual_kind(path) });
            let item = item_at(path, kind);
            if taken_kind.is_none() && !change.project.items.iter().any(|known| *known == item) {
                let entry = (kind.to_owned(), change.value_of(path, if *is_folder { "\\" } else { "" })?);
                match groups.iter_mut().find(|group| group.first().is_some_and(|(known, _)| known == kind)) {
                    Some(group) => group.push(entry),
                    None => groups.push(vec![entry]),
                }
            }
            included.push(item);
        }
        let after = change.with_groups(&left, INCLUDE, &groups)?;
        Ok(change.into_plan(after, None, included))
    }
}

impl<'session> MembershipChange<'session> {
    /// Reads the file of the project at `project_path` of `session`.
    ///
    /// # Errors
    ///
    /// Returns that it cannot be read, or that nobody knows what the project has.
    fn read(session: &'session SolutionSession, project_path: &Path, detection: EncodingDetection) -> Result<Self, ItemPlanError> {
        let unreadable = || EntryChangeError::NotAProject { path: project_path.to_path_buf(), reason: "Rustide cannot read its text".to_owned() };
        let found = session.projects_in_order().into_iter().find(|(path, _)| is_same_path(path, project_path));
        let (path, project) = found.and_then(|(path, project)| Some((path, project?))).ok_or_else(unreadable)?;
        let text = read_text(project_path, detection).ok().flatten().ok_or_else(unreadable)?.text;
        XmlElements::of(&text).check().map_err(|reason| EntryChangeError::NotAProject { path: project_path.to_path_buf(), reason })?;
        Ok(Self { path, project, text })
    }

    /// Returns the folder of the project.
    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(self.path)
    }

    /// Returns the error that says `reason`.
    fn refused(&self, reason: String) -> ItemPlanError {
        EntryChangeError::NotAProject { path: self.path.to_path_buf(), reason }.into()
    }

    /// Returns `path` as an entry has it, with `ending` behind it, whose separators become those that the file uses.
    ///
    /// # Errors
    ///
    /// Returns that the name cannot be written.
    fn value_of(&self, path: &Path, ending: &str) -> Result<String, ItemPlanError> {
        let separator = usual_separator(&XmlElements::of(&self.text));
        let written = path_between(self.folder(), path, separator).map(|between| in_attribute(&between));
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        written
            .map(|value| format!("{value}{}", ending.replace('\\', separator)))
            .ok_or_else(|| self.refused(format!("the name of {name} cannot be written into it")))
    }

    /// Returns the entries that take everything in the folder at `path` out of the project, or `None` when `patterns` take nothing in it by themselves.
    ///
    /// # Errors
    ///
    /// Returns that the name cannot be written.
    fn exclusion_of_folder(&self, patterns: &ProjectPatterns, path: &Path) -> Result<Option<EntryGroup>, ItemPlanError> {
        let is_taken_below = |item: &ProjectItem| {
            let own = Path::new(&item.path);
            item.item_type != FOLDER_ITEM && path_after_rename(own, path, path).is_some() && patterns.item_type_of(own).is_some()
        };
        if !patterns.take_files_in(path) && !self.project.items.iter().any(is_taken_below) {
            return Ok(None);
        }
        let value = self.value_of(path, "\\**")?;
        let further = patterns.item_types_in(path).into_iter().filter(|kind| !KINDS_OF_FOLDER.contains(kind));
        Ok(Some(KINDS_OF_FOLDER.into_iter().chain(further).map(|kind| (kind.to_owned(), value.clone())).collect()))
    }

    /// Returns the folders that would go from the tree with the files among `items`, which are excluded: those in which the project takes nothing by itself
    /// and has nothing else by an entry. A project that names each file has no such folders.
    fn folders_to_keep(&self, patterns: &ProjectPatterns, items: &[(PathBuf, bool)]) -> Vec<PathBuf> {
        if self.project.item_patterns.is_empty() {
            return Vec::new();
        }
        let excluded = EntryRemoval::new(items.iter().map(|(path, _)| path.clone()));
        let is_empty = |folder: &Path| {
            let is_below = |item: &&ProjectItem| path_after_rename(Path::new(&item.path), folder, folder).is_some();
            self.project.items.iter().filter(is_below).all(|item| excluded.covers(Path::new(&item.path)))
        };
        let mut folders: Vec<PathBuf> = Vec::new();
        for (path, _) in items.iter().filter(|(path, is_folder)| !is_folder && self.project.has_by_entry(path)) {
            let Some(parent) = path.parent().filter(|parent| !is_same_path(parent, self.folder()) && !excluded.covers(parent)) else { continue };
            if !folders.iter().any(|known| is_same_path(known, parent)) && !patterns.take_files_in(parent) && is_empty(parent) {
                folders.push(parent.to_path_buf());
            }
        }
        folders
    }

    /// Returns `text` with the entries of `groups`, whose paths stand in the attribute `attribute`. Each group joins the last item group that has only such
    /// entries of the same types, or becomes a new one: behind the first property group, but never before something that it has to come after.
    ///
    /// # Errors
    ///
    /// Returns that the text has no element.
    fn with_groups(&self, text: &str, attribute: &str, groups: &[EntryGroup]) -> Result<String, ItemPlanError> {
        let elements = XmlElements::of(text);
        if elements.get(0).is_none() {
            return Err(self.refused("it has no element".to_owned()));
        }
        let mut edits = TextInsertions::new(text);
        let floor = last_before(&elements, attribute);
        for group in groups.iter().filter(|group| !group.is_empty()) {
            let line = |(kind, value): &(String, String)| format!("<{kind} {attribute}=\"{value}\" />");
            if let Some(known) = group_like(&elements, group, attribute, floor) {
                for entry in group {
                    let neighbor = elements.children(known).filter(|(_, child)| child.name == entry.0).last();
                    neighbor.iter().for_each(|(index, _)| elements.insert_after(&mut edits, *index, &line(entry)));
                }
                continue;
            }
            let inner = group.iter().map(|entry| format!("{}{}", elements.step(), line(entry)));
            let block: Vec<String> = [format!("<{ITEM_GROUP}>")].into_iter().chain(inner).chain([format!("</{ITEM_GROUP}>")]).collect();
            let above_floor = floor.and_then(|index| elements.get(index)).and_then(|entry| entry.parent);
            let is_first_properties = |(_, element): &(usize, &crate::XmlElement)| element.name == "PropertyGroup" && element.parent == Some(0);
            match above_floor.or_else(|| elements.all().find(is_first_properties).map(|(index, _)| index)) {
                Some(above) => elements.insert_block_after(&mut edits, above, &block),
                None => elements.insert_child(&mut edits, 0, ChildPlace::First, &block),
            }
        }
        Ok(edits.finish())
    }

    /// Returns the plan that gives the project file the text `after`. Then the project has no entry any more for what `leaving` has, and has `included`.
    fn into_plan(self, after: String, leaving: Option<EntryRemoval>, included: Vec<ProjectItem>) -> TransferPlan {
        let path = self.path.to_path_buf();
        let change = (after != self.text).then(|| ProjectFileChange::new(path.clone(), self.text, after));
        TransferPlan::of_project(path, change, leaving, included)
    }
}

/// Returns `text`, that of a valid project file, without what `excluding` returns an item for in the entries that take something out, and these items. An entry
/// with nothing left goes with its line, and a group that is then empty goes too.
fn without_exclusions<'items>(text: &str, excluding: impl Fn(&str) -> Option<&'items PathBuf>) -> (String, PathSet) {
    let elements = XmlElements::of(text);
    let mut edits = TextInsertions::new(text);
    let mut taken_back = PathSet::default();
    let mut gone = Vec::new();
    for index in entries_of(&elements) {
        let Some(place) = elements.attribute_place(index, REMOVE) else { continue };
        let parts = list_parts(elements.source(place.clone()));
        let (excluded, kept): (Vec<&str>, Vec<&str>) = parts.iter().partition(|part| excluding(&unescape_xml(part)).is_some());
        taken_back.extend(excluded.iter().filter_map(|part| excluding(&unescape_xml(part))).cloned());
        if excluded.is_empty() {
            continue;
        }
        if kept.iter().all(|part| part.trim().is_empty()) {
            gone.push(index);
        } else {
            edits.replace(place, kept.join(";"));
        }
    }
    remove_entries(&elements, text, &mut edits, &gone);
    (edits.finish(), taken_back)
}

/// Returns whether `value`, the path or pattern of an exclusion in a project whose folder is `folder`, takes out exactly the item at `path`: the file, or
/// everything in the folder when it `is_folder`.
fn is_exclusion_of(value: &str, folder: &Path, path: &Path, is_folder: bool) -> bool {
    let value = value.trim().replace('\\', "/");
    let named = if is_folder {
        let base = EVERYTHING_BELOW.iter().find_map(|ending| value.strip_suffix(ending)).unwrap_or_default();
        base.strip_suffix(SEPARATORS[0]).unwrap_or_default().to_owned()
    } else {
        value
    };
    !named.is_empty() && !is_for_msbuild_alone(&named) && is_same_path(&resolve_path(folder, &plain(&named)), path)
}

/// Returns the last entry of `elements` that a new entry with `attribute` has to come after, if there is one: an exclusion after what takes files in by a
/// pattern, and an entry that includes something after the exclusions.
fn last_before(elements: &XmlElements<'_>, attribute: &str) -> Option<usize> {
    let has_pattern = |index: usize| elements.attribute_place(index, INCLUDE).is_some_and(|place| elements.source(place).contains('*'));
    let comes_before = |index: &usize| if attribute == REMOVE { has_pattern(*index) } else { elements.attribute_place(*index, REMOVE).is_some() };
    let is_in_project = |index: &usize| elements.get(*index).and_then(|entry| elements.get(entry.parent?)).is_some_and(|group| group.parent == Some(0));
    entries_of(elements).filter(comes_before).filter(is_in_project).last()
}

/// Returns the last item group of `elements` that always counts, comes after the entry `floor`, and has entries with `attribute` of exactly the types that
/// `entries` have, and nothing else.
fn group_like(elements: &XmlElements<'_>, entries: &EntryGroup, attribute: &str, floor: Option<usize>) -> Option<usize> {
    let is_like = |group: usize| {
        let children: Vec<(usize, &str)> = elements.children(group).map(|(index, child)| (index, child.name.as_str())).collect();
        let has_only_such = children.iter().all(|(index, name)| {
            let is_plain = elements.attribute_place(*index, attribute).is_some() && elements.attribute_place(*index, CONDITION).is_none();
            is_plain && entries.iter().any(|(kind, _)| kind == name)
        });
        has_only_such && entries.iter().all(|(kind, _)| children.iter().any(|(_, name)| name == kind))
    };
    let is_after = |group: usize| floor.is_none_or(|last| elements.children(group).last().is_some_and(|(index, _)| index >= last));
    let groups = elements
        .all()
        .filter(|(index, element)| element.name == ITEM_GROUP && element.parent == Some(0) && elements.attribute_place(*index, CONDITION).is_none());
    groups.map(|(index, _)| index).filter(|group| is_after(*group) && is_like(*group)).last()
}

/// Returns the item of the type `kind` at `path`.
fn item_at(path: &Path, kind: &str) -> ProjectItem {
    ProjectItem { item_type: kind.to_owned(), path: path.to_string_lossy().into_owned(), link: None, dependent_upon: None }
}

#[cfg(test)]
#[path = "../tests/unit/project_membership.rs"]
mod tests;
