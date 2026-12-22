//! Changing the configuration sections of solution files and the configuration names of project files, keeping everything else as it is
//! (BUILDCONFIG-050).

use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use crate::configuration_model::{ConfigurationModel, ModelProject};

/// A text split into lines without their endings, with how it ends its lines and whether it ends with one.
struct TextLines<'text> {
    /// The lines, without `\r` or `\n`.
    lines: Vec<&'text str>,
    /// Whether the text writes `\r\n`.
    is_crlf: bool,
    /// Whether the text ends with a line ending.
    has_trailing_newline: bool,
}

impl<'text> TextLines<'text> {
    /// Splits `text`.
    fn of(text: &'text str) -> Self {
        let is_crlf = text.contains("\r\n");
        let has_trailing_newline = text.ends_with('\n');
        let mut lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
        if has_trailing_newline {
            lines.pop();
        }
        Self { lines, is_crlf, has_trailing_newline }
    }

    /// Joins `lines` the way the original text was written.
    fn join(&self, lines: &[String]) -> String {
        let ending = if self.is_crlf { "\r\n" } else { "\n" };
        let mut joined = lines.join(ending);
        if self.has_trailing_newline {
            joined.push_str(ending);
        }
        joined
    }
}

/// Returns the text of the solution file at `path`, which `text` is, with its configurations, platforms and mappings set as `model` says.
///
/// # Errors
///
/// Returns why the file cannot be changed, in a sentence for the user.
pub(crate) fn edit_solution_file(path: &Path, text: &str, model: &ConfigurationModel) -> Result<String, String> {
    let is_xml = path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extension.eq_ignore_ascii_case("slnx"));
    if is_xml { Ok(edit_slnx(path, text, model)) } else { edit_sln(text, model) }
}

/// Returns the text of a `.sln` file with its configuration sections rewritten.
fn edit_sln(text: &str, model: &ConfigurationModel) -> Result<String, String> {
    let parsed = TextLines::of(text);
    let projects = sln_projects(&parsed.lines);
    let mut lines: Vec<String> = parsed.lines.iter().map(|line| (*line).to_owned()).collect();
    let solution_section = section_lines(&model.configurations, &model.platforms, model, &projects);
    replace_section(&mut lines, "SolutionConfigurationPlatforms", solution_section)?;
    let mapping_lines = sln_mapping_lines(model, &projects);
    replace_section(&mut lines, "ProjectConfigurationPlatforms", mapping_lines)?;
    Ok(parsed.join(&lines))
}

