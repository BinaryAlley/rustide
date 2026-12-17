//! Reading the text solution format, `.sln`.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{SolutionEntry, solution_file::resolve_path};

/// The project type that marks a solution folder in a `.sln` file, as written in every file that has one.
const SOLUTION_FOLDER_TYPE: &str = "2150E333-8FDC-42A3-9474-1A3956D46DE8";

/// Returns the entries of the `.sln` text `text`, resolving paths against `folder`.
pub(crate) fn read_sln(folder: &Path, text: &str) -> Result<Vec<SolutionEntry>, String> {
    let parsed = parse_lines(folder, text)?;
    let mut entries = Vec::new();
    let mut placed = HashSet::new();
    for identifier in &parsed.order {
        if !parsed.parents.contains_key(identifier)
            && let Some(entry) = build_entry(&parsed, identifier, &mut placed)
        {
            entries.push(entry);
        }
    }
    // Entries whose parent is missing or part of a cycle are shown at the top rather than lost.
    for identifier in &parsed.order {
        if !placed.contains(identifier)
            && let Some(entry) = build_entry(&parsed, identifier, &mut placed)
        {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// The parts of a `.sln` file this reader uses.
#[derive(Default)]
struct ParsedSolution {
    /// Every project and solution folder, by its identifier.
    items: HashMap<String, ParsedItem>,
    /// The identifiers, in the order the file lists them.
    order: Vec<String>,
    /// The parent solution folder of each nested item, by identifier.
    parents: HashMap<String, String>,
}

/// A project or solution folder as the file declares it.
struct ParsedItem {
    /// Whether the item is a solution folder.
    is_folder: bool,
    /// The item's name.
    name: String,
    /// The absolute path of a project file.
    path: PathBuf,
    /// The absolute paths of the files a solution folder holds.
    files: Vec<PathBuf>,
}

/// Reads the project declarations, solution items and nesting of `text`.
fn parse_lines(folder: &Path, text: &str) -> Result<ParsedSolution, String> {
    let mut parsed = ParsedSolution::default();
    let mut current_item: Option<String> = None;
    let mut is_in_solution_items = false;
    let mut is_in_nested_projects = false;
    for (line_index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.starts_with("Project(") {
            let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
            let [project_type, name, relative_path, identifier] = quoted.as_slice() else {
                return Err(format!("line {} declares a project without a type, name, path and identifier", line_index.saturating_add(1)));
            };
            let identifier = normalize_identifier(identifier);
            let is_folder = normalize_identifier(project_type) == SOLUTION_FOLDER_TYPE;
            parsed
                .items
                .insert(identifier.clone(), ParsedItem { is_folder, name: (*name).to_owned(), path: resolve_path(folder, relative_path), files: Vec::new() });
            parsed.order.push(identifier.clone());
            current_item = Some(identifier);
        } else if line == "EndProject" {
            current_item = None;
            is_in_solution_items = false;
        } else if line.starts_with("ProjectSection(SolutionItems)") {
            is_in_solution_items = true;
        } else if line.starts_with("GlobalSection(NestedProjects)") {
            is_in_nested_projects = true;
        } else if line == "EndProjectSection" || line == "EndGlobalSection" {
            is_in_solution_items = false;
            is_in_nested_projects = false;
        } else if let Some((left, right)) = line.split_once('=') {
            if is_in_solution_items && let Some(item) = current_item.as_ref().and_then(|identifier| parsed.items.get_mut(identifier)) {
                item.files.push(resolve_path(folder, left.trim()));
            } else if is_in_nested_projects {
                parsed.parents.insert(normalize_identifier(left), normalize_identifier(right));
            }
        }
    }
    Ok(parsed)
}

/// Returns the entry for the item `identifier` and everything nested in it, marking each item placed. An item already
/// placed, which only happens in a cycle, gives `None`.
fn build_entry(parsed: &ParsedSolution, identifier: &str, placed: &mut HashSet<String>) -> Option<SolutionEntry> {
    let item = parsed.items.get(identifier)?;
    if !placed.insert(identifier.to_owned()) {
        return None;
    }
    if !item.is_folder {
        return Some(SolutionEntry::Project { name: item.name.clone(), path: item.path.clone() });
    }
    let mut entries: Vec<SolutionEntry> = Vec::new();
    for child in &parsed.order {
        if parsed.parents.get(child).is_some_and(|parent| parent == identifier)
            && let Some(entry) = build_entry(parsed, child, placed)
        {
            entries.push(entry);
        }
    }
    entries.extend(item.files.iter().map(|path| SolutionEntry::File { path: path.clone() }));
    Some(SolutionEntry::Folder { name: item.name.clone(), entries })
}

/// Returns `identifier` without braces or surrounding space, in upper case, so that spellings compare equal.
fn normalize_identifier(identifier: &str) -> String {
    identifier.trim().trim_start_matches('{').trim_end_matches('}').to_ascii_uppercase()
}

#[cfg(test)]
#[path = "../tests/unit/sln_reader.rs"]
mod tests;
