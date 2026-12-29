//! The [`ProjectProperties`] type.

use std::path::{Path, PathBuf};

use rustide_host_protocol::ConfigurationPair;

use crate::{
    ProjectPropertiesError, TextInsertions,
    text_insertions::{ending_at, line_start},
    text_lines::escape_xml,
    xml_elements::{ChildPlace, XmlElement, XmlElements, escape_attribute, unescape_xml},
};

/// The element that holds properties.
const GROUP: &str = "PropertyGroup";

/// The left side of a condition that names a configuration and a platform, as project files write it (PROJPROP-033).
const PAIR_CONDITION: &str = "$(Configuration)|$(Platform)";

/// The properties that stand in the text of a project file itself, and how that text changes with them (PROJPROP-032 to PROJPROP-034).
///
/// This is about text alone: neither the disk nor MSBuild is asked. Nothing changes but the entry that a change is about (FILEOP-090).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectProperties {
    /// The project file.
    path: PathBuf,
    /// Its text.
    text: String,
}

/// An entry of a project file for a property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyEntry {
    /// When it counts.
    pub scope: PropertyScope,
    /// Its value, as it is written.
    pub value: String,
}

/// When an entry of a project file counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyScope {
    /// Always.
    Always,
    /// For this configuration and platform.
    Pair(ConfigurationPair),
    /// When this condition holds, or those of several elements, which only MSBuild can tell.
    Condition(String),
}

/// One of the two events of a build at which a project can run commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildEvent {
    /// Before the build.
    Before,
    /// After the build.
    After,
}

/// What a project file does at a [`BuildEvent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildEventEntry {
    /// Nothing.
    Missing,
    /// It runs these commands, one in each line.
    Commands(String),
    /// Something else than running commands, with these commands in it, or only under a condition. It is changed in the file by hand.
    Other(String),
}

/// An entry and where it stands.
#[derive(Debug)]
struct FoundEntry {
    /// The index of the element.
    index: usize,
    /// The index of the group that it is in.
    group: usize,
    /// What it says.
    entry: PropertyEntry,
}

impl BuildEvent {
    /// Returns the name of the target that MSBuild has for the event. The property with the commands of older projects is called the same.
    const fn target(self) -> &'static str {
        match self {
            Self::Before => "PreBuildEvent",
            Self::After => "PostBuildEvent",
        }
    }

    /// Returns the attribute by which a target of a project runs at the event.
    const fn attribute(self) -> &'static str {
        match self {
            Self::Before => "BeforeTargets",
            Self::After => "AfterTargets",
        }
    }

    /// Returns the name of a new target for the event.
    const fn new_target(self) -> &'static str {
        match self {
            Self::Before => "PreBuild",
            Self::After => "PostBuild",
        }
    }
}

impl ProjectProperties {
    /// Reads the properties from `text`, which is that of the project file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectPropertiesError::NotAProject`] when the text is not that of a project file.
    pub fn parse(path: &Path, text: &str) -> Result<Self, ProjectPropertiesError> {
        let file = XmlElements::of(text);
        let checked = file.check().and_then(|()| match file.get(0) {
            Some(root) if root.name == "Project" => Ok(()),
            Some(_) | None => Err("there is no <Project> element".to_owned()),
        });
        match checked {
            Ok(()) => Ok(Self { path: path.to_path_buf(), text: text.to_owned() }),
            Err(reason) => Err(ProjectPropertiesError::NotAProject { path: path.to_path_buf(), reason }),
        }
    }

    /// Returns the text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the entries for the property `name`, in the order of the file. Of several that count, the last one wins.
    pub fn entries(&self, name: &str) -> Vec<PropertyEntry> {
        found_entries(&XmlElements::of(&self.text), name).into_iter().map(|found| found.entry).collect()
    }

    /// Returns the file with the value `value` for the property `name` whatever the configuration, and without entries for single configurations.
    #[must_use]
    pub fn with_value(&self, name: &str, value: &str) -> Self {
        let single = self.without_where(name, |scope| matches!(scope, PropertyScope::Pair(_)));
        single.with_entry(name, value, &PropertyScope::Always)
    }

