//! Changing solution files, keeping everything else in them as it is (BUILDCONFIG-050).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use quick_xml::escape::unescape;
use rustide_platform::normalize_lexically;

use crate::{
    SolutionConfigurations, SolutionFileEditError,
    solution_file::resolve_path,
    text_lines::{TextLines, attribute_of, escape_xml, indent_of},
};

/// Returns the text of the solution file at `path`, which `text` is, with its configurations, platforms and mappings set as `configurations` says. A project
/// that has no mapping there keeps what the file says about it, or loses it in a `.sln` file, whose mappings are written anew.
///
/// # Errors
///
/// Returns why the file cannot be changed.
pub fn edit_solution_file(path: &Path, text: &str, configurations: &SolutionConfigurations) -> Result<String, SolutionFileEditError> {
    let is_xml = path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension.eq_ignore_ascii_case("slnx"));
    if is_xml { Ok(edit_slnx(path, text, configurations)) } else { edit_sln(path, text, configurations) }
}

/// Returns the paths of the projects that `configurations` maps, by their normalized form.
fn mapped_projects(configurations: &SolutionConfigurations) -> HashMap<PathBuf, &Path> {
    configurations.mappings().keys().map(|path| (normalize_lexically(path), path.as_path())).collect()
}

/// Returns the text of the `.sln` file at `path` with its configuration sections rewritten.
fn edit_sln(path: &Path, text: &str, configurations: &SolutionConfigurations) -> Result<String, SolutionFileEditError> {
    let parsed = TextLines::of(text);
    let projects = sln_projects(parsed.lines());
    let mut lines = parsed.to_owned_lines();
    replace_section(&mut lines, "SolutionConfigurationPlatforms", section_lines(configurations))?;
    replace_section(&mut lines, "ProjectConfigurationPlatforms", sln_mapping_lines(path, configurations, &projects))?;
    Ok(parsed.join(&lines))
}

/// A project declaration of a `.sln` file: its identifier and its path.
struct SlnProject {
    /// The identifier, without braces, in upper case.
    identifier: String,
    /// The path of the project file, as the solution file writes it.
    path: PathBuf,
}

/// Returns the project declarations of `lines`, in order.
fn sln_projects(lines: &[&str]) -> Vec<SlnProject> {
    let mut projects = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if !trimmed.starts_with("Project(") {
            continue;
        }
        let quoted: Vec<&str> = trimmed.split('"').skip(1).step_by(2).collect();
        if let [_, _, relative_path, identifier] = quoted.as_slice() {
            let identifier = identifier.trim().trim_start_matches('{').trim_end_matches('}').to_ascii_uppercase();
            projects.push(SlnProject { identifier, path: PathBuf::from(relative_path) });
        }
    }
    projects
}

/// Returns the lines inside the solution configuration section.
fn section_lines(configurations: &SolutionConfigurations) -> Vec<String> {
    let mut lines = Vec::new();
    for configuration in configurations.configurations() {
        for platform in configurations.platforms() {
            lines.push(format!("\t\t{configuration}|{platform} = {configuration}|{platform}"));
        }
    }
    lines
}

/// Returns the lines inside the project configuration section of the `.sln` file at `path`.
fn sln_mapping_lines(path: &Path, configurations: &SolutionConfigurations, projects: &[SlnProject]) -> Vec<String> {
    let mut lines = Vec::new();
    let solution_folder = path.parent().unwrap_or_else(|| Path::new(""));
    let mapped = mapped_projects(configurations);
    for project in projects {
        let Some(known) = mapped.get(&normalize_lexically(&solution_folder.join(&project.path))) else { continue };
        for configuration in configurations.configurations() {
            for platform in configurations.platforms() {
                let selection = configurations.selection_for(known, configuration, platform);
                let pair = format!("{}|{}", selection.configuration, selection.platform);
                lines.push(format!("\t\t{{{}}}.{configuration}|{platform}.ActiveCfg = {pair}", project.identifier));
                if selection.is_built {
                    lines.push(format!("\t\t{{{}}}.{configuration}|{platform}.Build.0 = {pair}", project.identifier));
                }
            }
        }
    }
    lines
}

/// Replaces the lines inside the global section with header `header`, or adds the section before `EndGlobal` when it is missing.
fn replace_section(lines: &mut Vec<String>, header: &'static str, content: Vec<String>) -> Result<(), SolutionFileEditError> {
    let start = lines.iter().position(|line| line.trim().starts_with(&format!("GlobalSection({header})")));
    if let Some(start) = start {
        let end = lines.iter().enumerate().skip(start.saturating_add(1)).find(|(_, line)| line.trim() == "EndGlobalSection").map(|(index, _)| index);
        let Some(end) = end else { return Err(SolutionFileEditError::SectionWithoutEnd { header }) };
        let header_line = lines.get(start).cloned().unwrap_or_default();
        let comments: Vec<String> = lines
            .get(start.saturating_add(1)..end)
            .into_iter()
            .flatten()
            .filter(|line| line.trim_start().starts_with('#') || line.trim_start().starts_with(';'))
            .cloned()
            .collect();
        lines.splice(start..=end, [header_line].into_iter().chain(comments).chain(content).chain(["\tEndGlobalSection".to_owned()]));
    } else {
        let mut added = vec![format!("\tGlobalSection({header}) = preSolution")];
        added.extend(content);
        added.push("\tEndGlobalSection".to_owned());
        match lines.iter().position(|line| line.trim() == "EndGlobal") {
            Some(end) => {
                lines.splice(end..end, added);
            }
            None => lines.extend(added),
        }
    }
    Ok(())
}

