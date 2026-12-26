//! Writing changed configurations into the XML solution format, `.slnx` (BUILDCONFIG-055).

use std::{collections::HashMap, path::Path};

use crate::{
    NameChanges, ProjectSelection, SolutionConfigurations, TextInsertions,
    name_changes::contains,
    solution_configurations::pattern_matches,
    solution_file::resolve_path,
    xml_elements::{ChildPlace, XmlElements, escape_attribute},
};

/// The element with the names of the solution's configurations and platforms.
const NAMES_ELEMENT: &str = "Configurations";

/// The element with the name of a configuration, and with a project's own configuration.
const CONFIGURATION_ELEMENT: &str = "BuildType";

/// The element with the name of a platform, and with a project's own platform.
const PLATFORM_ELEMENT: &str = "Platform";

/// The element that says whether a project is built.
const BUILD_ELEMENT: &str = "Build";

/// Returns `text`, the text of the `.slnx` file in `folder`, with its configurations as `wanted` says. A project without a mapping there keeps its rules, and
/// so does a pair for which the mapping of a project says nothing.
pub(crate) fn edit_slnx(folder: &Path, text: &str, wanted: &SolutionConfigurations) -> String {
    let file = XmlElements::of(text);
    let configurations = names_of(&file, CONFIGURATION_ELEMENT);
    let platforms = names_of(&file, PLATFORM_ELEMENT);
    let owned = |names: &[(usize, String)]| names.iter().map(|(_, name)| name.clone()).collect();
    let current = SolutionConfigurations::new(owned(&configurations), owned(&platforms), HashMap::new());
    let mut writer = SlnxWriter { file: &file, current, wanted, edits: TextInsertions::new(text) };
    writer.edit_names(text.len(), &configurations, &platforms);
    for (index, _) in file.all().filter(|(_, element)| element.name == "Project") {
        let Some(path) = file.attribute(index, "Path").map(|path| resolve_path(folder, &path)) else { continue };
        if wanted.mappings().contains_key(&path) {
            let lines = writer.edit_project(index, &path);
            if !lines.is_empty() {
                file.insert_child(&mut writer.edits, index, ChildPlace::Last, &lines);
            }
        }
    }
    writer.edits.finish()
}

/// Returns whether `edited`, which was made from the `.slnx` file `original` in `folder`, still has everything that is in it, except the names of the
/// configurations and platforms and the rules of the projects that `changed` maps.
pub(crate) fn is_slnx_kept(folder: &Path, original: &XmlElements<'_>, edited: &XmlElements<'_>, changed: &SolutionConfigurations) -> bool {
    original.is_kept_in(edited, |file, index| {
        let Some(element) = file.get(index) else { return false };
        let Some((parent_index, parent)) = element.parent.and_then(|parent| file.get(parent).map(|found| (parent, found))) else { return false };
        let is_name = matches!(element.name.as_str(), CONFIGURATION_ELEMENT | PLATFORM_ELEMENT);
        let is_known = || file.attribute(parent_index, "Path").is_some_and(|path| changed.mappings().contains_key(&resolve_path(folder, &path)));
        match parent.name.as_str() {
            NAMES_ELEMENT => is_name,
            "Project" => (is_name || element.name == BUILD_ELEMENT) && is_known(),
            _ => false,
        }
    })
}

/// Returns the names that the elements `kind` of `file` give to configurations or platforms, with the indices of those.
fn names_of(file: &XmlElements<'_>, kind: &str) -> Vec<(usize, String)> {
    let containers = file.all().filter(|(_, element)| element.name == NAMES_ELEMENT);
    let named = containers.flat_map(|(container, _)| file.children(container)).filter(|(_, element)| element.name == kind);
    named.filter_map(|(index, _)| file.attribute(index, "Name").map(|name| (index, name.trim().to_owned()))).filter(|(_, name)| !name.is_empty()).collect()
}

/// What a rule of a project sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuleKind {
    /// The project's own configuration.
    Configuration,
    /// The project's own platform.
    Platform,
    /// Whether the project is built.
    Build,
}

impl RuleKind {
    /// Every kind, in the order in which the rules for one pair are written.
    const ALL: [Self; 3] = [Self::Configuration, Self::Platform, Self::Build];