    /// Returns the file with the value `value` for the property `name` in the configuration and platform `pair`.
    #[must_use]
    pub fn with_pair_value(&self, name: &str, value: &str, pair: &ConfigurationPair) -> Self {
        self.with_entry(name, value, &PropertyScope::Pair(pair.clone()))
    }

    /// Returns the file without the entries for the property `name`, except those under conditions that only MSBuild can tell. A group that becomes empty goes
    /// too.
    #[must_use]
    pub fn without(&self, name: &str) -> Self {
        self.without_where(name, |scope| !matches!(scope, PropertyScope::Condition(_)))
    }

    /// Returns the file without the entries for the property `name` that are for `pair` alone. A group that becomes empty goes too.
    #[must_use]
    pub fn without_pair_value(&self, name: &str, pair: &ConfigurationPair) -> Self {
        let wanted = PropertyScope::Pair(pair.clone());
        self.without_where(name, |scope| is_same_scope(scope, &wanted))
    }

    /// Returns what the file does at `event`.
    pub fn event(&self, event: BuildEvent) -> BuildEventEntry {
        let file = XmlElements::of(&self.text);
        let Some(target) = event_target(&file, event) else {
            return match self.entries(event.target()).pop() {
                None => BuildEventEntry::Missing,
                Some(PropertyEntry { scope: PropertyScope::Always, value }) => BuildEventEntry::Commands(value),
                Some(PropertyEntry { scope: PropertyScope::Pair(_) | PropertyScope::Condition(_), value }) => BuildEventEntry::Other(value),
            };
        };
        let commands =
            file.children(target).filter_map(|(index, _)| file.attribute(index, "Command")).collect::<Vec<String>>().join("\n").replace("\r\n", "\n");
        if plain_command(&file, target).is_some() { BuildEventEntry::Commands(commands) } else { BuildEventEntry::Other(commands) }
    }

    /// Returns the file that runs `commands`, one in each line, at `event`. No commands at all take the entry out.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectPropertiesError::OtherEvent`] when the file does something else at the event, which would be lost.
    pub fn with_event(&self, event: BuildEvent, commands: &str) -> Result<Self, ProjectPropertiesError> {
        if matches!(self.event(event), BuildEventEntry::Other(_)) {
            return Err(ProjectPropertiesError::OtherEvent { path: self.path.clone() });
        }
        let file = XmlElements::of(&self.text);
        let mut edits = TextInsertions::new(&self.text);
        let is_empty = commands.trim().is_empty();
        let written = escape_attribute(&commands.replace("\r\n", "\n")).replace('\n', "&#xD;&#xA;");
        match event_target(&file, event) {
            Some(target) if is_empty => remove_with_blank_line(&file, &self.text, &mut edits, target),
            Some(target) => {
                let place = plain_command(&file, target).and_then(|command| file.attribute_place(command, "Command"));
                if let Some(place) = place {
                    let value =
                        if self.text.get(..place.start).is_some_and(|before| before.ends_with('\'')) { written.replace('\'', "&apos;") } else { written };
                    edits.replace(place, value);
                }
            }
            None if is_empty => return Ok(self.without(event.target())),
            None if !self.entries(event.target()).is_empty() => return Ok(self.with_value(event.target(), commands)),
            None => {
                let head = format!("<Target Name=\"{}\" {}=\"{}\">", event.new_target(), event.attribute(), event.target());
                let lines = [head, format!("{}<Exec Command=\"{written}\" />", file.step()), "</Target>".to_owned()];
                file.insert_child(&mut edits, 0, ChildPlace::Last, &lines);
            }
        }
        Ok(self.with_text(edits.finish()))
    }