/// A project declaration of a `.sln` file: its identifier and its absolute path.
struct SlnProject {
    /// The identifier, without braces, in upper case.
    identifier: String,
    /// The absolute path of the project file.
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

/// Returns the lines inside a solution configuration section.
fn section_lines(configurations: &[String], platforms: &[String], _model: &ConfigurationModel, _projects: &[SlnProject]) -> Vec<String> {
    let mut lines = Vec::new();
    for configuration in configurations {
        for platform in platforms {
            lines.push(format!("\t\t{configuration}|{platform} = {configuration}|{platform}"));
        }
    }
    lines
}

/// Returns the lines inside a project configuration section.
fn sln_mapping_lines(model: &ConfigurationModel, projects: &[SlnProject]) -> Vec<String> {
    let mut lines = Vec::new();
    let solution_folder = model.solution_path.parent().unwrap_or_else(|| Path::new(""));
    for project in projects {
        let path = normalize(&solution_folder.join(&project.path));
        let Some(known) = model.projects.iter().find(|known| normalize(&known.path) == path) else { continue };
        for configuration in &model.configurations {
            for platform in &model.platforms {
                let selection = model.selection_for_pair(&known.path, configuration, platform);
                let mapped = format!("{}|{}", selection.configuration, selection.platform);
                lines.push(format!("\t\t{{{}}}.{configuration}|{platform}.ActiveCfg = {mapped}", project.identifier));
                if selection.is_built {
                    lines.push(format!("\t\t{{{}}}.{configuration}|{platform}.Build.0 = {mapped}", project.identifier));
                }
            }
        }
    }
    lines
}

/// Replaces the lines inside the global section with header `header`, or adds the section before `EndGlobal` when it is missing.
fn replace_section(lines: &mut Vec<String>, header: &str, content: Vec<String>) -> Result<(), String> {
    let start = lines.iter().position(|line| line.trim().starts_with(&format!("GlobalSection({header})")));
    if let Some(start) = start {
        let end = lines.iter().enumerate().skip(start.saturating_add(1)).find(|(_, line)| line.trim() == "EndGlobalSection").map(|(index, _)| index);
        let Some(end) = end else { return Err(format!("the section {header} has no end.")) };
        let header_line = lines.get(start).cloned().unwrap_or_default();
        let comments: Vec<String> = lines
            .get(start.saturating_add(1)..end)
            .into_iter()
            .flatten()
            .filter(|line| line.trim_start().starts_with('#') || line.trim_start().starts_with(';'))
            .cloned()
            .collect();
        lines.splice(start..=end, [header_line].into_iter().chain(comments).chain(content).chain(["	EndGlobalSection".to_owned()]));
    } else {
        let body = format!("GlobalSection({header}) = preSolution");
        let mut added = vec![format!("\t{body}")];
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

/// Returns `path` in the normalized form that the platform uses.
fn normalize(path: &Path) -> PathBuf {
    rustide_platform::normalize_lexically(path)
}

/// Returns the text of a `.slnx` file with its configurations and project mappings rewritten.
fn edit_slnx(path: &Path, text: &str, model: &ConfigurationModel) -> String {
    let parsed = TextLines::of(text);
    let mut lines: Vec<String> = parsed.lines.iter().map(|line| (*line).to_owned()).collect();
    rewrite_slnx_configurations(&mut lines, model);
    rewrite_slnx_projects(path, &mut lines, model);
    parsed.join(&lines)
}

/// Replaces or adds the `<Configurations>` element of a `.slnx` file, with `model`'s names.
fn rewrite_slnx_configurations(lines: &mut Vec<String>, model: &ConfigurationModel) {
    let indent = lines
        .iter()
        .find(|line| line.trim_start().starts_with("<Project") || line.trim_start().starts_with("<Folder"))
        .map_or_else(String::new, |line| indent_of(line));
    let mut generated = vec![format!("{indent}<Configurations>")];
    let child = format!("{indent}  ");
    for configuration in &model.configurations {
        generated.push(format!("{child}<BuildType Name=\"{}\" />", escape_xml(configuration)));
    }
    for platform in &model.platforms {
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

/// Rewrites the mapping children of every `<Project>` element whose project `model` knows.
fn rewrite_slnx_projects(path: &Path, lines: &mut Vec<String>, model: &ConfigurationModel) {
    let solution_folder = path.parent().unwrap_or_else(|| Path::new(""));
    let mut index = 0;
    while index < lines.len() {
        let line = lines.get(index).cloned().unwrap_or_default();
        if !line.trim_start().starts_with("<Project") {
            index += 1;
            continue;
        }
        let Some(relative_path) = attribute_of(&line, "Path") else {
            index += 1;
            continue;
        };
        let project_path = normalize(&solution_folder.join(relative_path.replace(['\\', '/'], MAIN_SEPARATOR_STR)));
        let Some(project) = model.projects.iter().find(|project| normalize(&project.path) == project_path) else {
            index += 1;
            continue;
        };
        let children = slnx_mapping_lines(model, project);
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

/// Returns the mapping elements of one project in a `.slnx` file, including only those pairs that differ from the same names.
fn slnx_mapping_lines(model: &ConfigurationModel, project: &ModelProject) -> Vec<String> {
    let mut lines = Vec::new();
    for configuration in &model.configurations {
        for platform in &model.platforms {
            let selection = model.selection_for_pair(&project.path, configuration, platform);
            let pair = format!("{configuration}|{platform}");
            if !selection.configuration.eq_ignore_ascii_case(configuration) {
                lines.push(format!("<BuildType Solution=\"{}\" Project=\"{}\" />", escape_xml(&pair), escape_xml(&selection.configuration)));
            }
            if !selection.platform.eq_ignore_ascii_case(platform) {
                lines.push(format!("<Platform Solution=\"{}\" Project=\"{}\" />", escape_xml(&pair), escape_xml(&selection.platform)));
            }
            if !selection.is_built {
                lines.push(format!("<Build Solution=\"{}\" Project=\"false\" />", escape_xml(&pair)));
            }
        }
    }
    lines
}

/// Returns the indentation of `line`.
fn indent_of(line: &str) -> String {
    line.chars().take_while(|character| character.is_whitespace()).collect()
}

/// Returns the value of the attribute `name` in `line`, when the line holds one.
fn attribute_of(line: &str, name: &str) -> Option<String> {
    let marker = format!("{name}=\"");
    let start = line.find(&marker)?.saturating_add(marker.len());
    let rest = line.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end).map(str::to_owned)
}

/// Returns `text` for an XML attribute value.
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Returns the text of the project file at `path`, which `text` is, with the project's configurations and platforms set as `project` says. A new
/// configuration copies the settings of the one it was copied from.
pub(crate) fn edit_project_file(text: &str, project: &ModelProject) -> String {
    if !project.is_dirty() {
        return text.to_owned();
    }
    let parsed = TextLines::of(text);
    let mut lines: Vec<String> = parsed.lines.iter().map(|line| (*line).to_owned()).collect();
    let mut added_copies: Vec<String> = Vec::new();
    for copied in &project.copied_configurations {
        if let Some(source) = &copied.copied_from {
            for block in conditioned_group_copies(&lines, source, &copied.name, Axis::Configuration) {
                added_copies.extend(block);
            }
        }
    }
    for copied in &project.copied_platforms {
        if let Some(source) = &copied.copied_from {
            for block in conditioned_group_copies(&lines, source, &copied.name, Axis::Platform) {
                added_copies.extend(block);
            }
        }
    }
    let configuration_text = project.own.configurations().join(";");
    let platform_text = project.own.platforms().join(";");
    let is_property_updated = update_property(&mut lines, "Configurations", &configuration_text);
    let is_platforms_updated = update_property(&mut lines, "Platforms", &platform_text);
    let mut inserted = Vec::new();
    if !is_property_updated {
        inserted.push(format!("<Configurations>{}</Configurations>", escape_xml(&configuration_text)));
    }
    if !is_platforms_updated {
        inserted.push(format!("<Platforms>{}</Platforms>", escape_xml(&platform_text)));
    }
    if !inserted.is_empty() {
        insert_into_first_property_group(&mut lines, &inserted);
    }
    if !added_copies.is_empty() {
        let closing = lines.iter().rposition(|line| line.trim() == "</Project>").unwrap_or(lines.len());
        lines.splice(closing..closing, added_copies);
    }
    parsed.join(&lines)
}

/// Which part of a condition names the value being copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    /// The configuration.
    Configuration,
    /// The platform.
    Platform,
}

/// Returns copies of every `PropertyGroup` whose condition names `source` on `axis`, with the condition changed to `new_name`. A group that has no ending
/// before the next group or the end of the project is skipped.
fn conditioned_group_copies(lines: &[String], source: &str, new_name: &str, axis: Axis) -> Vec<Vec<String>> {
    let mut copies = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines.get(index).map_or("", |line| line.trim_start());
        if trimmed.starts_with("<PropertyGroup") && condition_names(trimmed, source, axis) {
            let mut copy_block = vec![replace_condition_name(lines.get(index).map_or("", String::as_str), source, new_name, axis)];
            let mut cursor = index.saturating_add(1);
            let mut is_closed = false;
            while let Some(line) = lines.get(cursor) {
                if line.trim_start().starts_with("</PropertyGroup>") {
                    copy_block.push(line.clone());
                    is_closed = true;
                    cursor = cursor.saturating_add(1);
                    break;
                }
                if line.trim_start().starts_with("<PropertyGroup") || line.trim() == "</Project>" {
                    break;
                }
                copy_block.push(line.clone());
                cursor = cursor.saturating_add(1);
            }
            if is_closed {
                copies.push(copy_block);
                index = cursor;
                continue;
            }
        }
        index = index.saturating_add(1);
    }
    copies
}

/// Returns whether the `Condition` attribute of `line` names `source` on `axis`.
fn condition_names(line: &str, source: &str, axis: Axis) -> bool {
    let Some(condition) = attribute_of(line, "Condition") else { return false };
    let Some((_, right)) = condition.split_once("==") else { return false };
    let right = right.trim().trim_matches('\'');
    match axis {
        Axis::Configuration => right.split('|').next().is_some_and(|configuration| configuration.trim().eq_ignore_ascii_case(source)),
        Axis::Platform => right.split_once('|').is_some_and(|(_, platform)| platform.trim().eq_ignore_ascii_case(source)),
    }
}

/// Returns `line` with the condition's configuration or platform `source` changed to `new_name`.
fn replace_condition_name(line: &str, source: &str, new_name: &str, axis: Axis) -> String {
    let Some(marker) = line.find("Condition=") else { return line.to_owned() };
    let Some(relative_equals) = line.get(marker..).and_then(|rest| rest.find("==")) else { return line.to_owned() };
    let value_start = marker.saturating_add(relative_equals).saturating_add(2);
    let Some(tail) = line.get(value_start..) else { return line.to_owned() };
    let Some(quote) = tail.find('\'') else { return line.to_owned() };
    let value_begin = value_start.saturating_add(quote).saturating_add(1);
    let Some(value_tail) = line.get(value_begin..) else { return line.to_owned() };
    let Some(value_end_quote) = value_tail.find('\'') else { return line.to_owned() };
    let value = value_tail.get(..value_end_quote).unwrap_or_default();
    let replaced = match axis {
        Axis::Configuration => match value.split_once('|') {
            Some((_configuration, platform)) => format!("{new_name}|{platform}"),
            None => {
                if value.eq_ignore_ascii_case(source) {
                    new_name.to_owned()
                } else {
                    value.to_owned()
                }
            }
        },
        Axis::Platform => match value.split_once('|') {
            Some((configuration, _)) => format!("{configuration}|{new_name}"),
            None => {
                if value.eq_ignore_ascii_case(source) {
                    new_name.to_owned()
                } else {
                    value.to_owned()
                }
            }
        },
    };
    let mut changed = String::new();
    changed.push_str(line.get(..value_begin).unwrap_or_default());
    changed.push_str(&replaced);
    changed.push_str(line.get(value_begin.saturating_add(value_end_quote)..).unwrap_or_default());
    changed
}

/// Updates every `<PropertyName>...</PropertyName>` or `<PropertyName />` element in `lines` to hold `value`, and returns whether any was there.
fn update_property(lines: &mut [String], name: &str, value: &str) -> bool {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let empty = format!("<{name} />");
    let empty_compact = format!("<{name}/>");
    let mut found = false;
    for line in lines.iter_mut() {
        let trimmed_start = line.find(&open);
        let trimmed_end = line.find(&close);
        if let (Some(start), Some(end)) = (trimmed_start, trimmed_end)
            && end > start
        {
            let value_start = start.saturating_add(open.len());
            let replacement = format!("{}{}{}", line.get(..value_start).unwrap_or_default(), escape_xml(value), line.get(end..).unwrap_or_default());
            *line = replacement;
            found = true;
        } else if let Some(start) = line.find(&empty).or_else(|| line.find(&empty_compact)) {
            let tag = if line.get(start..).is_some_and(|rest| rest.starts_with(&empty)) { &empty } else { &empty_compact };
            let replacement = format!(
                "{}{open}{}{close}{}",
                line.get(..start).unwrap_or_default(),
                escape_xml(value),
                line.get(start.saturating_add(tag.len())..).unwrap_or_default()
            );
            *line = replacement;
            found = true;
        }
    }
    found
}

/// Inserts `elements` into the first `<PropertyGroup>` element of `lines`, or adds a `PropertyGroup` at the end of the project when there is none.
fn insert_into_first_property_group(lines: &mut Vec<String>, elements: &[String]) {
    let group = lines.iter().position(|line| line.trim_start().starts_with("<PropertyGroup"));
    let Some(group) = group else {
        let closing = lines.iter().rposition(|line| line.trim() == "</Project>").unwrap_or(lines.len());
        let mut added = vec!["  <PropertyGroup>".to_owned()];
        added.extend(elements.iter().map(|element| format!("    {element}")));
        added.push("  </PropertyGroup>".to_owned());
        lines.splice(closing..closing, added);
        return;
    };
    let line = lines.get(group).cloned().unwrap_or_default();
    let indent = format!("{}  ", indent_of(&line));
    let added: Vec<String> = elements.iter().map(|element| format!("{indent}{element}")).collect();
    if line.contains("</PropertyGroup>") {
        let inner = line.replacen("</PropertyGroup>", &format!("{}{}</PropertyGroup>", added.join(""), indent), 1);
        if let Some(slot) = lines.get_mut(group) {
            *slot = inner;
        }
        return;
    }
    if line.trim_end().ends_with("/>") {
        let opened = format!("{}>", line.trim_end().trim_end_matches("/>").trim_end());
        let mut replacement = vec![opened];
        replacement.extend(added);
        replacement.push(format!("{}</PropertyGroup>", indent_of(&line)));
        lines.splice(group..=group, replacement);
        return;
    }
    lines.splice(group.saturating_add(1)..group.saturating_add(1), added);
}

#[cfg(test)]
#[path = "../tests/unit/configuration_files.rs"]
mod tests;