/// Returns the text of the `.slnx` file at `path` with its configurations and project mappings rewritten.
fn edit_slnx(path: &Path, text: &str, configurations: &SolutionConfigurations) -> String {
    let parsed = TextLines::of(text);
    let mut lines = parsed.to_owned_lines();
    rewrite_slnx_configurations(&mut lines, configurations);
    rewrite_slnx_projects(path, &mut lines, configurations);
    parsed.join(&lines)
}

/// Replaces or adds the `<Configurations>` element of a `.slnx` file, with the names of `configurations`.
fn rewrite_slnx_configurations(lines: &mut Vec<String>, configurations: &SolutionConfigurations) {
    let indent = lines
        .iter()
        .find(|line| line.trim_start().starts_with("<Project") || line.trim_start().starts_with("<Folder"))
        .map_or_else(String::new, |line| indent_of(line));
    let mut generated = vec![format!("{indent}<Configurations>")];
    let child = format!("{indent}  ");
    for configuration in configurations.configurations() {
        generated.push(format!("{child}<BuildType Name=\"{}\" />", escape_xml(configuration)));
    }
    for platform in configurations.platforms() {
        generated.push(format!("{child}<Platform Name=\"{}\" />", escape_xml(platform)));
    }
    generated.push(format!("{indent}</Configurations>"));
    if let Some(start) = lines.iter().position(|line| line.trim_start().starts_with("<Configurations")) {
        if lines.get(start).is_some_and(|line| line.contains("</Configurations>")) {
            lines.splice(start..=start, generated);
            return;
        }
        let end = lines.iter().enumerate().skip(start.saturating_add(1)).find(|(_, line)| line.contains("</Configurations>")).map(|(index, _)| index);
        if let Some(end) = end {
            lines.splice(start..=end, generated);
        } else {
            lines.splice(start..start, generated);
        }
        return;
    }
    let insertion = lines
        .iter()
        .position(|line| line.trim_start().starts_with("<Project") || line.trim_start().starts_with("<Folder"))
        .or_else(|| lines.iter().position(|line| line.contains("</Solution>")))
        .unwrap_or(lines.len());
    lines.splice(insertion..insertion, generated);
}

/// Rewrites the mapping children of every `<Project>` element whose project `configurations` maps.
fn rewrite_slnx_projects(path: &Path, lines: &mut Vec<String>, configurations: &SolutionConfigurations) {
    let solution_folder = path.parent().unwrap_or_else(|| Path::new(""));
    let mapped = mapped_projects(configurations);
    let mut index = 0;
    while index < lines.len() {
        let line = lines.get(index).cloned().unwrap_or_default();
        if !line.trim_start().starts_with("<Project") {
            index += 1;
            continue;
        }
        let written_path = attribute_of(&line, "Path");
        let Some(relative_path) = written_path.as_deref().and_then(|written| unescape(written).ok()) else {
            index += 1;
            continue;
        };
        let Some(project) = mapped.get(&resolve_path(solution_folder, &relative_path)) else {
            index += 1;
            continue;
        };
        let children = slnx_mapping_lines(configurations, project);
        if line.trim_end().ends_with("/>") {
            if children.is_empty() {
                index += 1;
                continue;
            }
            let indent = indent_of(&line);
            let opened = format!("{}>", line.trim_end().trim_end_matches("/>").trim_end());
            let mut replacement = vec![opened];
            replacement.extend(children.into_iter().map(|child| format!("{indent}  {child}")));
            replacement.push(format!("{indent}</Project>"));
            lines.splice(index..=index, replacement);
            index += 1;
            continue;
        }
        let end = lines
            .iter()
            .enumerate()
            .skip(index.saturating_add(1))
            .find(|(_, candidate)| candidate.trim_start().starts_with("</Project>"))
            .map(|(position, _)| position);
        if let Some(end) = end {
            let indent = format!("{}  ", indent_of(&line));
            let replacement: Vec<String> = children.into_iter().map(|child| format!("{indent}{child}")).collect();
            lines.splice(index.saturating_add(1)..end, replacement);
        }
        index += 1;
    }
}

/// Returns whether `platform` is the one that a build takes of a project without a rule, in the spelling of solutions or of projects.
fn is_any_cpu(platform: &str) -> bool {
    platform.eq_ignore_ascii_case("Any CPU") || platform.eq_ignore_ascii_case("AnyCPU")
}

/// Returns the mapping elements of the project at `project` in a `.slnx` file, including only those that a build needs. Without one it takes the configuration
/// of the solution's name and the platform Any CPU, whatever the platform of the solution is.
fn slnx_mapping_lines(configurations: &SolutionConfigurations, project: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    for configuration in configurations.configurations() {
        for platform in configurations.platforms() {
            let selection = configurations.selection_for(project, configuration, platform);
            let pair = format!("{configuration}|{platform}");
            if !selection.configuration.eq_ignore_ascii_case(configuration) {
                lines.push(format!("<BuildType Solution=\"{}\" Project=\"{}\" />", escape_xml(&pair), escape_xml(&selection.configuration)));
            }
            if !selection.platform.eq_ignore_ascii_case(platform) || !is_any_cpu(platform) {
                lines.push(format!("<Platform Solution=\"{}\" Project=\"{}\" />", escape_xml(&pair), escape_xml(&selection.platform)));
            }
            if !selection.is_built {
                lines.push(format!("<Build Solution=\"{}\" Project=\"false\" />", escape_xml(&pair)));
            }
        }
    }
    lines
}

#[cfg(test)]
#[path = "../tests/unit/solution_file_edits.rs"]
mod tests;
