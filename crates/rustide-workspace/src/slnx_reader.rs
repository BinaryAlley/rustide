//! Reading the XML solution format, `.slnx`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

use crate::{
    ProjectMapping, ProjectSelection, SolutionConfigurations, SolutionEntry,
    solution_configurations::pattern_matches,
    solution_file::{file_stem_text, resolve_path},
};

/// Returns the entries and configurations of the `.slnx` text `text`, resolving paths against `folder`.
///
/// Folders are written as `<Folder Name="/a/b/">` with their projects and files inside; projects outside any folder
/// are `<Project Path="...">` directly under `<Solution>`.
#[expect(clippy::too_many_lines, reason = "the events of one XML document are handled together, in document order")]
pub(crate) fn read_slnx_with_configurations(folder: &Path, text: &str) -> Result<(Vec<SolutionEntry>, SolutionConfigurations), String> {
    let mut reader = Reader::from_str(text);
    let mut entries = Vec::new();
    let mut current_folder: Vec<String> = Vec::new();
    let mut has_solution_element = false;
    let mut configurations: Vec<String> = Vec::new();
    let mut platforms: Vec<String> = Vec::new();
    let mut is_in_configurations = false;
    let mut project_paths: Vec<PathBuf> = Vec::new();
    let mut current_project: Option<PathBuf> = None;
    let mut rules: HashMap<PathBuf, Vec<SlnxRule>> = HashMap::new();
    loop {
        let event = reader.read_event().map_err(|error| format!("at byte {}: {error}", reader.error_position()))?;
        match event {
            Event::Start(element) => {
                has_solution_element |= element.name().as_ref() == b"Solution";
                if element.name().as_ref() == b"Folder" {
                    current_folder = folder_segments(&attribute(&element, b"Name")?.unwrap_or_default());
                    ensure_folder(&mut entries, &current_folder);
                } else if element.name().as_ref() == b"Configurations" {
                    is_in_configurations = true;
                } else if element.name().as_ref() == b"Project" {
                    if let Some(relative_path) = attribute(&element, b"Path")? {
                        let path = resolve_path(folder, &relative_path);
                        project_paths.push(path.clone());
                        let name = file_stem_text(&path);
                        SolutionEntry::insert(&mut entries, &current_folder, SolutionEntry::Project { name, path: path.clone() });
                        current_project = Some(path);
                    }
                } else if element.name().as_ref() == b"BuildType" && is_in_configurations {
                    if let Some(name) = attribute(&element, b"Name")? {
                        push_unique(&mut configurations, &name);
                    }
                } else if element.name().as_ref() == b"Platform" && is_in_configurations {
                    if let Some(name) = attribute(&element, b"Name")? {
                        push_unique(&mut platforms, &name);
                    }
                } else if let Some(path) = &current_project {
                    read_rule(&element, path, &mut rules)?;
                }
            }
            Event::Empty(element) => {
                has_solution_element |= element.name().as_ref() == b"Solution";
                if element.name().as_ref() == b"Folder" {
                    ensure_folder(&mut entries, &folder_segments(&attribute(&element, b"Name")?.unwrap_or_default()));
                } else if element.name().as_ref() == b"BuildType" && is_in_configurations {
                    if let Some(name) = attribute(&element, b"Name")? {
                        push_unique(&mut configurations, &name);
                    }
                } else if element.name().as_ref() == b"Platform" && is_in_configurations {
                    if let Some(name) = attribute(&element, b"Name")? {
                        push_unique(&mut platforms, &name);
                    }
                } else if element.name().as_ref() == b"Project" {
                    if let Some(relative_path) = attribute(&element, b"Path")? {
                        let path = resolve_path(folder, &relative_path);
                        project_paths.push(path.clone());
                        let name = file_stem_text(&path);
                        SolutionEntry::insert(&mut entries, &current_folder, SolutionEntry::Project { name, path });
                    }
                } else if let Some(path) = &current_project {
                    read_rule(&element, path, &mut rules)?;
                } else {
                    add_element(folder, &element, &current_folder, &mut entries)?;
                }
            }
            Event::End(element) => match element.name().as_ref() {
                b"Folder" => current_folder.clear(),
                b"Configurations" => is_in_configurations = false,
                b"Project" => current_project = None,
                _ => {}
            },
            Event::Eof => break,
            Event::Text(_) | Event::CData(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::GeneralRef(_) => {}
        }
    }
    if !has_solution_element {
        return Err("there is no <Solution> element".to_owned());
    }
    let mappings = mappings_of(&project_paths, &configurations, &platforms, &rules);
    Ok((entries, SolutionConfigurations::new(configurations, platforms, mappings)))
}

/// Returns the entries of the `.slnx` text `text`, resolving paths against `folder`.
#[cfg(test)]
pub(crate) fn read_slnx(folder: &Path, text: &str) -> Result<Vec<SolutionEntry>, String> {
    read_slnx_with_configurations(folder, text).map(|(entries, _)| entries)
}

/// One mapping rule inside a `<Project>` element of a `.slnx` file.
struct SlnxRule {
    /// What the rule sets.
    kind: RuleKind,
    /// The solution pair pattern the rule applies to, such as `Release|*`; `None` for every pair.
    solution: Option<String>,
    /// The project's value that the rule sets.
    project: Option<String>,
}

/// What a rule inside a `<Project>` element sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuleKind {
    /// The project's configuration.
    Configuration,
    /// The project's platform.
    Platform,
    /// Whether the project takes part in a build.
    Build,
}

