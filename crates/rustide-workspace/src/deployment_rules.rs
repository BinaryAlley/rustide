//! Letting what a solution file says about deploying its projects go with a renamed configuration or platform (BUILDCONFIG-055).

use std::{borrow::Cow, collections::HashMap, path::Path};

use crate::{
    ConfigurationRenames, SolutionConfigurations, SolutionFileEditError,
    sln_edits::mapped_projects,
    sln_lines::{PROJECT_SECTION, SlnLines},
    solution_file::resolve_path,
    text_insertions::TextInsertions,
    xml_elements::{XmlElement, XmlElements},
};

/// What the key of a line of a `.sln` file ends with that says that a project is deployed.
const DEPLOY_KEY: &str = ".Deploy.0";

/// The element of a `.slnx` file that says whether a project is deployed.
const DEPLOY_ELEMENT: &str = "Deploy";

/// The attribute of it with the pairs of the solution that it is for.
const PAIRS_ATTRIBUTE: &str = "Solution";

/// The platform that a `.sln` file writes otherwise than a project file, as each of them writes it.
const ANY_CPU: (&str, &str) = ("Any CPU", "AnyCPU");

/// Returns `text`, that of the `.sln` file in `folder`, with the renamings of `wanted` made in the lines that say what a project that it maps is deployed as.
///
/// # Errors
///
/// Returns that the section with them does not end, or that something else would change.
pub(crate) fn rename_sln_deployment<'text>(folder: &Path, text: &'text str, wanted: &SolutionConfigurations) -> Result<Cow<'text, str>, SolutionFileEditError> {
    let file = SlnLines::of(text);
    let none = ConfigurationRenames::default();
    let projects: HashMap<String, &ConfigurationRenames> = mapped_projects(folder, &file, wanted)
        .into_iter()
        .map(|(identifier, path)| (identifier.to_ascii_uppercase(), wanted.project_renames().get(path).unwrap_or(&none)))
        .collect();
    let section = file.section(PROJECT_SECTION)?;
    let mut edits = TextInsertions::new(text);
    let mut changed = 0_usize;
    for (index, line) in section.iter().flat_map(|section| file.entries(section)) {
        if let Some(new) = renamed_line(line, wanted.renames(), &projects) {
            let start = file.start_of(index);
            edits.replace(start..start.saturating_add(line.len()), new);
            changed = changed.saturating_add(1);
        }
    }
    if changed == 0 {
        return Ok(Cow::Borrowed(text));
    }
    let edited = edits.finish();
    let read = SlnLines::of(&edited);
    let is_same = |(old, new): (&str, &str)| old == new || (deployed_pair(old).is_some() && deployed_pair(new).is_some());
    let is_kept = read.lines.len() == file.lines.len() && file.lines.iter().zip(&read.lines).all(|(old, new)| is_same((old.text, new.text)));
    if is_kept { Ok(Cow::Owned(edited)) } else { Err(SolutionFileEditError::WouldLose) }
}

/// Returns `text`, that of the `.slnx` file in `folder`, with the renamings of `wanted` made in the rules that say whether a project that it maps is deployed.
///
/// # Errors
///
/// Returns that something else would change.
pub(crate) fn rename_slnx_deployment<'text>(
    folder: &Path,
    text: &'text str,
    wanted: &SolutionConfigurations,
) -> Result<Cow<'text, str>, SolutionFileEditError> {
    let file = XmlElements::of(text);
    let mut edits = TextInsertions::new(text);
    let is_mapped = |index: usize| file.attribute(index, "Path").is_some_and(|path| wanted.mappings().contains_key(&resolve_path(folder, &path)));
    let projects = file.all().filter(|(index, element)| element.name == "Project" && is_mapped(*index));
    for (rule, _) in projects.flat_map(|(project, _)| file.children(project)).filter(|(_, element)| is_deployment(element)) {
        let pairs = file.attribute(rule, PAIRS_ATTRIBUTE);
        if let Some(new) =
            pairs.and_then(|pairs| renamed_pair(&pairs, |name| new_name(wanted.renames(), true, name), |name| new_name(wanted.renames(), false, name)))
        {
            file.set_attribute(&mut edits, rule, PAIRS_ATTRIBUTE, &new);
        }
    }
    let edited = edits.finish();
    if edited == text {
        return Ok(Cow::Borrowed(text));
    }
    let is_kept = file.is_same_without(&XmlElements::of(&edited), PAIRS_ATTRIBUTE, is_deployment);
    if is_kept { Ok(Cow::Owned(edited)) } else { Err(SolutionFileEditError::WouldLose) }
}