    /// Returns the name of the element.
    const fn element(self) -> &'static str {
        match self {
            Self::Configuration => CONFIGURATION_ELEMENT,
            Self::Platform => PLATFORM_ELEMENT,
            Self::Build => BUILD_ELEMENT,
        }
    }

    /// Returns the value of a rule that says what `selection` is.
    fn value(self, selection: &ProjectSelection) -> String {
        match self {
            Self::Configuration => selection.configuration.clone(),
            Self::Platform => selection.platform.clone(),
            Self::Build => selection.is_built.to_string(),
        }
    }

    /// Returns the value that a rule with `written` sets, or `None` when the rule does not count.
    fn read(self, written: Option<String>) -> Option<String> {
        match self {
            Self::Configuration | Self::Platform => written.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty() && value != "*"),
            Self::Build => Some((!written.is_some_and(|value| value.trim().eq_ignore_ascii_case("false"))).to_string()),
        }
    }
}

/// One rule of a project.
#[derive(Debug, Clone)]
struct Rule {
    /// The index of its element.
    index: usize,
    /// The pairs of the solution that it is for, or `None` for all.
    pattern: Option<String>,
    /// What it sets.
    value: String,
}

/// What a project is to be in one pair of the solution, as far as one kind of rule says it.
#[derive(Debug, Clone)]
struct PairValue {
    /// The pair.
    pair: (String, String),
    /// The value that the pair is to have.
    value: String,
    /// Whether a rule must say the value unless a build comes to it by itself. That is so for a pair that is new or was changed.
    is_strict: bool,
}

/// The changing of the elements of one file.
struct SlnxWriter<'text, 'file> {
    /// The elements.
    file: &'file XmlElements<'text>,
    /// The names that the file has now.
    current: SolutionConfigurations,
    /// What the file is to say.
    wanted: &'file SolutionConfigurations,
    /// What changes in the text.
    edits: TextInsertions<'text>,
}

impl SlnxWriter<'_, '_> {
    /// Changes the names of the solution, which are in the elements `configurations` and `platforms` of the text with the length `length`.
    fn edit_names(&mut self, length: usize, configurations: &[(usize, String)], platforms: &[(usize, String)]) {
        let of_configurations = NameChanges::between(self.current.configurations(), self.wanted.configurations());
        let of_platforms = NameChanges::between(self.current.platforms(), self.wanted.platforms());
        if of_configurations.is_empty() && of_platforms.is_empty() {
            return;
        }
        let named = |kind: &str, names: &[String]| -> Vec<String> { names.iter().map(|name| name_element(kind, name)).collect() };
        // When one of the two lists is written, a reader needs the other one too.
        let new_configurations = if configurations.is_empty() { named(CONFIGURATION_ELEMENT, self.wanted.configurations()) } else { Vec::new() };
        let new_platforms = if platforms.is_empty() { named(PLATFORM_ELEMENT, self.wanted.platforms()) } else { Vec::new() };
        self.edit_list(CONFIGURATION_ELEMENT, configurations, &of_configurations);
        match (configurations.last(), platforms.first()) {
            (Some((last, _)), None) => new_platforms.iter().for_each(|line| self.file.insert_after(&mut self.edits, *last, line)),
            (None, Some((first, _))) => self.file.insert_before(&mut self.edits, *first, &new_configurations),
            (None, None) => self.add_names(length, &[new_configurations, new_platforms].concat()),
            (Some(_), Some(_)) => {}
        }
        self.edit_list(PLATFORM_ELEMENT, platforms, &of_platforms);
    }

    /// Makes `changes` in the list `written` of names in elements called `kind`. A list that the file does not have is not changed.
    fn edit_list(&mut self, kind: &str, written: &[(usize, String)], changes: &NameChanges) {
        let Some((first, _)) = written.first() else { return };
        let old = if kind == CONFIGURATION_ELEMENT { self.current.configurations() } else { self.current.platforms() };
        for (index, name) in written {
            match changes.name_after(old, name) {
                None => self.file.remove(&mut self.edits, *index),
                Some(new) if new != name => self.file.set_attribute(&mut self.edits, *index, "Name", new),
                Some(_) => {}
            }
        }
        for (previous, name) in &changes.added {
            let line = name_element(kind, name);
            let before = previous.and_then(|previous| old.get(previous));
            match before.and_then(|before| written.iter().rfind(|(_, known)| known.eq_ignore_ascii_case(before))) {
                Some((index, _)) => self.file.insert_after(&mut self.edits, *index, &line),
                None => self.file.insert_before(&mut self.edits, *first, &[line]),
            }
        }
    }

