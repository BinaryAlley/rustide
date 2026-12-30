//! The [`ProjectReferences`] type.

use std::{
    iter,
    ops::Range,
    path::{Component, Path, PathBuf},
};

use quick_xml::escape::unescape;
use rustide_platform::{is_same_path, part_key};
use rustide_text::LineEnding;

use crate::{
    ProjectReferencesError, TextInsertions,
    project_layout::{ProjectLayout, ReferenceEntry},
    solution_file::{file_stem_text, resolve_path},
    xml_elements::list_parts,
};

/// How far an element is indented from the one around it where the file gives no example.
const USUAL_INDENTATION: &str = "  ";

/// The references to other projects that stand in the text of a project file itself (REFS-012), and how that text changes with them (REFS-007).
///
/// This is about text alone: neither the disk nor MSBuild is asked. A reference that comes from an imported file is not in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectReferences {
    /// The project file.
    path: PathBuf,
    /// Its text.
    text: String,
    /// Where the references are in it.
    layout: ProjectLayout,
}

/// What one part of an entry's `Include` names.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamedProject {
    /// Nothing.
    None,
    /// The project file at this path.
    At(PathBuf),
    /// Something that only MSBuild can tell.
    Unclear,
}

impl ProjectReferences {
    /// Reads the references from `text`, which is that of the project file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectReferencesError::NotAProject`] when the text is not that of a project file.
    pub fn parse(path: &Path, text: &str) -> Result<Self, ProjectReferencesError> {
        match ProjectLayout::of(text) {
            Ok(layout) => Ok(Self { path: path.to_path_buf(), text: text.to_owned(), layout }),
            Err(reason) => Err(ProjectReferencesError::NotAProject { path: path.to_path_buf(), reason }),
        }
    }

    /// Returns whether an entry names the project file at `project`, with a condition or without one.
    pub fn names(&self, project: &Path) -> bool {
        self.named().any(|named| matches!(named, NamedProject::At(path) if is_same_path(&path, project)))
    }

    /// Checks that `project` can be taken out of the file, because an entry names it.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectReferencesError::Unclear`] when an entry may name it in a way that only MSBuild can tell, and otherwise
    /// [`ProjectReferencesError::NamedElsewhere`].
    pub fn check_can_remove(&self, project: &Path) -> Result<(), ProjectReferencesError> {
        if self.names(project) {
            return Ok(());
        }
        let (path, project) = (self.path.clone(), file_stem_text(project));
        if self.named().any(|named| named == NamedProject::Unclear) {
            Err(ProjectReferencesError::Unclear { path, project })
        } else {
            Err(ProjectReferencesError::NamedElsewhere { path, project })
        }
    }

    /// Returns the text of the file once it names the projects `added` too and those of `removed` no more. Everything else stays as it is, and what is named
    /// already is not named again.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check_can_remove`] returns for the first of `removed` that cannot be taken out, and [`ProjectReferencesError::PathNotText`] when
    /// the path of an added project cannot be written.
    pub fn with_change(&self, added: &[PathBuf], removed: &[PathBuf]) -> Result<String, ProjectReferencesError> {
        removed.iter().try_for_each(|project| self.check_can_remove(project))?;
        let new = added.iter().filter(|project| !self.names(project));
        let mut includes = new.map(|project| self.include_of(project)).collect::<Result<Vec<String>, ProjectReferencesError>>()?;
        includes.sort();
        includes.dedup();
        let text = if includes.is_empty() { self.text.clone() } else { self.with_entries(&includes) };
        if removed.is_empty() { Ok(text) } else { Self::parse(&self.path, &text).map(|added_to| added_to.without(removed)) }
    }

    /// Returns what the entries name, one after another.
    fn named(&self) -> impl Iterator<Item = NamedProject> {
        self.entries().flat_map(|entry| self.parts(entry)).map(|part| self.project_named_by(part))
    }

    /// Returns every entry.
    fn entries(&self) -> impl Iterator<Item = &ReferenceEntry> {
        self.layout.groups.iter().flat_map(|group| &group.entries)
    }

