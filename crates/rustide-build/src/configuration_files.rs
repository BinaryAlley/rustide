//! Changing the configuration names of project files, keeping everything else as it is (BUILDCONFIG-050, BUILDCONFIG-055, BUILDCONFIG-056).

use std::collections::BTreeSet;

use rustide_workspace::{
    ChildPlace, ConfigurationRenames, NameChanges, NameRenames, TextInsertions, XmlElement, XmlElements, escape_xml, list_parts, unescape_xml,
};

use crate::{
    configuration_model::{CopiedName, ModelProject},
    error::ProjectFileEditError,
    project_conditions::ConditionRenames,
};

/// The attribute that says when an element counts.
const CONDITION: &str = "Condition";

/// The element that holds properties.
const PROPERTY_GROUP: &str = "PropertyGroup";

/// Returns the text of the project file that `text` is, with what `project` changed of its configurations and platforms written into it: its lists of
/// names, the conditions that compare with a renamed name, and copies of the settings for the new names. Without a difference
/// the text is the same.
///
/// # Errors
///
/// Returns why the file cannot be changed: it is no valid project file, it gives the names under a condition, or something else in it would be lost.
pub(crate) fn change_project_file(text: &str, project: &ModelProject) -> Result<String, ProjectFileEditError> {
    let file = XmlElements::of(text);
    file.check().map_err(|reason| ProjectFileEditError::Invalid { reason })?;
    let roots: Vec<&str> = file.all().filter(|(_, element)| element.parent.is_none()).map(|(_, element)| element.name.as_str()).collect();
    if roots != ["Project"] {
        return Err(ProjectFileEditError::Invalid { reason: "there is no <Project> element, or something beside it".to_owned() });
    }
    for axis in Axis::ALL {
        if !axis.changes(project).is_empty() && has_conditional_property(&file, axis) {
            return Err(ProjectFileEditError::UnderCondition { property: axis.property() });
        }
    }
    let renamed_text = rename_conditions(text, &file, project.own.renames());
    let renamed = XmlElements::of(&renamed_text);
    let edited = edit_project_file(&renamed_text, project);
    let read = XmlElements::of(&edited);
    let may_change = |changed: &XmlElements<'_>, index: usize| Axis::ALL.iter().any(|axis| is_lasting_property(changed, index, *axis));
    let is_kept = file.is_same_without(&renamed, CONDITION, |_| true) && renamed.is_kept_in(&read, may_change);
    let is_right = is_kept && read.check().is_ok() && Axis::ALL.iter().all(|axis| says(&read, *axis, project));
    if is_right { Ok(edited) } else { Err(ProjectFileEditError::WouldLose) }
}

/// Returns the old names that a condition in the project file `text` may still mean after the renamings of `project`, each once, because Rustide does not
/// change that part of it (BUILDCONFIG-055).
pub(crate) fn unclear_names(text: &str, project: &ModelProject) -> Vec<String> {
    if project.own.renames().is_empty() {
        return Vec::new();
    }
    let file = XmlElements::of(text);
    let conditions = file.all().filter_map(|(index, _)| file.attribute(index, CONDITION));
    let unclear: BTreeSet<String> = conditions.flat_map(|condition| ConditionRenames::of(&condition, project.own.renames()).unclear).collect();
    unclear.into_iter().collect()
}

/// Returns `text`, which `file` is, with the new names of `renames` in the conditions that compare with the old ones.
fn rename_conditions(text: &str, file: &XmlElements<'_>, renames: &ConfigurationRenames) -> String {
    let mut edits = TextInsertions::new(text);
    if !renames.is_empty() {
        for (index, condition) in file.all().filter_map(|(index, _)| file.attribute(index, CONDITION).map(|condition| (index, condition))) {
            for (place, name) in ConditionRenames::of(&condition, renames).replaced {
                file.replace_in_attribute(&mut edits, index, CONDITION, &place, &name);
            }
        }
    }
    edits.finish()
}

