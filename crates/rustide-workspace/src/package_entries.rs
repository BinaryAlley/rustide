//! The [`PackageEntries`] and [`PackageEntryKind`] types.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_host_protocol::PackageIdentity;

use crate::{
    PackageReferencesError, TextInsertions,
    project_references::without_escapes,
    text_insertions::line_start,
    xml_elements::{ChildPlace, XmlElement, XmlElements, list_parts, unescape_xml},
};

/// The name of the elements that hold entries.
const GROUP: &str = "ItemGroup";

/// The name of what tells the version of a reference: an attribute of it or an element in it.
const VERSION: &str = "Version";

/// The name of what replaces a version that is kept for all projects in one place.
const VERSION_OVERRIDE: &str = "VersionOverride";

/// The name of the attribute that makes an element count only sometimes.
const CONDITION: &str = "Condition";

/// The attributes by which an element says which packages it is about.
const NAMING_ATTRIBUTES: [&str; 3] = ["Include", "Update", "Remove"];

/// What the entries of a file are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageEntryKind {
    /// References with a version of their own.
    Reference,
    /// References of a project whose versions are in a central file, so that they have none, or one that overrides it.
    CentralReference,
    /// The versions in a central file.
    CentralVersion,
}

/// The entries of one kind for packages in the text of a file, and how that text changes with them (NUGET-054, NUGET-057).
///
/// Only the simple case is changed: one entry with one version, without a condition. This is about text alone: neither the disk nor MSBuild is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageEntries {
    /// The file.
    path: PathBuf,
    /// Its text.
    text: String,
    /// What the entries are.
    kind: PackageEntryKind,
}

/// One simple entry and where its version is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SimpleEntry {
    /// The index of its element.
    index: usize,
    /// The index of the group that it is in.
    group: usize,
    /// Where its version is, without quotes and white space, or `None` when it stands in the central file.
    version: Option<Range<usize>>,
}

impl PackageEntryKind {
    /// Returns the name of the elements of this kind.
    const fn element_name(self) -> &'static str {
        match self {
            Self::Reference | Self::CentralReference => "PackageReference",
            Self::CentralVersion => "PackageVersion",
        }
    }
}

impl PackageEntries {
    /// Reads `text`, which is that of the file at `path`, for its entries of `kind`.
    ///
    /// # Errors
    ///
    /// Returns [`PackageReferencesError::NotAProject`] when the text is not that of a project file.
    pub(crate) fn parse(path: &Path, text: &str, kind: PackageEntryKind) -> Result<Self, PackageReferencesError> {
        let elements = XmlElements::of(text);
        let is_project = elements.get(0).is_some_and(|root| root.name == "Project");
        let checked = elements.check().and_then(|()| if is_project { Ok(()) } else { Err("it does not begin with a Project element".to_owned()) });
        match checked {
            Ok(()) => Ok(Self { path: path.to_path_buf(), text: text.to_owned(), kind }),
            Err(reason) => Err(PackageReferencesError::NotAProject { path: path.to_path_buf(), reason }),
        }
    }

    /// Returns the entries of a project as references whose versions are in a central file.
    pub(crate) fn into_central(self) -> Self {
        Self { kind: PackageEntryKind::CentralReference, ..self }
    }

    /// Returns the text of the file.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether an entry of the file says something about the package `name`, whichever.
    pub(crate) fn names(&self, name: &str) -> bool {
        !self.naming_elements(&XmlElements::of(&self.text), name).is_empty()
    }

    /// Returns the version in the entry for the package `name`, or `None` when it stands in the central file.
    ///
    /// # Errors
    ///
    /// Returns why the entry is no simple case.
    pub(crate) fn version_of(&self, name: &str) -> Result<Option<String>, PackageReferencesError> {
        let elements = XmlElements::of(&self.text);
        let entry = self.simple_entry(&elements, name)?;
        Ok(entry.version.map(|version| elements.source(version).to_owned()))
    }

