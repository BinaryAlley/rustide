//! Writing changed configurations into the text solution format, `.sln` (BUILDCONFIG-055).

use std::{collections::HashMap, path::Path};

use crate::{
    NameChanges, ProjectSelection, SolutionConfigurations, SolutionFileEditError,
    name_changes::contains,
    sln_lines::{PROJECT_SECTION, SOLUTION_SECTION, SectionContent, SlnLines},
    sln_reader::{RuleLine, RuleLineKind, declared_project, read_sln_with_configurations},
    solution_configurations::parse_pair_line,
    solution_file::resolve_path,
    text_insertions::TextInsertions,
    text_lines::indent_of,
};

/// Returns `text`, the text of the `.sln` file in `folder`, with its configurations as `wanted` says. A project without a mapping there keeps its lines, and so
/// does a pair for which the mapping of a project says nothing.
///
/// # Errors
///
/// Returns why the file cannot be changed.
pub(crate) fn edit_sln(folder: &Path, text: &str, wanted: &SolutionConfigurations) -> Result<String, SolutionFileEditError> {
    let file = SlnLines::of(text);
    let mut writer = SlnWriter { file: &file, current: read_current(folder, text)?, wanted, edits: TextInsertions::new(text) };
    let mut sections = Vec::new();
    let new_pairs = writer.edit_pairs()?;
    let is_section_new = file.section(SOLUTION_SECTION)?.is_none();
    if !new_pairs.is_empty() {
        sections.push(SectionContent { header: SOLUTION_SECTION, time: "preSolution", lines: new_pairs });
    }
    let is_first = is_section_new && !sections.is_empty() && file.section(PROJECT_SECTION)?.is_none();
    let new_rules = writer.edit_rules(folder)?;
    if !new_rules.is_empty() || is_first {
        sections.push(SectionContent { header: PROJECT_SECTION, time: "postSolution", lines: new_rules });
    }
    file.add_sections(&mut writer.edits, &sections)?;
    Ok(writer.edits.finish())
}

/// Returns whether `edited`, which was made from the `.sln` text `original` in `folder`, still has every line of it in the same order, except the pairs of the
/// solution and the rules of the projects that `changed` maps.
pub(crate) fn is_sln_kept(folder: &Path, original: &str, edited: &str, changed: &SolutionConfigurations) -> bool {
    let (original, edited) = (SlnLines::of(original), SlnLines::of(edited));
    let kept = other_lines(folder, &original, changed);
    let mut left = other_lines(folder, &edited, changed).into_iter();
    kept.into_iter().all(|line| left.any(|other| other == line))
}

/// Returns the lines of `file` that a change to `changed` leaves alone.
fn other_lines<'text>(folder: &Path, file: &SlnLines<'text>, changed: &SolutionConfigurations) -> Vec<&'text str> {
    let identifiers: Vec<String> = mapped_projects(folder, file, changed).into_iter().map(|(identifier, _)| identifier.to_ascii_uppercase()).collect();
    let mut section = "";
    let mut lines = Vec::new();
    for line in &file.lines {
        let trimmed = line.text.trim();
        if let Some(name) = trimmed.strip_prefix("GlobalSection(").and_then(|rest| rest.split(')').next()) {
            section = name;
        } else if trimmed == "EndGlobalSection" {
            section = "";
        } else {
            let is_pair = section == SOLUTION_SECTION && !trimmed.starts_with(['#', ';']) && parse_pair_line(trimmed).is_some();
            let is_rule = section == PROJECT_SECTION
                && RuleLine::parse(trimmed).is_some_and(|rule| rule.kind != RuleLineKind::Other && identifiers.contains(&rule.identifier));
            if is_pair || is_rule {
                continue;
            }
        }
        lines.push(line.text);
    }
    lines
}

/// Returns the configurations that `text` has now.
///
/// # Errors
///
/// Returns that the text is no valid solution file.
fn read_current(folder: &Path, text: &str) -> Result<SolutionConfigurations, SolutionFileEditError> {
    let read = read_sln_with_configurations(folder, text.trim_start_matches('\u{FEFF}'));
    read.map(|(_, configurations)| configurations).map_err(|reason| SolutionFileEditError::Invalid { reason })
}