/// Returns the text of the project file that `text` is, with the project's configurations and platforms set as `project` says. A new configuration or platform
/// copies the settings of the one it was copied from.
///
/// This is about text alone and takes a broken file as well as it can. [`change_project_file`] is what a file is changed with.
fn edit_project_file(text: &str, project: &ModelProject) -> String {
    let file = XmlElements::of(text);
    let Some(root) = file.all().find(|(_, element)| element.name == "Project").map(|(index, _)| index).filter(|_| project.is_dirty()) else {
        return text.to_owned();
    };
    let mut edits = TextInsertions::new(text);
    let missing: Vec<String> = Axis::ALL.iter().filter(|axis| !edit_property(&file, &mut edits, **axis, project)).map(|axis| axis.element(project)).collect();
    let mut at_the_end = Vec::new();
    if !missing.is_empty() {
        let is_open = |element: &XmlElement| element.is_single_tag || element.end_tag.is_some();
        let group = file.children(root).find(|(index, element)| element.name == PROPERTY_GROUP && is_open(element) && !has_condition(&file, *index));
        if let Some((group, _)) = group {
            file.insert_child(&mut edits, group, ChildPlace::First, &missing);
        } else {
            let step = file.step();
            at_the_end.push(format!("<{PROPERTY_GROUP}>"));
            at_the_end.extend(missing.iter().map(|element| format!("{step}{element}")));
            at_the_end.push(format!("</{PROPERTY_GROUP}>"));
        }
    }
    at_the_end.extend(Axis::ALL.iter().flat_map(|axis| axis.copied_groups(&file, root, project)));
    if !at_the_end.is_empty() {
        file.insert_child(&mut edits, root, ChildPlace::Last, &at_the_end);
    }
    edits.finish()
}

/// Which names of a project something is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    /// The configurations.
    Configuration,
    /// The platforms.
    Platform,
}

impl Axis {
    /// Both, in the order in which they are written.
    const ALL: [Self; 2] = [Self::Configuration, Self::Platform];