/// Returns whether `element` says whether a project is deployed.
fn is_deployment(element: &XmlElement) -> bool {
    element.name == DEPLOY_ELEMENT
}

/// Returns the identifier and the pair of the solution that `line` of a `.sln` file is about, or `None` when it does not say that a project is deployed.
fn deployed_pair(line: &str) -> Option<(&str, &str)> {
    let (key, _) = line.split_once('=')?;
    let (identifier, rest) = key.trim().split_once('.')?;
    let pair = rest.strip_suffix(DEPLOY_KEY).filter(|pair| pair.contains('|'))?;
    Some((identifier.trim_start_matches('{').trim_end_matches('}'), pair))
}

/// Returns `line` of a `.sln` file with the renamings `solution` of the solution and those of its project in `projects`, or `None` when it stays as it is.
fn renamed_line(line: &str, solution: &ConfigurationRenames, projects: &HashMap<String, &ConfigurationRenames>) -> Option<String> {
    let (identifier, pair) = deployed_pair(line)?;
    let project = projects.get(&identifier.to_ascii_uppercase())?;
    let (key, value) = line.split_once('=')?;
    let new_pair = renamed_pair(pair, |name| new_name(solution, true, name), |name| new_name(solution, false, name));
    let new_value = renamed_pair(value, |name| new_name(project, true, name), |name| new_project_platform(project, name));
    if new_pair.is_none() && new_value.is_none() {
        return None;
    }
    let new_key = new_pair.map_or_else(|| key.to_owned(), |new| key.replacen(pair, &new, 1));
    Some(format!("{new_key}={}", new_value.as_deref().unwrap_or(value)))
}

/// Returns `pair`, a configuration and a platform, with what `configuration` and `platform` make of them, or `None` when both stay. The spaces around them
/// stay.
fn renamed_pair<'new>(pair: &str, configuration: impl Fn(&str) -> Option<&'new str>, platform: impl Fn(&str) -> Option<&'new str>) -> Option<String> {
    let (first, second) = pair.split_once('|')?;
    let (new_first, new_second) = (configuration(first.trim()), platform(second.trim()));
    if new_first.is_none() && new_second.is_none() {
        return None;
    }
    let written = |old: &str, new: Option<&str>| new.map_or_else(|| old.to_owned(), |new| old.replacen(old.trim(), new, 1));
    Some(format!("{}|{}", written(first, new_first), written(second, new_second)))
}

/// Returns the new name of `name` in `renames`, a configuration if it `is_configuration` and otherwise a platform.
fn new_name<'renames>(renames: &'renames ConfigurationRenames, is_configuration: bool, name: &str) -> Option<&'renames str> {
    if is_configuration { renames.configurations.new_name(name) } else { renames.platforms.new_name(name) }
}

/// Returns the new name of the platform `name` of a project with the renamings `renames`, both as a `.sln` file writes them.
fn new_project_platform<'renames>(renames: &'renames ConfigurationRenames, name: &str) -> Option<&'renames str> {
    let (in_solution, in_project) = ANY_CPU;
    let as_project = if name.eq_ignore_ascii_case(in_solution) { in_project } else { name };
    let new = new_name(renames, false, name).or_else(|| new_name(renames, false, as_project))?;
    Some(if new.eq_ignore_ascii_case(in_project) { in_solution } else { new })
}

#[cfg(test)]
#[path = "../tests/unit/deployment_rules.rs"]
mod tests;