    /// Writes `names`, the elements of all names, into a file of the length `length` that has none.
    fn add_names(&mut self, length: usize, names: &[String]) {
        let find = |name: &str| self.file.all().find(|(_, element)| element.name == name).map(|(index, _)| index);
        if let Some(container) = find(NAMES_ELEMENT) {
            self.file.insert_child(&mut self.edits, container, ChildPlace::First, names);
            return;
        }
        let step = self.file.step();
        let inside = names.iter().map(|line| format!("{step}{line}"));
        let lines: Vec<String> = [format!("<{NAMES_ELEMENT}>")].into_iter().chain(inside).chain([format!("</{NAMES_ELEMENT}>")]).collect();
        let Some(solution) = find("Solution") else { return self.edits.add_lines(length, &lines) };
        let first_entry = self.file.children(solution).find(|(_, element)| matches!(element.name.as_str(), "Project" | "Folder"));
        match first_entry {
            Some((index, _)) => self.file.insert_before(&mut self.edits, index, &lines),
            None => self.file.insert_child(&mut self.edits, solution, ChildPlace::Last, &lines),
        }
    }

    /// Changes the rules of the project at `path`, which is in the element at `index`, and returns the elements that it needs beside them.
    fn edit_project(&mut self, index: usize, path: &Path) -> Vec<String> {
        let mut new: Vec<(usize, String)> = Vec::new();
        for kind in RuleKind::ALL {
            let mut rules = self.rules_of(index, kind);
            let mut pairs = self.pair_values(path, kind, &rules);
            // A rule for a name that is gone says nothing any more.
            let (gone, kept): (Vec<Rule>, Vec<Rule>) = rules.into_iter().partition(|rule| rule.pattern.as_deref().is_some_and(|pattern| self.is_gone(pattern)));
            rules = kept;
            for rule in &gone {
                self.file.remove(&mut self.edits, rule.index);
            }
            let mut position = rules.len();
            while position > 0 {
                position = position.saturating_sub(1);
                self.edit_rule(&mut rules, position, &mut pairs);
            }
            for (order, wanted) in pairs.iter().enumerate().filter(|(_, wanted)| !is_said(kind, &rules, wanted)) {
                let pattern = escape_attribute(&format!("{}|{}", wanted.pair.0, wanted.pair.1));
                new.push((order, format!("<{} Solution=\"{pattern}\" Project=\"{}\" />", kind.element(), escape_attribute(&wanted.value))));
            }
        }
        new.sort_by_key(|(order, _)| *order);
        new.into_iter().map(|(_, line)| line).collect()
    }

    /// Makes the rule at `position` of `rules` say what `pairs` want of it: with another value when they all want the same, and otherwise by taking it out, so
    /// that each of its pairs gets what it needs.
    fn edit_rule(&mut self, rules: &mut Vec<Rule>, position: usize, pairs: &mut [PairValue]) {
        let mut own: Vec<&mut PairValue> = pairs.iter_mut().filter(|wanted| deciding(rules, &wanted.pair) == Some(position)).collect();
        let Some(rule) = rules.get_mut(position) else { return };
        if own.iter().all(|wanted| wanted.value.eq_ignore_ascii_case(&rule.value)) {
            return;
        }
        let value = own.first().map_or_default(|wanted| wanted.value.clone());
        let is_same_for_all = own.iter().all(|wanted| wanted.value.eq_ignore_ascii_case(&value));
        if is_same_for_all && self.file.attribute_place(rule.index, "Project").is_some() {
            self.file.set_attribute(&mut self.edits, rule.index, "Project", &value);
            rule.value = value;
            return;
        }
        for wanted in &mut own {
            wanted.is_strict = true;
        }
        self.file.remove(&mut self.edits, rule.index);
        rules.remove(position);
    }