    /// Returns the name of the property that lists the names.
    const fn property(self) -> &'static str {
        match self {
            Self::Configuration => "Configurations",
            Self::Platform => "Platforms",
        }
    }

    /// Returns the names that `project` is to have.
    fn names(self, project: &ModelProject) -> &[String] {
        match self {
            Self::Configuration => project.own.configurations(),
            Self::Platform => project.own.platforms(),
        }
    }

    /// Returns the names that the file of `project` had when it was read or written last.
    const fn initial_names(self, project: &ModelProject) -> &Vec<String> {
        match self {
            Self::Configuration => &project.initial_configurations,
            Self::Platform => &project.initial_platforms,
        }
    }

    /// Returns what is different between the two.
    fn changes(self, project: &ModelProject) -> NameChanges {
        NameChanges::between(self.initial_names(project), self.names(project))
    }

    /// Returns which names of `project` are called otherwise in its file.
    const fn renames(self, project: &ModelProject) -> &NameRenames {
        match self {
            Self::Configuration => &project.own.renames().configurations,
            Self::Platform => &project.own.renames().platforms,
        }
    }

    /// Returns the property with all names of `project`.
    fn element(self, project: &ModelProject) -> String {
        let property = self.property();
        format!("<{property}>{}</{property}>", escape_xml(&self.names(project).join(";")))
    }

    /// Returns a copy of each group directly in the element `root` of `file` that is for a name whose settings a new one of `project` copies, for that one.
    fn copied_groups(self, file: &XmlElements<'_>, root: usize, project: &ModelProject) -> Vec<String> {
        let copied: &[CopiedName] = match self {
            Self::Configuration => &project.copied_configurations,
            Self::Platform => &project.copied_platforms,
        };
        // A name that the file has for one that is called otherwise now is new too.
        let is_in_file =
            |name: &str| self.initial_names(project).iter().any(|known| known.eq_ignore_ascii_case(name)) && self.renames(project).new_name(name).is_none();
        let new = copied.iter().filter(|entry| !is_in_file(&entry.name));
        let sources = new.filter_map(|entry| entry.copied_from.as_deref().map(|source| (entry.name.as_str(), source)));
        let groups = |name: &str, source: &str| -> Vec<String> {
            let closed = file.children(root).filter(|(_, element)| element.name == PROPERTY_GROUP && element.end_tag.is_some());
            closed.filter_map(|(index, element)| self.copied_group(file, index, element, source, name)).collect()
        };
        sources.flat_map(|(name, source)| groups(name, source)).collect()
    }

    /// Returns a copy for `name` of `group`, the element of `file` at `index`, or `None` when the group is not for `source`,
    /// as far as that can be told.
    fn copied_group(self, file: &XmlElements<'_>, index: usize, group: &XmlElement, source: &str, name: &str) -> Option<String> {
        let condition = file.attribute(index, CONDITION).filter(|condition| self.is_named_in(condition, source))?;
        let place = file.attribute_place(index, CONDITION)?;
        // A copy with the same condition would only repeat the group.
        let changed = Some(self.renamed_in(&condition, source, name)).filter(|changed| *changed != condition)?;
        let written = file.written_at(&place, &changed);
        Some(format!("{}{written}{}", file.source(group.tag.start..place.start), file.source(place.end..group.place().end)))
    }

    /// Returns whether `condition` compares with `source`.
    fn is_named_in(self, condition: &str, source: &str) -> bool {
        let Some((_, right)) = condition.split_once("==") else { return false };
        let right = right.trim().trim_matches('\'');
        match self {
            Self::Configuration => right.split('|').next().is_some_and(|configuration| configuration.trim().eq_ignore_ascii_case(source)),
            Self::Platform => right.split_once('|').is_some_and(|(_, platform)| platform.trim().eq_ignore_ascii_case(source)),
        }
    }

    /// Returns `condition` with `name` where it compares with `source`.
    fn renamed_in(self, condition: &str, source: &str, name: &str) -> String {
        let mut renames = ConfigurationRenames::default();
        match self {
            Self::Configuration => renames.configurations.rename(source, name),
            Self::Platform => renames.platforms.rename(source, name),
        }
        ConditionRenames::of(condition, &renames).applied_to(condition)
    }
}
/// Changes the names of `axis` in the properties of `file` that always hold, and returns whether there are any, or others that hold sometimes. A property that
/// is empty gets all names.
fn edit_property(file: &XmlElements<'_>, edits: &mut TextInsertions<'_>, axis: Axis, project: &ModelProject) -> bool {
    let lasting: Vec<(usize, &XmlElement)> = file.all().filter(|(index, _)| is_lasting_property(file, *index, axis)).collect();
    let Some((last, _)) = lasting.last().copied() else { return has_conditional_property(file, axis) };
    let changes = axis.changes(project);
    for (index, element) in lasting {
        let written = content_of(file, element);
        if index == last && written.trim().is_empty() {
            let names = escape_xml(&axis.names(project).join(";"));
            if element.is_single_tag {
                let opened = file.source(element.tag.clone()).trim_end_matches("/>").trim_end();
                edits.replace(element.tag.clone(), format!("{opened}>{names}</{}>", element.name));
            } else {
                edits.replace(element.tag.end..element.tag.end.saturating_add(written.len()), names);
            }
            continue;
        }
        let added = if index == last { changes.added.as_slice() } else { &[] };
        let new_list = changed_list(written, axis.initial_names(project), &changes, added.iter().map(|(_, name)| name.as_str()));
        if new_list != written {
            edits.replace(element.tag.end..element.tag.end.saturating_add(written.len()), new_list);
        }
    }
    true
}

