//! The [`PackageReferences`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{PackageChange, PackageIdentity};

use crate::{
    PackageReferencesError, TextInsertions,
    project_references::without_escapes,
    text_insertions::line_start,
    xml_elements::{ChildPlace, XmlElement, XmlElements, list_parts, unescape_xml},
};

/// The name of the elements that name a package.
const REFERENCE: &str = "PackageReference";

/// The name of the elements that hold references.
const GROUP: &str = "ItemGroup";

/// The name of what tells the version of a reference: an attribute of it or an element in it.
const VERSION: &str = "Version";

/// The name of what replaces a version that is kept for all projects in one place.
const VERSION_OVERRIDE: &str = "VersionOverride";

/// The name of the attribute that makes an element count only sometimes.
const CONDITION: &str = "Condition";

/// The attributes by which an element says which packages it is about.
const NAMING_ATTRIBUTES: [&str; 3] = ["Include", "Update", "Remove"];

/// The references to packages that stand in the text of a project file itself, and how that text changes with them (NUGET-054, NUGET-057).
///
/// Only the simple case is changed: one reference with one plain version, without a condition. This is about text alone: neither the disk nor MSBuild is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageReferences {
    /// The project file.
    path: PathBuf,
    /// Its text.
    text: String,
}

/// One simple reference and where its version is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SimpleReference {
    /// The index of its element.
    index: usize,
    /// The index of the group that it is in.
    group: usize,
    /// Where its version is, without quotes and white space.
    version: Range<usize>,
}

impl PackageReferences {
    /// Reads `text`, which is that of the project file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`PackageReferencesError::NotAProject`] when the text is not that of a project file.
    pub fn parse(path: &Path, text: &str) -> Result<Self, PackageReferencesError> {
        let elements = XmlElements::of(text);
        let is_project = elements.get(0).is_some_and(|root| root.name == "Project");
        let checked = elements.check().and_then(|()| if is_project { Ok(()) } else { Err("it does not begin with a Project element".to_owned()) });
        match checked {
            Ok(()) => Ok(Self { path: path.to_path_buf(), text: text.to_owned() }),
            Err(reason) => Err(PackageReferencesError::NotAProject { path: path.to_path_buf(), reason }),
        }
    }

    /// Returns the text of the file once each of `changes` is made, in their order. Everything else stays as it is.
    ///
    /// # Errors
    ///
    /// Returns why the first change that is no simple case cannot be made (NUGET-057), as a [`PackageReferencesError`].
    pub fn with_changes(&self, changes: &[PackageChange]) -> Result<String, PackageReferencesError> {
        let mut changed = self.clone();
        for change in changes {
            changed.text = match change {
                PackageChange::Install { package } => changed.with_reference(package)?,
                PackageChange::Update { package } => changed.with_version(package)?,
                PackageChange::Uninstall { package_name } => changed.without_reference(package_name)?,
            };
        }
        Ok(changed.text)
    }

    /// Returns the text with a reference to `package`: among the others in the order of their names if they are in it, otherwise after them, and without
    /// others in a group of its own (NUGET-054).
    fn with_reference(&self, package: &PackageIdentity) -> Result<String, PackageReferencesError> {
        self.check_writable(package)?;
        let elements = XmlElements::of(&self.text);
        if !naming_elements(&elements, &package.name).is_empty() {
            return Err(PackageReferencesError::AlreadyNamed { path: self.path.clone(), package: package.name.clone() });
        }
        let line = format!("<{REFERENCE} Include=\"{}\" {VERSION}=\"{}\" />", package.name, package.version);
        let mut edits = TextInsertions::new(&self.text);
        let neighbors = last_references(&elements);
        let names: Vec<String> = neighbors.iter().map(|index| elements.attribute(*index, "Include").unwrap_or_default().to_lowercase()).collect();
        let wanted = package.name.to_lowercase();
        let next = if names.is_sorted() { names.iter().position(|name| *name > wanted).and_then(|position| neighbors.get(position)) } else { None };
        match (next, neighbors.last()) {
            (Some(next), _) => elements.insert_before(&mut edits, *next, &[line]),
            (None, Some(last)) => elements.insert_after(&mut edits, *last, &line),
            (None, None) => self.insert_group(&elements, &mut edits, &line),
        }
        Ok(edits.finish())
    }

    /// Returns the text with the version of `package` in its reference.
    fn with_version(&self, package: &PackageIdentity) -> Result<String, PackageReferencesError> {
        self.check_writable(package)?;
        let elements = XmlElements::of(&self.text);
        let reference = self.simple_reference(&elements, &package.name)?;
        if !is_plain_version(elements.source(reference.version.clone())) {
            return Err(PackageReferencesError::VersionRange { path: self.path.clone(), package: package.name.clone() });
        }
        let mut edits = TextInsertions::new(&self.text);
        edits.replace(reference.version, package.version.clone());
        Ok(edits.finish())
    }