    /// Adds an entry for `package`: among the others in the order of their names if they are in it, otherwise after them, and without others in a group
    /// of its own (NUGET-054). A reference gets no version when that stands in the central file.
    ///
    /// # Errors
    ///
    /// Returns that there is one already, or that the package cannot be written.
    pub(crate) fn add(&mut self, package: &PackageIdentity) -> Result<(), PackageReferencesError> {
        self.check_writable(package)?;
        let elements = XmlElements::of(&self.text);
        if !self.naming_elements(&elements, &package.name).is_empty() {
            return Err(PackageReferencesError::AlreadyNamed { path: self.path.clone(), package: package.name.clone() });
        }
        let version = match self.kind {
            PackageEntryKind::Reference | PackageEntryKind::CentralVersion => format!(" {VERSION}=\"{}\"", package.version),
            PackageEntryKind::CentralReference => String::new(),
        };
        let line = format!("<{} Include=\"{}\"{version} />", self.kind.element_name(), package.name);
        let mut edits = TextInsertions::new(&self.text);
        let neighbors = self.last_entries(&elements);
        let names: Vec<String> = neighbors.iter().map(|index| elements.attribute(*index, "Include").unwrap_or_default().to_lowercase()).collect();
        let wanted = package.name.to_lowercase();
        let next = if names.is_sorted() { names.iter().position(|name| *name > wanted).and_then(|position| neighbors.get(position)) } else { None };
        match (next, neighbors.last()) {
            (Some(next), _) => elements.insert_before(&mut edits, *next, &[line]),
            (None, Some(last)) => elements.insert_after(&mut edits, *last, &line),
            (None, None) => self.insert_group(&elements, &mut edits, &line),
        }
        self.text = edits.finish();
        Ok(())
    }

    /// Puts the version of `package` in place of the one in its entry, also of a range, and returns that one.
    ///
    /// # Errors
    ///
    /// Returns why the entry is no simple case, or that the package cannot be written.
    pub(crate) fn set_version(&mut self, package: &PackageIdentity) -> Result<String, PackageReferencesError> {
        self.check_writable(package)?;
        let elements = XmlElements::of(&self.text);
        let Some(place) = self.simple_entry(&elements, &package.name)?.version else {
            return Err(PackageReferencesError::NotSimple { path: self.path.clone(), package: package.name.clone() });
        };
        let former = elements.source(place.clone()).to_owned();
        let mut edits = TextInsertions::new(&self.text);
        edits.replace(place, package.version.clone());
        self.text = edits.finish();
        Ok(former)
    }

    /// Takes the entry for the package `name` out, with its group when that holds nothing else.
    ///
    /// # Errors
    ///
    /// Returns why the entry is no simple case.
    pub(crate) fn remove(&mut self, name: &str) -> Result<(), PackageReferencesError> {
        let elements = XmlElements::of(&self.text);
        let entry = self.simple_entry(&elements, name)?;
        let mut edits = TextInsertions::new(&self.text);
        let group = elements.get(entry.group).filter(|group| self.holds_only(&elements, group, entry.index));
        match group {
            Some(group) => edits.replace(self.lines_of_group(&group.place()), String::new()),
            None => elements.remove(&mut edits, entry.index),
        }
        self.text = edits.finish();
        Ok(())
    }

    /// Checks that the name and the version of `package` can be written into the file, whatever a source has said.
    fn check_writable(&self, package: &PackageIdentity) -> Result<(), PackageReferencesError> {
        let is_name = |character: char| character.is_alphanumeric() || matches!(character, '.' | '-' | '_');
        let is_name = !package.name.is_empty() && package.name.chars().all(is_name);
        if is_name && is_plain_version(&package.version) { Ok(()) } else { Err(PackageReferencesError::Unwritable { path: self.path.clone() }) }
    }