/// Returns the identifier, as it is written, and the path of each project that `file` declares and `configurations` maps.
pub(crate) fn mapped_projects<'text, 'path>(
    folder: &Path,
    file: &SlnLines<'text>,
    configurations: &'path SolutionConfigurations,
) -> Vec<(&'text str, &'path Path)> {
    let declared = file.lines.iter().filter_map(|line| declared_project(line.text));
    let mapped = declared.filter_map(|project| {
        let (path, _) = configurations.mappings().get_key_value(&resolve_path(folder, project.path))?;
        Some((project.identifier.trim().trim_start_matches('{').trim_end_matches('}'), path.as_path()))
    });
    mapped.collect()
}

/// The changing of the lines of one file.
struct SlnWriter<'text, 'file> {
    /// The lines.
    file: &'file SlnLines<'text>,
    /// What they say now.
    current: SolutionConfigurations,
    /// What they are to say.
    wanted: &'file SolutionConfigurations,
    /// What changes in the text.
    edits: TextInsertions<'text>,
}

impl SlnWriter<'_, '_> {
    /// Changes the pairs of the solution where a name is replaced or gone, and returns the lines for those that are new. A file whose names stay as they are
    /// keeps its pairs, also when it does not have every one.
    ///
    /// # Errors
    ///
    /// Returns that the section does not end.
    fn edit_pairs(&mut self) -> Result<Vec<String>, SolutionFileEditError> {
        let configurations = NameChanges::between(self.current.configurations(), self.wanted.configurations());
        let platforms = NameChanges::between(self.current.platforms(), self.wanted.platforms());
        if configurations.is_empty() && platforms.is_empty() {
            return Ok(Vec::new());
        }
        let section = self.file.section(SOLUTION_SECTION)?;
        let mut there: Vec<(String, String)> = Vec::new();
        for (index, line) in section.iter().flat_map(|section| self.file.entries(section)) {
            let Some((configuration, platform)) = parse_pair_line(line) else { continue };
            let after = configurations.name_after(self.current.configurations(), &configuration);
            match after.zip(platforms.name_after(self.current.platforms(), &platform)) {
                None => self.edits.replace(self.file.start_of(index)..self.file.start_of(index.saturating_add(1)), String::new()),
                Some((new_configuration, new_platform)) => {
                    if (new_configuration, new_platform) != (configuration.as_str(), platform.as_str()) {
                        let pair = format!("{new_configuration}|{new_platform}");
                        self.replace_line(index, &format!("{}{pair} = {pair}", indent_of(line)));
                    }
                    there.push((new_configuration.to_owned(), new_platform.to_owned()));
                }
            }
        }
        let is_there =
            |configuration: &str, platform: &str| there.iter().any(|pair| pair.0.eq_ignore_ascii_case(configuration) && pair.1.eq_ignore_ascii_case(platform));
        let is_empty = there.is_empty();
        let new =
            pairs_of(self.wanted).filter(|(configuration, platform)| (is_empty || self.is_new(configuration, platform)) && !is_there(configuration, platform));
        Ok(new.map(|(configuration, platform)| format!("{configuration}|{platform} = {configuration}|{platform}")).collect())
    }

    /// Changes the rules of the projects in `folder` that are mapped, and returns the lines of those that have none yet.
    ///
    /// # Errors
    ///
    /// Returns that the section does not end.
    fn edit_rules(&mut self, folder: &Path) -> Result<Vec<String>, SolutionFileEditError> {
        let section = self.file.section(PROJECT_SECTION)?;
        let indent = section.as_ref().map_or_default(|section| self.file.content_indent(section));
        let mut rules: HashMap<String, Vec<(usize, RuleLine)>> = HashMap::new();
        for (index, line) in section.iter().flat_map(|section| self.file.entries(section)) {
            if let Some(rule) = RuleLine::parse(line) {
                rules.entry(rule.identifier.clone()).or_default().push((index, rule));
            }
        }
        let mut new_lines = Vec::new();
        for (identifier, path) in mapped_projects(folder, self.file, self.wanted) {
            let own = rules.get(&identifier.to_ascii_uppercase()).map_or(&[][..], Vec::as_slice);
            let lines = self.edit_project(identifier, path, own);
            match own.last() {
                Some((last, _)) if !lines.is_empty() => {
                    let indented: Vec<String> = lines.iter().map(|line| format!("{indent}{line}")).collect();
                    self.edits.add_lines(self.file.start_of(last.saturating_add(1)), &indented);
                }
                Some(_) | None => new_lines.extend(lines),
            }
        }
        Ok(new_lines)
    }