    /// Returns the file with the value `value` for the property `name` in `scope`: in the entry that decides there now, or in a new one.
    fn with_entry(&self, name: &str, value: &str, scope: &PropertyScope) -> Self {
        let file = XmlElements::of(&self.text);
        let mut edits = TextInsertions::new(&self.text);
        let present = found_entries(&file, name).into_iter().rfind(|found| is_same_scope(&found.entry.scope, scope));
        if let Some(element) = present.and_then(|found| file.get(found.index)) {
            match &element.end_tag {
                Some(end_tag) => edits.replace(element.tag.end..end_tag.start, escape_xml(value)),
                None => edits.replace(element.tag.clone(), format!("{}>{}</{}>", opened(file.source(element.tag.clone())), escape_xml(value), element.name)),
            }
            return self.with_text(edits.finish());
        }
        let line = format!("<{name}>{}</{name}>", escape_xml(value));
        let groups: Vec<(usize, PropertyScope)> = groups(&file).collect();
        if let Some((group, _)) = groups.iter().find(|(_, group_scope)| is_same_scope(group_scope, scope)) {
            file.insert_child(&mut edits, *group, ChildPlace::Last, &[line]);
            return self.with_text(edits.finish());
        }
        // The groups of configurations stand behind the first one that always counts, and behind each other.
        let is_pair_group = |group_scope: &PropertyScope| matches!(group_scope, PropertyScope::Pair(_));
        let last_pair = groups.iter().rfind(|(_, group_scope)| is_pair_group(group_scope));
        let before = last_pair.or_else(|| groups.iter().find(|(_, group_scope)| *group_scope == PropertyScope::Always));
        match (scope, before) {
            (PropertyScope::Pair(pair), Some((group, _))) => self.insert_group_after(&file, &mut edits, *group, (pair, &line)),
            (PropertyScope::Pair(pair), None) => file.insert_child(&mut edits, 0, ChildPlace::First, &group_lines(file.step(), Some(pair), &line)),
            (PropertyScope::Always | PropertyScope::Condition(_), _) => {
                file.insert_child(&mut edits, 0, ChildPlace::First, &group_lines(file.step(), None, &line));
            }
        }
        self.with_text(edits.finish())
    }

    /// Puts a group for `pair` that holds `line` behind the one at `index`, laid out as that one is.
    fn insert_group_after(&self, file: &XmlElements<'_>, edits: &mut TextInsertions<'_>, index: usize, (pair, line): (&ConfigurationPair, &str)) {
        let Some(place) = file.get(index).map(XmlElement::place) else { return };
        let ending = ending_at(&self.text, place.end);
        let start = line_start(&self.text, place.start);
        let indentation: String = file.source(start..place.start).chars().take_while(|character| matches!(character, ' ' | '\t')).collect();
        let blank_line = if is_after_blank_line(&self.text, start) { ending } else { "" };
        let lines = group_lines(file.step(), Some(pair), line).join(&format!("{ending}{indentation}"));
        edits.replace(place.end..place.end, format!("{ending}{blank_line}{indentation}{lines}"));
    }

    /// Returns the file without the entries for the property `name` whose scope `goes` takes, and without the groups that hold nothing after that.
    fn without_where(&self, name: &str, goes: impl Fn(&PropertyScope) -> bool) -> Self {
        let file = XmlElements::of(&self.text);
        let mut edits = TextInsertions::new(&self.text);
        let leaving: Vec<FoundEntry> = found_entries(&file, name).into_iter().filter(|found| goes(&found.entry.scope)).collect();
        let mut emptied: Vec<usize> = Vec::new();
        for found in &leaving {
            if emptied.contains(&found.group) {
                continue;
            }
            let of_group: Vec<usize> = leaving.iter().filter(|other| other.group == found.group).map(|other| other.index).collect();
            if holds_nothing_but(&file, found.group, &of_group) {
                emptied.push(found.group);
                remove_with_blank_line(&file, &self.text, &mut edits, found.group);
            } else {
                file.remove(&mut edits, found.index);
            }
        }
        self.with_text(edits.finish())
    }

    /// Returns the same file with the text `text`.
    pub(crate) fn with_text(&self, text: String) -> Self {
        Self { path: self.path.clone(), text }
    }
}