    /// Returns the one entry for the package `name`, if it is a simple case.
    fn simple_entry(&self, elements: &XmlElements<'_>, name: &str) -> Result<SimpleEntry, PackageReferencesError> {
        let (path, package) = (self.path.clone(), name.to_owned());
        let naming = self.naming_elements(elements, name);
        let index = match naming.as_slice() {
            [] => return Err(PackageReferencesError::NotNamed { path, package }),
            [only] => *only,
            [_, _, ..] => return Err(PackageReferencesError::NotSimple { path, package }),
        };
        let Some(group) = group_that_always_counts(elements, index) else { return Err(PackageReferencesError::Conditional { path, package }) };
        let is_alone = elements.attribute(index, "Include").is_some_and(|include| is_same_name(&include, name));
        let is_written = |place: &Range<usize>| !elements.source(place.clone()).contains(['$', '@', '%']);
        let has = |wanted: &str| elements.attribute_place(index, wanted).is_some() || elements.children(index).any(|(_, child)| child.name == wanted);
        // Outside of central versions the one that overrides counts for nothing, and with them the other one is an error.
        let version = match (self.kind, has(VERSION), has(VERSION_OVERRIDE)) {
            (PackageEntryKind::CentralReference, false, false) => Some(None),
            (PackageEntryKind::CentralReference, false, true) => version_place(elements, index, VERSION_OVERRIDE).filter(is_written).map(Some),
            (PackageEntryKind::Reference | PackageEntryKind::CentralVersion, true, false) => {
                version_place(elements, index, VERSION).filter(is_written).map(Some)
            }
            (PackageEntryKind::CentralReference, true, _) | (PackageEntryKind::Reference | PackageEntryKind::CentralVersion, false, _) | (_, true, true) => {
                None
            }
        };
        match version.filter(|_| is_alone) {
            Some(version) => Ok(SimpleEntry { index, group, version }),
            None => Err(PackageReferencesError::NotSimple { path, package }),
        }
    }

    /// Returns the elements of this kind that say something about the package `name`, wherever they are.
    fn naming_elements(&self, elements: &XmlElements<'_>, name: &str) -> Vec<usize> {
        let names = |index: usize| {
            NAMING_ATTRIBUTES
                .iter()
                .filter_map(|attribute| elements.attribute_place(index, attribute))
                .any(|place| list_parts(elements.source(place)).into_iter().any(|part| is_same_name(&unescape_xml(part), name)))
        };
        let is_entry = |element: &XmlElement| element.name.eq_ignore_ascii_case(self.kind.element_name());
        elements.all().filter(|(index, element)| is_entry(element) && names(*index)).map(|(index, _)| index).collect()
    }

    /// Returns the entries of the last group that has some and always counts, in their order.
    fn last_entries(&self, elements: &XmlElements<'_>) -> Vec<usize> {
        let includes = |index: &usize| elements.attribute_place(*index, "Include").is_some();
        let entries: Vec<(usize, usize)> = elements
            .all()
            .filter(|(index, element)| element.name == self.kind.element_name() && includes(index))
            .filter_map(|(index, _)| group_that_always_counts(elements, index).map(|group| (group, index)))
            .collect();
        let last = entries.last().map(|(group, _)| *group);
        entries.into_iter().filter(|(group, _)| Some(*group) == last).map(|(_, index)| index).collect()
    }

    /// Returns whether nothing is in `group` but the element at `index`, no comment either.
    fn holds_only(&self, elements: &XmlElements<'_>, group: &XmlElement, index: usize) -> bool {
        let (Some(place), Some(end_tag)) = (elements.get(index).map(XmlElement::place), &group.end_tag) else { return false };
        let is_blank = |part: Range<usize>| self.text.get(part).is_some_and(|text| text.trim().is_empty());
        is_blank(group.tag.end..place.start) && is_blank(place.end..end_tag.start)
    }

