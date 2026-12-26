//! Reading the text solution format, `.sln`.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    ProjectMapping, ProjectSelection, SolutionConfigurations, SolutionEntry,
    solution_configurations::{parse_mapped_pair, parse_pair_line},
    solution_file::resolve_path,
};

/// The project type that marks a solution folder in a `.sln` file, as written in every file that has one.
const SOLUTION_FOLDER_TYPE: &str = "2150E333-8FDC-42A3-9474-1A3956D46DE8";

/// Returns the entries and configurations of the `.sln` text `text`, resolving paths against `folder`.
pub(crate) fn read_sln_with_configurations(folder: &Path, text: &str) -> Result<(Vec<SolutionEntry>, SolutionConfigurations), String> {
    let parsed = parse_lines(folder, text)?;
    let configurations = configurations_of(&parsed);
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
    Ok((entries, configurations))
}

/// Returns the identifier, without braces, of the solution folder in the `.sln` text `text` that `names` leads to from the top, or `None` when there is none.
pub(crate) fn folder_identifier(text: &str, names: &[String]) -> Option<String> {
    let parsed = parse_lines(Path::new(""), text).ok()?;
    let mut current: Option<&String> = None;
    for name in names {
        current = Some(parsed.order.iter().find(|identifier| {
            // An item whose parent is missing is shown at the top.
            let parent = parsed.parents.get(*identifier).filter(|parent| parsed.items.contains_key(*parent));
            parent == current && parsed.items.get(*identifier).is_some_and(|item| item.is_folder && item.name == *name)
        })?);
    }
    current.cloned()
}

/// The declaration of a project or solution folder, as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeclaredProject<'text> {
    /// The identifier of its type.
    pub(crate) project_type: &'text str,
    /// Its name.
    pub(crate) name: &'text str,
    /// Its path.
    pub(crate) path: &'text str,
    /// Its identifier.
    pub(crate) identifier: &'text str,
}

/// Returns what `line` declares, or `None` when it is no declaration with all four parts.
pub(crate) fn declared_project(line: &str) -> Option<DeclaredProject<'_>> {
    let quoted: Vec<&str> = line.trim_start().strip_prefix("Project(")?.split('"').skip(1).step_by(2).collect();
    if let [project_type, name, path, identifier] = quoted.as_slice() { Some(DeclaredProject { project_type, name, path, identifier }) } else { None }
}

/// A line that says how a project is built in one pair of the solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleLine {
    /// The identifier of the project, without braces and in upper case.
    pub(crate) identifier: String,
    /// The configuration of the solution.
    pub(crate) configuration: String,
    /// The platform of the solution.
    pub(crate) platform: String,
    /// What the line sets.
    pub(crate) kind: RuleLineKind,
    /// What it sets that to.
    pub(crate) value: String,
}

/// What a [`RuleLine`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuleLineKind {
    /// The project's own configuration and platform.
    Active,
    /// That the project takes part in a build.
    Build,
    /// Something that Rustide does not know, such as whether the project is deployed.
    Other,
}

impl RuleLine {
    /// Reads `line`, or returns `None` when it is no such line.
    pub(crate) fn parse(line: &str) -> Option<Self> {
        let (key, value) = line.split_once('=')?;
        let (identifier, rest) = key.trim().split_once('.')?;
        let active = rest.strip_suffix(".ActiveCfg").map(|pair| (pair, RuleLineKind::Active));
        let built = || rest.strip_suffix(".Build.0").map(|pair| (pair, RuleLineKind::Build));
        let (pair, kind) = active.or_else(built).unwrap_or((rest, RuleLineKind::Other));
        let (configuration, platform) = parse_mapped_pair(pair)?;
        Some(Self { identifier: normalize_identifier(identifier), configuration, platform, kind, value: value.trim().to_owned() })
    }

    /// Returns whether the line is about the pair of `configuration` and `platform` of the solution.
    pub(crate) fn is_for(&self, configuration: &str, platform: &str) -> bool {
        self.configuration.eq_ignore_ascii_case(configuration) && self.platform.eq_ignore_ascii_case(platform)
    }
}

/// Returns the entries of the `.sln` text `text`, resolving paths against `folder`.
#[cfg(test)]
pub(crate) fn read_sln(folder: &Path, text: &str) -> Result<Vec<SolutionEntry>, String> {
    read_sln_with_configurations(folder, text).map(|(entries, _)| entries)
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
    /// The solution configurations and platforms, in the order the file lists them.
    solution_pairs: Vec<(String, String)>,
    /// The mapping lines of each project, by its identifier.
    project_rules: HashMap<String, ProjectRules>,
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

/// What the file says about building one project in the solution's pairs.
#[derive(Default)]
struct ProjectRules {
    /// Each mapped pair, by the solution pair's configuration and platform in lower case.
    pairs: HashMap<String, PairRule>,
}

/// The mapping of one solution pair for one project.
#[derive(Default)]
struct PairRule {
    /// The project's own configuration and platform, when an `ActiveCfg` line names them.
    active: Option<(String, String)>,
    /// Whether a `Build.0` line takes part in the build.
    is_built: bool,
}

/// Which global section the lines being read belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    /// Neither of the configuration sections.
    Other,
    /// `SolutionConfigurationPlatforms`.
    Solution,
    /// `ProjectConfigurationPlatforms`.
    Project,
}