    /// Returns the rules of `kind` of the project in the element at `index` that count, in their order.
    fn rules_of(&self, index: usize, kind: RuleKind) -> Vec<Rule> {
        let elements = self.file.children(index).filter(|(_, element)| element.name == kind.element());
        let rules = elements.filter_map(|(rule, _)| {
            let value = kind.read(self.file.attribute(rule, "Project"))?;
            Some(Rule { index: rule, pattern: self.file.attribute(rule, "Solution"), value })
        });
        rules.collect()
    }

    /// Returns what the project at `path`, which has the rules `rules` of `kind`, is to be in each pair of the solution.
    fn pair_values(&self, path: &Path, kind: RuleKind, rules: &[Rule]) -> Vec<PairValue> {
        let platforms = self.wanted.platforms();
        let pairs =
            self.wanted.configurations().iter().flat_map(|configuration| platforms.iter().map(move |platform| (configuration.clone(), platform.clone())));
        let values = pairs.map(|pair| {
            let is_new = self.current.configuration_named(&pair.0).is_none() || self.current.platform_named(&pair.1).is_none();
            let mapped = self.wanted.mappings().get(path).and_then(|mapping| mapping.selection(&pair.0, &pair.1).cloned());
            let chosen = mapped.or_else(|| is_new.then(|| self.wanted.selection_for(path, &pair.0, &pair.1))).map(|selection| kind.value(&selection));
            let value = chosen.unwrap_or_else(|| value_of(kind, rules, &pair));
            PairValue { pair, value, is_strict: is_new }
        });
        values.collect()
    }

    /// Returns whether `pattern` names a configuration or platform that the solution had and is not to have any more.
    fn is_gone(&self, pattern: &str) -> bool {
        let Some((configuration, platform)) = pattern.split_once('|') else { return false };
        let is_dropped = |current: &[String], wanted: &[String], name: &str| contains(current, name) && !contains(wanted, name);
        is_dropped(self.current.configurations(), self.wanted.configurations(), configuration.trim())
            || is_dropped(self.current.platforms(), self.wanted.platforms(), platform.trim())
    }
}

/// Returns the position in `rules` of the one that decides for `pair`: the last one that is for it.
fn deciding(rules: &[Rule], pair: &(String, String)) -> Option<usize> {
    rules.iter().rposition(|rule| pattern_matches(rule.pattern.as_deref(), pair))
}

/// Returns what `rules`, all of `kind`, say of `pair`. Without a rule it is what has the same name.
fn value_of(kind: RuleKind, rules: &[Rule], pair: &(String, String)) -> String {
    let decided = deciding(rules, pair).and_then(|position| rules.get(position)).map(|rule| rule.value.clone());
    decided.unwrap_or_else(|| kind.value(&ProjectSelection { configuration: pair.0.clone(), platform: pair.1.clone(), is_built: true }))
}

/// Returns whether nothing more has to be written for `wanted` beside `rules`, all of `kind`. Without a rule a build takes the platform Any CPU of a project,
/// whatever the platform of the solution is.
fn is_said(kind: RuleKind, rules: &[Rule], wanted: &PairValue) -> bool {
    let is_enough = !wanted.is_strict || kind != RuleKind::Platform || deciding(rules, &wanted.pair).is_some() || is_any_cpu(&wanted.pair.1);
    is_enough && value_of(kind, rules, &wanted.pair).eq_ignore_ascii_case(&wanted.value)
}

/// Returns whether `platform` is the one that a build takes of a project without a rule, in the spelling of solutions or of projects.
fn is_any_cpu(platform: &str) -> bool {
    platform.eq_ignore_ascii_case("Any CPU") || platform.eq_ignore_ascii_case("AnyCPU")
}

/// Returns the element `kind` that gives the solution the configuration or platform `name`.
fn name_element(kind: &str, name: &str) -> String {
    format!("<{kind} Name=\"{}\" />", escape_attribute(name))
}

#[cfg(test)]
#[path = "../tests/unit/slnx_edits.rs"]
mod tests;