/// Returns `written`, a list of names as a property holds it, with `changes`, which were made to the names `initial`, and with the names `added` behind the
/// others. What else is in the list stays, and so do the spaces and line breaks.
fn changed_list<'name>(written: &str, initial: &[String], changes: &NameChanges, added: impl Iterator<Item = &'name str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut known: Vec<String> = Vec::new();
    let mut spaces_before = "";
    for part in list_parts(written) {
        let trimmed = part.trim();
        let Some(name) = changes.name_after(initial, &unescape_xml(trimmed)).map(str::to_owned) else { continue };
        if !trimmed.is_empty() {
            spaces_before = part.get(..part.len().saturating_sub(part.trim_start().len())).unwrap_or_default();
        }
        parts.push(if name == unescape_xml(trimmed) { part.to_owned() } else { part.replacen(trimmed, &escape_xml(&name), 1) });
        known.push(name);
    }
    let spaces_before = if parts.len() > 1 { spaces_before } else { "" };
    let joined = parts.join(";");
    let kept = joined.trim_end();
    let spaces_after = written.get(written.trim_end().len()..).unwrap_or_default();
    let new = added.filter(|name| !known.iter().any(|known| known.eq_ignore_ascii_case(name)));
    let result = new.fold(kept.to_owned(), |list, name| {
        let separator = if list.is_empty() || list.ends_with(';') { "" } else { ";" };
        format!("{list}{separator}{spaces_before}{}", escape_xml(name))
    });
    format!("{result}{spaces_after}")
}

/// Returns whether the last property of `file` for `axis` that always holds has what `project` changed of the names. When something other than text is in the
/// list, such as a comment, that is not certain.
fn says(file: &XmlElements<'_>, axis: Axis, project: &ModelProject) -> bool {
    let changes = axis.changes(project);
    if changes.is_empty() {
        return true;
    }
    let last = file.all().rfind(|(index, _)| is_lasting_property(file, *index, axis));
    let written = last.map_or("", |(_, element)| content_of(file, element));
    let names: Vec<String> = list_parts(written).into_iter().map(|part| unescape_xml(part.trim())).collect();
    let has = |name: &str| names.iter().any(|known| known.eq_ignore_ascii_case(name));
    let new = changes.replaced.iter().map(|(_, name)| name).chain(changes.added.iter().map(|(_, name)| name));
    let old = axis.initial_names(project).iter().filter(|name| changes.name_after(axis.initial_names(project), name).is_none());
    !written.contains('<') && new.into_iter().all(|name| has(name)) && !old.into_iter().any(|name| has(name))
}

/// Returns what is between the tags of `element`.
fn content_of<'text>(file: &XmlElements<'text>, element: &XmlElement) -> &'text str {
    element.end_tag.as_ref().map_or("", |end_tag| file.source(element.tag.end..end_tag.start))
}

/// Returns whether the element of `file` at `index` is the property of `axis` in a place where it always holds: in a group directly in the project, without a
/// condition.
fn is_lasting_property(file: &XmlElements<'_>, index: usize, axis: Axis) -> bool {
    let is_property =
        file.get(index).is_some_and(|element| element.name.eq_ignore_ascii_case(axis.property()) && (element.is_single_tag || element.end_tag.is_some()));
    let around: Vec<&str> = file.ancestors(index).map(|element| element.name.as_str()).collect();
    is_property && around == [PROPERTY_GROUP, "Project"] && !has_condition(file, index)
}

/// Returns whether `file` has the property of `axis` in a place where it holds only sometimes. What is in a target does not count, since it is not there when
/// the configurations are read.
fn has_conditional_property(file: &XmlElements<'_>, axis: Axis) -> bool {
    file.all().any(|(index, element)| {
        let is_in = |name: &str| file.ancestors(index).any(|ancestor| ancestor.name == name);
        element.name.eq_ignore_ascii_case(axis.property()) && is_in(PROPERTY_GROUP) && !is_in("Target") && !is_lasting_property(file, index, axis)
    })
}

/// Returns whether the element of `file` at `index` or the group that it is in has a condition.
fn has_condition(file: &XmlElements<'_>, index: usize) -> bool {
    let parent = file.get(index).and_then(|element| element.parent);
    [Some(index), parent].into_iter().flatten().any(|element| file.attribute_place(element, CONDITION).is_some())
}

#[cfg(test)]
#[path = "../tests/unit/configuration_files.rs"]
mod tests;