/// Returns the property groups of `file` that are no part of a target, with the condition of each.
fn groups<'file>(file: &'file XmlElements<'_>) -> impl Iterator<Item = (usize, PropertyScope)> + 'file {
    let is_group = |index: usize| {
        file.get(index).is_some_and(|element| element.name == GROUP) && !file.ancestors(index).any(|around| around.name == "Target" || around.name == GROUP)
    };
    file.all().map(|(index, _)| index).filter(move |index| is_group(*index)).map(|index| {
        let own = scope_of(file.attribute(index, "Condition").as_deref());
        let is_choice = file.ancestors(index).any(|around| around.name != "Project");
        (index, if is_choice { PropertyScope::Condition("a choice".to_owned()) } else { own })
    })
}

/// Returns the entries of `file` for the property `name`. MSBuild does not tell upper from lower case in it.
fn found_entries(file: &XmlElements<'_>, name: &str) -> Vec<FoundEntry> {
    let mut found = Vec::new();
    for (group, group_scope) in groups(file) {
        for (index, element) in file.children(group).filter(|(_, element)| element.name.eq_ignore_ascii_case(name)) {
            let own = scope_of(file.attribute(index, "Condition").as_deref());
            let scope = match (group_scope.clone(), own) {
                (scope, PropertyScope::Always) | (PropertyScope::Always, scope) => scope,
                (_, own) => PropertyScope::Condition(condition_text(&own)),
            };
            let content = element.end_tag.as_ref().map_or("", |end_tag| file.source(element.tag.end..end_tag.start));
            found.push(FoundEntry { index, group, entry: PropertyEntry { scope, value: content_value(content) } });
        }
    }
    found
}

/// Returns when something with the condition `condition` counts.
fn scope_of(condition: Option<&str>) -> PropertyScope {
    match condition.map(str::trim).filter(|condition| !condition.is_empty()) {
        None => PropertyScope::Always,
        Some(condition) => named_pair(condition).map_or_else(|| PropertyScope::Condition(condition.to_owned()), PropertyScope::Pair),
    }
}

/// Returns the configuration and platform that `condition` names, if it is of the form `'$(Configuration)|$(Platform)'=='Debug|AnyCPU'`.
fn named_pair(condition: &str) -> Option<ConfigurationPair> {
    let (left, right) = condition.split_once("==")?;
    let quoted = |text: &'_ str| text.trim().strip_prefix('\'').and_then(|text| text.strip_suffix('\'')).map(|text| text.trim().to_owned());
    let (left, right) = (quoted(left)?, quoted(right)?);
    let (configuration, platform) = right.split_once('|').filter(|_| left.eq_ignore_ascii_case(PAIR_CONDITION) && !right.contains('\''))?;
    Some(ConfigurationPair { configuration: configuration.trim().to_owned(), platform: platform.trim().to_owned() })
}

/// Returns the condition of `scope` as text.
fn condition_text(scope: &PropertyScope) -> String {
    match scope {
        PropertyScope::Always => String::new(),
        PropertyScope::Pair(pair) => pair_condition(pair),
        PropertyScope::Condition(condition) => condition.clone(),
    }
}

/// Returns the condition that holds for `pair` alone.
fn pair_condition(pair: &ConfigurationPair) -> String {
    format!("'{PAIR_CONDITION}'=='{}|{}'", pair.configuration, pair.platform)
}

/// Returns whether `first` and `second` count at the same time. MSBuild compares names without regard to upper and lower case.
fn is_same_scope(first: &PropertyScope, second: &PropertyScope) -> bool {
    match (first, second) {
        (PropertyScope::Always, PropertyScope::Always) => true,
        (PropertyScope::Pair(first), PropertyScope::Pair(second)) => {
            first.configuration.eq_ignore_ascii_case(&second.configuration) && first.platform.eq_ignore_ascii_case(&second.platform)
        }
        (PropertyScope::Always | PropertyScope::Pair(_) | PropertyScope::Condition(_), _) => false,
    }
}

/// Returns the lines of a new group for `pair`, or for all, that holds `line`.
fn group_lines(step: &str, pair: Option<&ConfigurationPair>, line: &str) -> [String; 3] {
    let head = pair.map_or_else(|| format!("<{GROUP}>"), |pair| format!("<{GROUP} Condition=\"{}\">", escape_attribute(&pair_condition(pair))));
    [head, format!("{step}{line}"), format!("</{GROUP}>")]
}