    /// Changes `rules`, those of the project at `path` with the identifier `identifier`, and returns the lines that it needs beside them.
    fn edit_project(&mut self, identifier: &str, path: &Path, rules: &[(usize, RuleLine)]) -> Vec<String> {
        let is_gone = |rule: &RuleLine| {
            let is_dropped = |current: &[String], wanted: &[String], name: &str| contains(current, name) && !contains(wanted, name);
            is_dropped(self.current.configurations(), self.wanted.configurations(), &rule.configuration)
                || is_dropped(self.current.platforms(), self.wanted.platforms(), &rule.platform)
        };
        let gone: Vec<usize> = rules.iter().filter(|(_, rule)| rule.kind != RuleLineKind::Other && is_gone(rule)).map(|(index, _)| *index).collect();
        for index in gone {
            self.remove_line(index);
        }
        let mut lines = Vec::new();
        for (configuration, platform) in pairs_of(self.wanted) {
            let is_new = self.is_new(configuration, platform);
            let chosen = self.wanted.mappings().get(path).and_then(|mapping| mapping.selection(configuration, platform).cloned());
            let Some(chosen) = chosen.or_else(|| is_new.then(|| self.wanted.selection_for(path, configuration, platform))) else { continue };
            if is_new || !chosen.is_same_as(&self.current.selection_for(path, configuration, platform)) {
                let of_pair: Vec<(usize, &RuleLine)> =
                    rules.iter().filter(|(_, rule)| rule.is_for(configuration, platform)).map(|(index, rule)| (*index, rule)).collect();
                self.edit_pair(&format!("{{{identifier}}}.{configuration}|{platform}"), &of_pair, &chosen, &mut lines);
            }
        }
        lines
    }

    /// Makes `rules`, those for one pair of the solution, say what `chosen` is, and adds what is missing to `lines`. New lines begin with `key`.
    fn edit_pair(&mut self, key: &str, rules: &[(usize, &RuleLine)], chosen: &ProjectSelection, lines: &mut Vec<String>) {
        let value = format!("{}|{}", chosen.configuration, chosen.platform);
        let of_kind = |kind: RuleLineKind| rules.iter().filter(move |(_, rule)| rule.kind == kind).map(|(index, _)| *index);
        let built_as = format!("{key}.Build.0 = {value}");
        let last_active = of_kind(RuleLineKind::Active).next_back();
        if last_active.is_none() {
            lines.push(format!("{key}.ActiveCfg = {value}"));
        }
        for index in of_kind(RuleLineKind::Active) {
            self.set_value(index, &value);
        }
        for index in of_kind(RuleLineKind::Build) {
            if chosen.is_built { self.set_value(index, &value) } else { self.remove_line(index) }
        }
        if chosen.is_built && of_kind(RuleLineKind::Build).next().is_none() {
            match last_active {
                Some(index) => {
                    let line = format!("{}{built_as}", indent_of(self.file.line(index)));
                    self.edits.add_lines(self.file.start_of(index.saturating_add(1)), &[line]);
                }
                None => lines.push(built_as),
            }
        }
    }

    /// Returns whether the file does not have the pair of `configuration` and `platform` yet, because one of the names is new.
    fn is_new(&self, configuration: &str, platform: &str) -> bool {
        self.current.configuration_named(configuration).is_none() || self.current.platform_named(platform).is_none()
    }

    /// Gives the entry in the line at `index` the value `value`.
    fn set_value(&mut self, index: usize, value: &str) {
        let line = self.file.line(index);
        if let Some((name, written)) = line.split_once('=')
            && written.trim() != value
        {
            self.replace_line(index, &format!("{name}= {value}"));
        }
    }

    /// Puts `new` in the place of the line at `index`, which keeps its ending.
    fn replace_line(&mut self, index: usize, new: &str) {
        let start = self.file.start_of(index);
        self.edits.replace(start..start.saturating_add(self.file.line(index).len()), new.to_owned());
    }

    /// Takes the line at `index` out.
    fn remove_line(&mut self, index: usize) {
        self.edits.replace(self.file.start_of(index)..self.file.start_of(index.saturating_add(1)), String::new());
    }
}

/// Returns every pair of a configuration and a platform of `configurations`.
fn pairs_of(configurations: &SolutionConfigurations) -> impl Iterator<Item = (&str, &str)> {
    let platforms = configurations.platforms();
    configurations.configurations().iter().flat_map(move |configuration| platforms.iter().map(move |platform| (configuration.as_str(), platform.as_str())))
}

#[cfg(test)]
#[path = "../tests/unit/sln_edits.rs"]
mod tests;