    /// Returns the text at `place`.
    fn text_at(&self, place: Range<usize>) -> &str {
        self.text.get(place).unwrap_or_default()
    }

    /// Returns the parts of the `Include` of `entry`, as they are written.
    fn parts(&self, entry: &ReferenceEntry) -> Vec<&str> {
        list_parts(self.text_at(entry.include.clone()))
    }

    /// Returns what `part` of an entry names.
    fn project_named_by(&self, part: &str) -> NamedProject {
        let Ok(value) = unescape(part) else { return NamedProject::Unclear };
        let value = value.trim();
        if is_for_msbuild_alone(value) {
            NamedProject::Unclear
        } else if value.is_empty() {
            NamedProject::None
        } else {
            NamedProject::At(resolve_path(self.folder(), &without_escapes(value)))
        }
    }

    /// Returns the folder that paths in the file start from.
    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new(""))
    }

    /// Returns the `Include` that names `project`: its path from the project's folder, written with the separators of the other entries (FILEOP-093).
    fn include_of(&self, project: &Path) -> Result<String, ProjectReferencesError> {
        let written: Vec<&str> = self.entries().map(|entry| self.text_at(entry.include.clone())).collect();
        let has = |separator: char| written.iter().any(|include| include.contains(separator));
        let separator = if has('/') && !has('\\') { "/" } else { "\\" };
        let path = path_between(self.folder(), project, separator);
        path.map(|path| in_attribute(&path)).ok_or_else(|| ProjectReferencesError::PathNotText { project: file_stem_text(project) })
    }

    /// Returns the text with an entry for each of `includes`: after the others in the last group that always counts, or in a new group at the end.
    fn with_entries(&self, includes: &[String]) -> String {
        let elements = includes.iter().map(|include| format!("<ProjectReference Include=\"{include}\" />"));
        let group = self.layout.groups.iter().rev().find(|group| group.is_unconditional);
        let Some(last) = group.and_then(|group| group.entries.last()) else { return self.with_group(&elements.collect::<Vec<String>>()) };
        let (line_break, indentation) = self.start_of_line(last.place.start).unwrap_or_default();
        let new: Vec<String> = elements.map(|element| format!("{line_break}{indentation}{element}")).collect();
        // A comment behind the last entry belongs to it.
        let rest = self.text_at(last.place.end..self.end_of_line(last.place.end));
        let is_comment = rest.trim().strip_prefix("<!--").and_then(|comment| comment.find("-->").map(|end| end + 3 == comment.len())).unwrap_or_default();
        let position = if is_comment { last.place.end + rest.len() } else { last.place.end };
        self.with_edits(vec![(position..position, new.concat())])
    }

    /// Returns the text with a new group of `elements` after everything else in the project, laid out as its neighbors are.
    fn with_group(&self, elements: &[String]) -> String {
        let Some(last) = self.layout.children.last() else { return self.with_first_group(elements) };
        let Some((line_break, indentation)) = self.start_of_line(last.start) else {
            return self.with_edits(vec![(last.end..last.end, format!("<ItemGroup>{}</ItemGroup>", elements.concat()))]);
        };
        let inner = self.layout.first_grandchild.and_then(|start| self.start_of_line(start)).map_or("", |(_, inner)| inner);
        let step = inner.strip_prefix(indentation).filter(|step| !step.is_empty());
        let step = step.unwrap_or(if indentation.is_empty() { USUAL_INDENTATION } else { indentation });
        let group = group_text(elements, line_break, indentation, step);
        let blank_line = if self.has_blank_lines() { line_break } else { "" };
        self.with_edits(vec![(last.end..last.end, format!("{blank_line}{group}"))])
    }

    /// Returns the text with a group of `elements` as the only thing in the project.
    fn with_first_group(&self, elements: &[String]) -> String {
        let line_break = LineEnding::detect(&self.text).unwrap_or_else(LineEnding::of_system).as_str();
        let group = group_text(elements, line_break, USUAL_INDENTATION, USUAL_INDENTATION);
        let root = self.layout.root.clone();
        let edit = match self.layout.root_content.clone() {
            Some(content) if self.text_at(content.clone()).contains(['\n', '\r']) => (content.start..content.start, group),
            Some(content) => (content, format!("{group}{line_break}")),
            None => {
                let tag = self.text_at(root.clone());
                let kept = tag.strip_suffix("/>").unwrap_or(tag).trim_end().len();
                (root.start + kept..root.end, format!(">{group}{line_break}</Project>"))
            }
        };
        self.with_edits(vec![edit])
    }

    /// Returns the text without the entries that name one of `projects`, and without the groups that hold nothing after that (FILEOP-091).
    fn without(&self, projects: &[PathBuf]) -> String {
        let goes = |part: &&str| matches!(self.project_named_by(part), NamedProject::At(path) if projects.iter().any(|project| is_same_path(&path, project)));
        let mut edits = Vec::new();
        for group in &self.layout.groups {
            let mut left_count = group.entries.len();
            let mut group_edits = Vec::new();
            for entry in &group.entries {
                let parts = self.parts(entry);
                let kept: Vec<&str> = parts.iter().filter(|part| !goes(part)).copied().collect();
                if kept.len() == parts.len() {
                    continue;
                }
                if kept.iter().all(|part| part.trim().is_empty()) {
                    left_count -= 1;
                    group_edits.push((self.whole_line(&entry.place), String::new()));
                } else {
                    group_edits.push((entry.include.clone(), kept.join(";").trim().to_owned()));
                }
            }
            if left_count == 0 && !group.holds_more {
                edits.push((self.with_blank_line(self.whole_line(&group.place)), String::new()));
            } else {
                edits.extend(group_edits);
            }
        }
        self.with_edits(edits)
    }

    /// Returns the text with each of `edits` made: a place, and what stands there afterwards. One that overlaps an earlier one is left out.
    fn with_edits(&self, edits: Vec<(Range<usize>, String)>) -> String {
        let mut changes = TextInsertions::new(&self.text);
        for (place, new_text) in edits {
            changes.replace(place, new_text);
        }
        changes.finish()
    }

    /// Returns the line break and the spaces before `position`, or `None` when something else stands before it in its line, or no line does.
    fn start_of_line(&self, position: usize) -> Option<(&str, &str)> {
        let before = self.text_at(0..position);
        let line_start = before.trim_end_matches([' ', '\t']).len();
        let above = before.get(..line_start)?;
        let line_break = ["\r\n", "\n", "\r"].into_iter().find(|line_break| above.ends_with(line_break))?;
        Some((line_break, before.get(line_start..)?))
    }

    /// Returns where the line of `position` ends, before its line break.
    fn end_of_line(&self, position: usize) -> usize {
        let rest = self.text_at(position..self.text.len());
        position + rest.find(['\n', '\r']).unwrap_or(rest.len())
    }

    /// Returns `place` with the spaces around it and the line break before it, if nothing else is in its lines.
    fn whole_line(&self, place: &Range<usize>) -> Range<usize> {
        let line_end = self.end_of_line(place.end);
        match self.start_of_line(place.start) {
            Some((line_break, indentation)) if self.text_at(place.end..line_end).trim().is_empty() => {
                place.start - indentation.len() - line_break.len()..line_end
            }
            Some(_) | None => place.clone(),
        }
    }

    /// Returns `lines`, which begin with a line break, with the blank line above them if there is another one below, or the project ends there.
    fn with_blank_line(&self, lines: Range<usize>) -> Range<usize> {
        let Some((line_break, spaces)) = self.start_of_line(lines.start) else { return lines };
        let below = self.text_at(lines.end..self.text.len());
        let next_line = below.trim_start_matches(['\n', '\r']);
        let is_blank_below = below.len() - next_line.len() > line_break.len() || next_line.starts_with("</");
        if is_blank_below { lines.start - spaces.len() - line_break.len()..lines.end } else { lines }
    }

    /// Returns whether a blank line separates what stands in the project.
    fn has_blank_lines(&self) -> bool {
        let is_after_blank_line = |position: usize| {
            self.start_of_line(position).is_some_and(|(line_break, indentation)| self.start_of_line(position - indentation.len() - line_break.len()).is_some())
        };
        match self.layout.children.as_slice() {
            [only] => is_after_blank_line(only.start) || self.layout.root_content.as_ref().is_some_and(|content| is_after_blank_line(content.end)),
            children => children.iter().skip(1).any(|child| is_after_blank_line(child.start)),
        }
    }
}

