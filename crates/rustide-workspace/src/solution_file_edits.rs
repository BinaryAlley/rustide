//! Changing solution files, keeping everything else in them as it is (BUILDCONFIG-050, BUILDCONFIG-055, BUILDCONFIG-056).

use std::{collections::HashMap, path::Path};

use crate::{
    NameChanges, ProjectMapping, SolutionConfigurations, SolutionFile, SolutionFileEditError, WorkspaceError,
    deployment_rules::{rename_sln_deployment, rename_slnx_deployment},
    name_changes::contains,
    sln_edits::{edit_sln, is_sln_kept},
    slnx_edits::{edit_slnx, is_slnx_kept},
    xml_elements::XmlElements,
};

/// Returns the text of the solution file at `path`, which `text` is, with what is different between `opened`, its configurations when they were read or written
/// last, and `wanted` written into it. What another program has changed meanwhile stays, unless the same was changed here. Whether a project is deployed goes
/// with the names that `wanted` says were renamed. Without a difference the text is the same.
///
/// # Errors
///
/// Returns why the file cannot be changed: it is no valid solution file, or something else in it would be lost.
pub fn change_solution_file(
    path: &Path,
    text: &str,
    opened: &SolutionConfigurations,
    wanted: &SolutionConfigurations,
) -> Result<String, SolutionFileEditError> {
    let current = parse(path, text)?;
    let merged = merged_configurations(current.configurations(), opened, wanted);
    let folder = current.folder();
    let renamed = if is_slnx(path) { rename_slnx_deployment(folder, text, wanted) } else { rename_sln_deployment(folder, text, wanted) }?;
    let edited = edit_solution_file(path, &renamed, &merged)?;
    if edited == text {
        return Ok(edited);
    }
    let read = parse(path, &edited).map_err(|_| SolutionFileEditError::WouldLose)?;
    let is_kept = if is_slnx(path) {
        is_slnx_kept(folder, &XmlElements::of(&renamed), &XmlElements::of(&edited), &merged)
    } else {
        is_sln_kept(folder, &renamed, &edited, &merged)
    };
    let is_complete = current.entries() == read.entries() && says(read.configurations(), &merged, &read);
    if is_kept && is_complete { Ok(edited) } else { Err(SolutionFileEditError::WouldLose) }
}

/// Returns the text of the solution file at `path`, which `text` is, with its configurations, platforms and mappings set as `configurations` says. Only what
/// differs is written. A project that has no mapping there keeps what the file says about it, and so does a pair that its mapping does not have.
///
/// This is about text alone and takes a broken file as well as it can. [`change_solution_file`] is what a file is changed with.
///
/// # Errors
///
/// Returns why the file cannot be changed.
pub fn edit_solution_file(path: &Path, text: &str, configurations: &SolutionConfigurations) -> Result<String, SolutionFileEditError> {
    let folder = path.parent().unwrap_or_else(|| Path::new(""));
    if is_slnx(path) { Ok(edit_slnx(folder, text, configurations)) } else { edit_sln(folder, text, configurations) }
}

/// Returns whether the solution file at `path` is of the XML format.
fn is_slnx(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("slnx"))
}

/// Reads `text`, which is that of the solution file at `path`.
///
/// # Errors
///
/// Returns what is wrong with it.
fn parse(path: &Path, text: &str) -> Result<SolutionFile, SolutionFileEditError> {
    if is_slnx(path) {
        XmlElements::of(text).check().map_err(|reason| SolutionFileEditError::Invalid { reason })?;
    }
    SolutionFile::parse(path, text).map_err(|error| {
        let reason = if let WorkspaceError::SolutionFileInvalid { reason, .. } = error { reason } else { "its kind is not known".to_owned() };
        SolutionFileEditError::Invalid { reason }
    })
}

/// Returns `current`, what the file says now, with everything done to it that makes `opened` into `wanted`. A pair of a project that is the same in both has no
/// selection in the result.
fn merged_configurations(current: &SolutionConfigurations, opened: &SolutionConfigurations, wanted: &SolutionConfigurations) -> SolutionConfigurations {
    let configurations = merged_names(current.configurations(), opened.configurations(), wanted.configurations());
    let platforms = merged_names(current.platforms(), opened.platforms(), wanted.platforms());
    let has = |known: &SolutionConfigurations, configuration: &str, platform: &str| {
        contains(known.configurations(), configuration) && contains(known.platforms(), platform)
    };
    let mut mappings = HashMap::new();
    for project in wanted.mappings().keys() {
        let mut mapping = ProjectMapping::default();
        for (configuration, platform) in configurations.iter().flat_map(|configuration| platforms.iter().map(move |platform| (configuration, platform))) {
            let chosen = wanted.selection_for(project, configuration, platform);
            let is_same = has(opened, configuration, platform) && opened.selection_for(project, configuration, platform).is_same_as(&chosen);
            // A pair that the file does not have yet gets all of its selections.
            if has(wanted, configuration, platform) && !(is_same && has(current, configuration, platform)) {
                mapping.insert(configuration, platform, chosen);
            }
        }
        mappings.insert(project.clone(), mapping);
    }
    SolutionConfigurations::new(configurations, platforms, mappings)
}

/// Returns the names `current` with everything done to them that makes `opened` into `wanted`.
fn merged_names(current: &[String], opened: &[String], wanted: &[String]) -> Vec<String> {
    let changes = NameChanges::between(opened, wanted);
    let mut names: Vec<String> = Vec::new();
    for name in current {
        if let Some(after) = changes.name_after(opened, name)
            && !contains(&names, after)
        {
            names.push(after.to_owned());
        }
    }
    let replaced = changes.replaced.iter().map(|(index, name)| (index.checked_sub(1), name));
    for (previous, name) in replaced.chain(changes.added.iter().map(|(previous, name)| (*previous, name))) {
        if contains(&names, name) {
            continue;
        }
        let before = previous.and_then(|index| opened.get(index)).and_then(|before| changes.name_after(opened, before));
        // Names that were added one after another keep their order.
        let earlier = wanted.iter().position(|known| known == name).and_then(|index| index.checked_sub(1)).and_then(|index| wanted.get(index));
        let position =
            [earlier.map(String::as_str), before].into_iter().flatten().find_map(|other| names.iter().position(|known| known.eq_ignore_ascii_case(other)));
        names.insert(position.map_or_else(|| if previous.is_none() { 0 } else { names.len() }, |index| index.saturating_add(1)), name.clone());
    }
    names
}

/// Returns whether `read` has the names of `wanted` and says the same as it of the projects that are in the solution file `solution`.
fn says(read: &SolutionConfigurations, wanted: &SolutionConfigurations, solution: &SolutionFile) -> bool {
    let has_all = |names: &[String], others: &[String]| names.len() == others.len() && names.iter().all(|name| contains(others, name));
    let has_names = has_all(read.configurations(), wanted.configurations()) && has_all(read.platforms(), wanted.platforms());
    let is_said = |project: &Path, configuration: &str, platform: &str| {
        let chosen = wanted.mappings().get(project).and_then(|mapping| mapping.selection(configuration, platform));
        chosen.is_none_or(|chosen| read.selection_for(project, configuration, platform).is_same_as(chosen))
    };
    let is_right = |project: &Path| {
        let platforms = wanted.platforms();
        wanted.configurations().iter().all(|configuration| platforms.iter().all(|platform| is_said(project, configuration, platform)))
    };
    has_names && solution.project_paths().iter().all(|project| is_right(project))
}

#[cfg(test)]
#[path = "../tests/unit/solution_file_edits.rs"]
mod tests;