    /// Returns the text without the reference to the package `name`, and without its group when that holds nothing else.
    fn without_reference(&self, name: &str) -> Result<String, PackageReferencesError> {
        let elements = XmlElements::of(&self.text);
        let reference = self.simple_reference(&elements, name)?;
        let mut edits = TextInsertions::new(&self.text);
        let group = elements.get(reference.group).filter(|group| self.holds_only(&elements, group, reference.index));
        match group {
            Some(group) => edits.replace(self.lines_of_group(&group.place()), String::new()),
            None => elements.remove(&mut edits, reference.index),
        }
        Ok(edits.finish())
    }

    /// Checks that the name and the version of `package` can be written into a project file, whatever a source has said.
    fn check_writable(&self, package: &PackageIdentity) -> Result<(), PackageReferencesError> {
        let is_name = |character: char| character.is_alphanumeric() || matches!(character, '.' | '-' | '_');
        let is_name = !package.name.is_empty() && package.name.chars().all(is_name);
        if is_name && is_plain_version(&package.version) {
            Ok(())
        } else {
            Err(PackageReferencesError::Unwritable { path: self.path.clone() })
        }
    }

    /// Returns the one reference to the package `name`, if it is a simple case.
    fn simple_reference(&self, elements: &XmlElements<'_>, name: &str) -> Result<SimpleReference, PackageReferencesError> {
        let (path, package) = (self.path.clone(), name.to_owned());
        let naming = naming_elements(elements, name);
        let index = match naming.as_slice() {
            [] => return Err(PackageReferencesError::NotNamed { path, package }),
            [only] => *only,
            [_, _, ..] => return Err(PackageReferencesError::NotSimple { path, package }),
        };
        let Some(group) = group_that_always_counts(elements, index) else { return Err(PackageReferencesError::Conditional { path, package }) };
        let is_alone = elements.attribute(index, "Include").is_some_and(|include| is_same_name(&include, name));
        let is_overridden = elements.attribute_place(index, VERSION_OVERRIDE).is_some() || elements.children(index).any(|(_, child)| child.name == VERSION_OVERRIDE);
        match version_place(elements, index).filter(|version| is_alone && !is_overridden && !elements.source(version.clone()).contains(['$', '@', '%'])) {
            Some(version) => Ok(SimpleReference { index, group, version }),
            None => Err(PackageReferencesError::NotSimple { path, package }),
        }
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
        let indented: Vec<String> = blank.into_iter().chain(lines.iter().map(|line| format!("{indent}{line}"))).collect();
        edits.add_lines(next_line, &indented);
    }
}

/// Returns the elements that say something about the package `name`, wherever they are.
fn naming_elements(elements: &XmlElements<'_>, name: &str) -> Vec<usize> {
    let names = |index: usize| {
        NAMING_ATTRIBUTES.iter().filter_map(|attribute| elements.attribute_place(index, attribute)).any(|place| {
            list_parts(elements.source(place)).into_iter().any(|part| is_same_name(&unescape_xml(part), name))
        })
    };
    elements.all().filter(|(index, element)| element.name.eq_ignore_ascii_case(REFERENCE) && names(*index)).map(|(index, _)| index).collect()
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

/// Returns the references of the last group that has some and always counts, in their order.
fn last_references(elements: &XmlElements<'_>) -> Vec<usize> {
    let includes = |index: &usize| elements.attribute_place(*index, "Include").is_some();
    let references: Vec<(usize, usize)> = elements
        .all()
        .filter(|(index, element)| element.name == REFERENCE && includes(index))
        .filter_map(|(index, _)| group_that_always_counts(elements, index).map(|group| (group, index)))
        .collect();
    let last = references.last().map(|(group, _)| *group);
    references.into_iter().filter(|(group, _)| Some(*group) == last).map(|(_, index)| index).collect()
}

/// Returns where the version of the reference at `index` is written, if it is written once and without a condition.
fn version_place(elements: &XmlElements<'_>, index: usize) -> Option<Range<usize>> {
    let mut children = elements.children(index).filter(|(_, child)| child.name == VERSION);
    let place = match (elements.attribute_place(index, VERSION), children.next()) {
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
fn is_plain_version(version: &str) -> bool {
    let is_part = |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+');
    version.starts_with(|character: char| character.is_ascii_digit()) && version.chars().all(is_part)
}

#[cfg(test)]
#[path = "../tests/unit/package_references.rs"]
mod tests;