/// Returns a group of `elements`, each part on a line of its own after `line_break`, the group itself behind `indentation` and its elements one `step` further.
fn group_text(elements: &[String], line_break: &str, indentation: &str, step: &str) -> String {
    let lines: Vec<String> = elements.iter().map(|element| format!("{line_break}{indentation}{step}{element}")).collect();
    format!("{line_break}{indentation}<ItemGroup>{}{line_break}{indentation}</ItemGroup>", lines.concat())
}

/// Returns the path that leads from the folder `folder` to the file `path`, with `separator` between its names, or the whole path when they are on different
/// drives. It is `None` when a name cannot be written.
pub(crate) fn path_between(folder: &Path, path: &Path, separator: &str) -> Option<String> {
    let (from, to): (Vec<Component<'_>>, Vec<Component<'_>>) = (folder.components().collect(), path.components().collect());
    let common_count = iter::zip(&from, &to).take_while(|(first, second)| part_key(**first) == part_key(**second)).count();
    if common_count == 0 {
        return path.to_str().map(str::to_owned);
    }
    let up = iter::repeat_n(Some(".."), from.len() - common_count);
    let down = to.iter().skip(common_count).map(|part| part.as_os_str().to_str().filter(|name| !name.contains('\\')));
    up.chain(down).collect::<Option<Vec<&str>>>().map(|names| names.join(separator))
}