/// Returns what `content`, the text between two tags, means: without comments, and with the characters that XML writes by name.
pub(crate) fn content_value(content: &str) -> String {
    let mut value = String::new();
    let mut rest = content;
    while let Some(start) = rest.find("<!") {
        value.push_str(&unescape_xml(rest.get(..start).unwrap_or_default()));
        let special = rest.get(start..).unwrap_or_default();
        let (inner, end) = match special.strip_prefix("<![CDATA[") {
            Some(inner) => (inner, "]]>"),
            None => (special, "-->"),
        };
        let (kept, after) = inner.split_once(end).unwrap_or((inner, ""));
        if end == "]]>" {
            value.push_str(kept);
        }
        rest = after;
    }
    value.push_str(&unescape_xml(rest));
    value
}

/// Returns the single tag `tag` without what ends it.
fn opened(tag: &str) -> &str {
    tag.trim_end_matches("/>").trim_end()
}

/// Returns whether the element at `index` holds nothing but white space and the elements at `leaving`.
pub(crate) fn holds_nothing_but(file: &XmlElements<'_>, index: usize, leaving: &[usize]) -> bool {
    let Some(element) = file.get(index) else { return false };
    let Some(end) = element.end_tag.as_ref().map(|end_tag| end_tag.start) else { return true };
    let mut start = element.tag.end;
    for place in leaving.iter().filter_map(|child| file.get(*child)).map(XmlElement::place) {
        if !file.source(start..place.start).trim().is_empty() {
            return false;
        }
        start = place.end;
    }
    file.source(start..end).trim().is_empty()
}

/// Takes the element at `index` out of `text`, with the blank line above it if there is another one below, or the project ends there.
pub(crate) fn remove_with_blank_line(file: &XmlElements<'_>, text: &str, edits: &mut TextInsertions<'_>, index: usize) {
    let Some(place) = file.get(index).map(XmlElement::place) else { return };
    let start = line_start(text, place.start);
    let below = text.get(place.end..).unwrap_or_default();
    let is_alone = file.source(start..place.start).trim().is_empty() && below.split('\n').next().is_none_or(|rest| rest.trim().is_empty());
    let next_line = below.split('\n').nth(1).map(str::trim);
    let is_free_below = next_line.is_none_or(|line| line.is_empty() || line.starts_with("</"));
    if is_alone && is_free_below && is_after_blank_line(text, start) {
        let blank_start = line_start(text, start.saturating_sub(1));
        edits.replace(blank_start..start, String::new());
    }
    file.remove(edits, index);
}

/// Returns whether the line of `text` before the one that begins at `start` is blank.
fn is_after_blank_line(text: &str, start: usize) -> bool {
    let before = text.get(..start).and_then(|before| before.strip_suffix('\n'));
    before.and_then(|before| before.rsplit_once('\n')).is_some_and(|(_, line)| line.trim().is_empty())
}

/// Returns the last target of the project file itself that runs at `event`.
fn event_target(file: &XmlElements<'_>, event: BuildEvent) -> Option<usize> {
    let runs_at_event = |index: usize| {
        let targets = file.attribute(index, event.attribute()).unwrap_or_default();
        targets.split(';').any(|name| name.trim().eq_ignore_ascii_case(event.target()))
    };
    file.children(0).filter(|(index, element)| element.name == "Target" && runs_at_event(*index)).map(|(index, _)| index).last()
}

/// Returns the element that runs the commands of the target at `target`, if the target does nothing else and has no condition.
fn plain_command(file: &XmlElements<'_>, target: usize) -> Option<usize> {
    let mut children = file.children(target);
    let (command, element) = children.next()?;
    let has_condition = |index: usize| file.attribute_place(index, "Condition").is_some();
    let is_plain = element.name == "Exec" && file.attribute_place(command, "Command").is_some() && children.next().is_none();
    (is_plain && !has_condition(target) && !has_condition(command)).then_some(command)
}

#[cfg(test)]
#[path = "../tests/unit/project_properties.rs"]
mod tests;