/// Adds the rule that `element` holds to `rules` for the project at `path`, when it is one.
fn read_rule(element: &BytesStart<'_>, path: &Path, rules: &mut HashMap<PathBuf, Vec<SlnxRule>>) -> Result<(), String> {
    let kind = match element.name().as_ref() {
        b"BuildType" => RuleKind::Configuration,
        b"Platform" => RuleKind::Platform,
        b"Build" => RuleKind::Build,
        _ => return Ok(()),
    };
    let rule = SlnxRule { kind, solution: attribute(element, b"Solution")?, project: attribute(element, b"Project")? };
    rules.entry(path.to_path_buf()).or_default().push(rule);
    Ok(())
}

/// Returns how each project in `project_paths` is built for each solution pair.
fn mappings_of(
    project_paths: &[PathBuf],
    configurations: &[String],
    platforms: &[String],
    rules: &HashMap<PathBuf, Vec<SlnxRule>>,
) -> HashMap<PathBuf, ProjectMapping> {
    let defaults = SolutionConfigurations::new(Vec::new(), Vec::new(), HashMap::new());
    let (configurations, platforms) = if configurations.is_empty() || platforms.is_empty() {
        (defaults.configurations().to_vec(), defaults.platforms().to_vec())
    } else {
        (configurations.to_vec(), platforms.to_vec())
    };
    let mut mappings = HashMap::new();
    for path in project_paths {
        let Some(project_rules) = rules.get(path) else { continue };
        let mut mapping = ProjectMapping::default();
        for configuration in &configurations {
            for platform in &platforms {
                let pair = (configuration.clone(), platform.clone());
                let mut selection = ProjectSelection { configuration: pair.0.clone(), platform: pair.1.clone(), is_built: true };
                for rule in project_rules {
                    if !pattern_matches(rule.solution.as_deref(), &pair) {
                        continue;
                    }
                    match rule.kind {
                        RuleKind::Configuration => {
                            if let Some(value) = rule.project.as_deref().map(str::trim).filter(|value| !value.is_empty() && *value != "*") {
                                value.clone_into(&mut selection.configuration);
                            }
                        }
                        RuleKind::Platform => {
                            if let Some(value) = rule.project.as_deref().map(str::trim).filter(|value| !value.is_empty() && *value != "*") {
                                value.clone_into(&mut selection.platform);
                            }
                        }
                        RuleKind::Build => {
                            selection.is_built = rule.project.as_deref().is_none_or(|value| !value.trim().eq_ignore_ascii_case("false"));
                        }
                    }
                }
                mapping.insert(configuration, platform, selection);
            }
        }
        mappings.insert(path.clone(), mapping);
    }
    mappings
}

/// Adds `name` to `names` unless it is empty or already there ignoring case.
fn push_unique(names: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if !name.is_empty() && !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
        names.push(name.to_owned());
    }
}

/// Adds the project or file that `element` describes, if it is one, inside the solution folder `current_folder`.
fn add_element(folder: &Path, element: &BytesStart<'_>, current_folder: &[String], entries: &mut Vec<SolutionEntry>) -> Result<(), String> {
    let entry = match element.name().as_ref() {
        b"Project" => attribute(element, b"Path")?.map(|relative_path| {
            let path = resolve_path(folder, &relative_path);
            SolutionEntry::Project { name: file_stem_text(&path), path }
        }),
        b"File" => attribute(element, b"Path")?.map(|relative_path| SolutionEntry::File { path: resolve_path(folder, &relative_path) }),
        _ => None,
    };
    if let Some(entry) = entry {
        SolutionEntry::insert(entries, current_folder, entry);
    }
    Ok(())
}

/// Makes sure the solution folder at `folder_path` exists, even when it holds nothing.
fn ensure_folder(entries: &mut Vec<SolutionEntry>, folder_path: &[String]) {
    let Some((last, parents)) = folder_path.split_last() else {
        return;
    };
    let mut level = &mut *entries;
    for segment in parents {
        let index = folder_index(level, segment);
        match level.get_mut(index) {
            Some(SolutionEntry::Folder { entries: inner, .. }) => level = inner,
            Some(SolutionEntry::Project { .. } | SolutionEntry::File { .. }) | None => return,
        }
    }
    folder_index(level, last);
}

/// Returns the index of the solution folder `name` in `entries`, adding it when it is missing.
fn folder_index(entries: &mut Vec<SolutionEntry>, name: &str) -> usize {
    entries.iter().position(|entry| matches!(entry, SolutionEntry::Folder { name: existing, .. } if existing == name)).unwrap_or_else(|| {
        entries.push(SolutionEntry::Folder { name: name.to_owned(), entries: Vec::new() });
        entries.len().saturating_sub(1)
    })
}

/// Returns the folder names in a folder path such as `/src/tools/`.
pub(crate) fn folder_segments(folder_name: &str) -> Vec<String> {
    folder_name.split('/').filter(|segment| !segment.is_empty()).map(str::to_owned).collect()
}

/// Returns the value of the attribute `name` of `element`, or `None` when it has none.
pub(crate) fn attribute(element: &BytesStart<'_>, name: &[u8]) -> Result<Option<String>, String> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        if attribute.key.as_ref() == name {
            let value = attribute.normalized_value(XmlVersion::Implicit1_0).map_err(|error| error.to_string())?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "../tests/unit/slnx_reader.rs"]
mod tests;