    /// Returns the lines of the group at `place`, with the blank line above them if there is another one below, or the project ends there. When something else
    /// is in these lines, it is the group alone.
    fn lines_of_group(&self, place: &Range<usize>) -> Range<usize> {
        let start = line_start(&self.text, place.start);
        let (above, below) = (self.text.get(..start).unwrap_or_default(), self.text.get(place.end..).unwrap_or_default());
        let Some((rest, next_lines)) = below.split_once('\n') else { return place.clone() };
        if !rest.trim().is_empty() || !self.text.get(start..place.start).unwrap_or_default().trim().is_empty() {
            return place.clone();
        }
        let end = self.text.len().saturating_sub(next_lines.len());
        let blank_line = ["\r\n", "\n"].into_iter().find(|line_break| above.strip_suffix(line_break).is_some_and(|above| above.ends_with('\n')));
        let is_blank_below = next_lines.starts_with(['\r', '\n']) || next_lines.trim_start().starts_with("</");
        let blank_length = blank_line.filter(|_| is_blank_below).map_or(0, str::len);
        start.saturating_sub(blank_length)..end
    }

    /// Puts a new group with `line` after everything else in the project, behind a blank line if the file separates its groups so.
    fn insert_group(&self, elements: &XmlElements<'_>, edits: &mut TextInsertions<'_>, line: &str) {
        let lines = [format!("<{GROUP}>"), format!("{}{line}", elements.step()), format!("</{GROUP}>")];
        let last = elements.children(0).last().map(|(_, child)| child.place());
        let next_line = last.as_ref().and_then(|last| {
            let (rest, next_lines) = self.text.get(last.end..)?.split_once('\n')?;
            rest.trim().is_empty().then(|| self.text.len().saturating_sub(next_lines.len()))
        });
        let indent = last.as_ref().and_then(|last| self.text.get(line_start(&self.text, last.start)..last.start)).filter(|indent| indent.trim().is_empty());
        let Some((last, (next_line, indent))) = last.as_ref().zip(next_line.zip(indent)) else {
            elements.insert_child(edits, 0, ChildPlace::Last, &lines);
            return;
        };
        let (above, below) = (self.text.get(..line_start(&self.text, last.start)).unwrap_or_default(), self.text.get(next_line..).unwrap_or_default());
        let is_after_blank_line = above.ends_with("\n\n") || above.ends_with("\n\r\n");
        let blank = (is_after_blank_line || below.starts_with(['\r', '\n'])).then(String::new);
        let indented: Vec<String> = blank.into_iter().chain(lines.iter().map(|added| format!("{indent}{added}"))).collect();
        edits.add_lines(next_line, &indented);
    }
}

/// Returns whether `written`, as MSBuild reads it, is the package `name`. Names of packages are the same in capitals and small letters.
fn is_same_name(written: &str, name: &str) -> bool {
    without_escapes(written.trim()).to_lowercase() == name.to_lowercase()
}

/// Returns the group that the element at `index` is in, if the element and everything around it counts without a condition.
fn group_that_always_counts(elements: &XmlElements<'_>, index: usize) -> Option<usize> {
    let group = elements.get(index)?.parent?;
    let root = elements.get(group).filter(|element| element.name == GROUP)?.parent?;
    let is_free = [index, group, root].iter().all(|index| elements.attribute_place(*index, CONDITION).is_none());
    (is_free && root == 0).then_some(group)
}

/// Returns where the entry at `index` has the version called `name`, if it is written once and without a condition.
fn version_place(elements: &XmlElements<'_>, index: usize, name: &str) -> Option<Range<usize>> {
    let mut children = elements.children(index).filter(|(_, child)| child.name == name);
    let place = match (elements.attribute_place(index, name), children.next()) {
        (Some(place), None) => place,
        (None, Some((child, element))) if elements.attribute_place(child, CONDITION).is_none() => element.tag.end..element.end_tag.as_ref()?.start,
        (Some(_), Some(_)) | (None, Some(_) | None) => return None,
    };
    let written = elements.source(place.clone());
    let start = place.start.saturating_add(written.len().saturating_sub(written.trim_start().len()));
    let version = written.trim();
    (children.next().is_none() && !version.is_empty() && !version.contains('<')).then(|| start..start.saturating_add(version.len()))
}

/// Returns whether `version` is one version, not a range, a floating one or something else.
pub(crate) fn is_plain_version(version: &str) -> bool {
    let is_part = |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+');
    version.starts_with(|character: char| character.is_ascii_digit()) && version.chars().all(is_part)
}