/// Reads the project declarations, solution items, nesting and mapping of `text`.
fn parse_lines(folder: &Path, text: &str) -> Result<ParsedSolution, String> {
    let mut parsed = ParsedSolution::default();
    let mut current_item: Option<String> = None;
    let mut is_in_solution_items = false;
    let mut is_in_nested_projects = false;
    let mut section = Section::Other;
    for (line_index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.starts_with("Project(") {
            let Some(declared) = declared_project(line) else {
                return Err(format!("line {} declares a project without a type, name, path and identifier", line_index.saturating_add(1)));
            };
            let identifier = normalize_identifier(declared.identifier);
            let is_folder = normalize_identifier(declared.project_type) == SOLUTION_FOLDER_TYPE;
            let path = resolve_path(folder, declared.path);
            parsed.items.insert(identifier.clone(), ParsedItem { is_folder, name: declared.name.to_owned(), path, files: Vec::new() });
            parsed.order.push(identifier.clone());
            current_item = Some(identifier);
        } else if line == "EndProject" {
            current_item = None;
            is_in_solution_items = false;
        } else if line.starts_with("ProjectSection(SolutionItems)") {
            is_in_solution_items = true;
        } else if line.starts_with("GlobalSection(NestedProjects)") {
            is_in_nested_projects = true;
        } else if line.starts_with("GlobalSection(SolutionConfigurationPlatforms)") {
            section = Section::Solution;
        } else if line.starts_with("GlobalSection(ProjectConfigurationPlatforms)") {
            section = Section::Project;
        } else if line == "EndProjectSection" || line == "EndGlobalSection" {
            is_in_solution_items = false;
            is_in_nested_projects = false;
            section = Section::Other;
        } else if section != Section::Other {
            if line.starts_with("GlobalSection(") {
                section = Section::Other;
            } else if section == Section::Solution {
                if let Some(pair) = parse_pair_line(line)
                    && !parsed.solution_pairs.iter().any(|known| known.0.eq_ignore_ascii_case(&pair.0) && known.1.eq_ignore_ascii_case(&pair.1))
                {
                    parsed.solution_pairs.push(pair);
                }
            } else if section == Section::Project {
                read_project_rule(&mut parsed, line);
            }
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

/// Adds one line of `ProjectConfigurationPlatforms` to `parsed`, when it is one this reader uses.
fn read_project_rule(parsed: &mut ParsedSolution, line: &str) {
    let Some(read) = RuleLine::parse(line).filter(|read| read.kind != RuleLineKind::Other) else { return };
    let rules = parsed.project_rules.entry(read.identifier).or_default();
    let rule = rules.pairs.entry(format!("{}|{}", read.configuration.to_lowercase(), read.platform.to_lowercase())).or_default();
    match read.kind {
        RuleLineKind::Active => rule.active = parse_mapped_pair(&read.value).or_else(|| rule.active.take()),
        RuleLineKind::Build => rule.is_built = true,
        RuleLineKind::Other => {}
    }
}

/// Returns the configurations and project mapping of `parsed`.
fn configurations_of(parsed: &ParsedSolution) -> SolutionConfigurations {
    let configurations: Vec<String> = parsed.solution_pairs.iter().map(|pair| pair.0.clone()).collect();
    let platforms: Vec<String> = parsed.solution_pairs.iter().map(|pair| pair.1.clone()).collect();
    let mut mappings: HashMap<PathBuf, ProjectMapping> = HashMap::new();
    for identifier in &parsed.order {
        let Some(item) = parsed.items.get(identifier).filter(|item| !item.is_folder) else { continue };
        let Some(rules) = parsed.project_rules.get(identifier) else { continue };
        let mut selections = Vec::new();
        for pair in solution_pairs_of(&configurations, &platforms) {
            let key = format!("{}|{}", pair.0.to_lowercase(), pair.1.to_lowercase());
            let selection = match rules.pairs.get(&key) {
                Some(rule) => {
                    let (configuration, platform) = rule.active.clone().unwrap_or_else(|| (pair.0.clone(), pair.1.clone()));
                    ProjectSelection { configuration, platform, is_built: rule.is_built }
                }
                None => ProjectSelection { configuration: pair.0.clone(), platform: pair.1.clone(), is_built: true },
            };
            selections.push((pair.0, pair.1, selection));
        }
        let mut mapping = ProjectMapping::default();
        for (configuration, platform, selection) in selections {
            mapping.insert(&configuration, &platform, selection);
        }
        mappings.insert(item.path.clone(), mapping);
    }
    SolutionConfigurations::new(configurations, platforms, mappings)
}

/// Returns every combination of a configuration and a platform of a solution that names none.
fn solution_pairs_of(configurations: &[String], platforms: &[String]) -> Vec<(String, String)> {
    let names = if configurations.is_empty() || platforms.is_empty() {
        let default = SolutionConfigurations::new(Vec::new(), Vec::new(), HashMap::new());
        (default.configurations().to_vec(), default.platforms().to_vec())
    } else {
        (configurations.to_vec(), platforms.to_vec())
    };
    names.0.iter().flat_map(|configuration| names.1.iter().map(move |platform| (configuration.clone(), platform.clone()))).collect()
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
