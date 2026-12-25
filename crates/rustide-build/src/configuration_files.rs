//! Changing the configuration names of project files, keeping everything else as it is (BUILDCONFIG-050).

use rustide_workspace::{TextLines, attribute_of, escape_xml, indent_of};

use crate::configuration_model::ModelProject;

/// Returns the text of the project file at `path`, which `text` is, with the project's configurations and platforms set as `project` says. A new
/// configuration copies the settings of the one it was copied from.
pub(crate) fn edit_project_file(text: &str, project: &ModelProject) -> String {
    if !project.is_dirty() {
        return text.to_owned();
    }
    let parsed = TextLines::of(text);
    let mut lines = parsed.to_owned_lines();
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