/// Returns `path` as it stands in an attribute between quotes, with what MSBuild or XML would take for something else written by its number or name.
pub(crate) fn in_attribute(path: &str) -> String {
    let for_msbuild = [("%", "%25"), (";", "%3B"), ("$(", "%24("), ("@(", "%40("), ("*", "%2A"), ("?", "%3F")];
    let for_xml = [("&", "&amp;"), ("<", "&lt;"), ("\"", "&quot;")];
    for_msbuild.iter().chain(&for_xml).fold(path.to_owned(), |text, (special, written)| text.replace(special, written))
}

/// Returns whether only MSBuild can tell which files `value` names, because a property, other items or a pattern is in it.
pub(crate) fn is_for_msbuild_alone(value: &str) -> bool {
    ["$(", "@(", "%(", "*", "?"].iter().any(|special| value.contains(special))
}

/// Returns the path of the folder in which `value`, a pattern in the attribute `attribute` of an entry, takes files out of the project, such as `Plants` for
/// `Plants\**`, and the rest of the pattern with the separator before it. Returns `None` when it is no such pattern, or none for a folder that it names.
pub(crate) fn exclusion_below<'value>(attribute: &str, value: &'value str) -> Option<(&'value str, &'value str)> {
    if attribute != "Remove" || ["$(", "@(", "%("].iter().any(|special| value.contains(special)) {
        return None;
    }
    let (before_pattern, _) = value.split_at_checked(value.find(['*', '?'])?)?;
    value.split_at_checked(before_pattern.rfind(['/', '\\'])?).filter(|(folder, _)| !folder.is_empty())
}

/// Returns `value` with every character that is written by its number, such as `%20`, as that character.
pub(crate) fn without_escapes(value: &str) -> String {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value;
    while let Some((before, after)) = rest.split_once('%') {
        bytes.extend_from_slice(before.as_bytes());
        let number = after.get(..2).filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
        rest = if let Some(byte) = number.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            bytes.push(byte);
            after.get(2..).unwrap_or_default()
        } else {
            bytes.push(b'%');
            after
        };
    }
    bytes.extend_from_slice(rest.as_bytes());
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/project_references.rs"]
mod tests;
