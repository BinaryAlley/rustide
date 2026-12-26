//! The [`SolutionConfigurations`] type: the configurations and platforms of a solution, and how its projects map to their own.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::ConfigurationRenames;

/// The configurations and platforms that a solution file names, in its order, and how each project maps to its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolutionConfigurations {
    /// The solution configurations, in the order the file names them.
    configurations: Vec<String>,
    /// The solution platforms, in the order the file names them.
    platforms: Vec<String>,
    /// The mapping of each project that the file maps, by the project file's path.
    mappings: HashMap<PathBuf, ProjectMapping>,
    /// Which configurations and platforms were called otherwise in the file.
    renames: ConfigurationRenames,
    /// Which configurations and platforms of the projects were, by the project file's path.
    project_renames: HashMap<PathBuf, ConfigurationRenames>,
}

/// How one project is built in the solution's configurations and platforms.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectMapping {
    /// The selections named for specific solution pairs, by the pair's configuration and platform in lower case.
    selections: HashMap<String, ProjectSelection>,
}

/// What one project is built as in one solution configuration and platform (BUILDCONFIG-023).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSelection {
    /// The project's own configuration.
    pub configuration: String,
    /// The project's own platform.
    pub platform: String,
    /// Whether the project takes part in a build of the solution pair.
    pub is_built: bool,
}

/// The configuration the default pair uses when the solution has it, or else the first one.
const DEFAULT_CONFIGURATION: &str = "Debug";

/// The platform the default pair uses when the solution has it, or else the first one.
const DEFAULT_PLATFORM: &str = "Any CPU";

impl SolutionConfigurations {
    /// Creates configurations from the names `configurations` and `platforms`, which keep their order and are made unique ignoring case, and the project
    /// mappings `mappings`. A solution that names no configuration gets the usual two, and one that names no platform gets the usual one.
    pub fn new(configurations: Vec<String>, platforms: Vec<String>, mappings: HashMap<PathBuf, ProjectMapping>) -> Self {
        let configurations = non_empty_unique(configurations, &[DEFAULT_CONFIGURATION.to_owned(), "Release".to_owned()]);
        let platforms = non_empty_unique(platforms, &[DEFAULT_PLATFORM.to_owned()]);
        Self { configurations, platforms, mappings, renames: ConfigurationRenames::default(), project_renames: HashMap::new() }
    }

    /// Returns the same configurations, of which `renames` tells what the file calls those of the solution, and `project_renames` those of its projects.
    #[must_use]
    pub fn with_renames(self, renames: ConfigurationRenames, project_renames: HashMap<PathBuf, ConfigurationRenames>) -> Self {
        Self { renames, project_renames, ..self }
    }

    /// Returns which names of the solution were changed since the file was read or written last (BUILDCONFIG-055).
    pub const fn renames(&self) -> &ConfigurationRenames {
        &self.renames
    }

    /// Returns which names of the projects were changed since the solution file was read or written last (BUILDCONFIG-055).
    pub const fn project_renames(&self) -> &HashMap<PathBuf, ConfigurationRenames> {
        &self.project_renames
    }

    /// Returns the solution's configurations, in the file's order.
    pub fn configurations(&self) -> &[String] {
        &self.configurations
    }

    /// Returns the solution's platforms, in the file's order.
    pub fn platforms(&self) -> &[String] {
        &self.platforms
    }

    /// Returns the mappings of the projects that the file maps.
    pub const fn mappings(&self) -> &HashMap<PathBuf, ProjectMapping> {
        &self.mappings
    }

    /// Returns the solution's spelling of the configuration `name`, or `None` when it has no such configuration.
    pub fn configuration_named(&self, name: &str) -> Option<&str> {
        self.configurations.iter().find(|known| known.eq_ignore_ascii_case(name)).map(String::as_str)
    }

    /// Returns the solution's spelling of the platform `name`, or `None` when it has no such platform.
    pub fn platform_named(&self, name: &str) -> Option<&str> {
        self.platforms.iter().find(|known| known.eq_ignore_ascii_case(name)).map(String::as_str)
    }

    /// Returns the default pair (BUILDCONFIG-020): `Debug` if the solution has it, otherwise its first configuration, and `Any CPU` if it has it, otherwise its
    /// first platform.
    pub fn default_pair(&self) -> (String, String) {
        let configuration =
            self.configuration_named(DEFAULT_CONFIGURATION).or_else(|| self.configurations.first().map(String::as_str)).unwrap_or(DEFAULT_CONFIGURATION);
        let platform = self.platform_named(DEFAULT_PLATFORM).or_else(|| self.platforms.first().map(String::as_str)).unwrap_or(DEFAULT_PLATFORM);
        (configuration.to_owned(), platform.to_owned())
    }

    /// Returns what the project at `project_path` is built as in the solution pair (BUILDCONFIG-023). A project for which the file says nothing is built in
    /// the pair of the same names.
    pub fn selection_for(&self, project_path: &Path, configuration: &str, platform: &str) -> ProjectSelection {
        let mapped = self.mappings.get(project_path).and_then(|mapping| mapping.selections.get(&pair_key(configuration, platform)));
        mapped.cloned().unwrap_or_else(|| ProjectSelection { configuration: configuration.to_owned(), platform: platform.to_owned(), is_built: true })
    }
}

impl ProjectSelection {
    /// Returns whether both say the same, whatever the letter case of the names.
    pub fn is_same_as(&self, other: &Self) -> bool {
        let has_same_names = self.configuration.eq_ignore_ascii_case(&other.configuration) && self.platform.eq_ignore_ascii_case(&other.platform);
        has_same_names && self.is_built == other.is_built
    }
}

impl ProjectMapping {
    /// Creates a mapping from `selections`, each for a solution pair.
    pub fn new(selections: impl IntoIterator<Item = (String, String, ProjectSelection)>) -> Self {
        Self { selections: selections.into_iter().map(|(configuration, platform, selection)| (pair_key(&configuration, &platform), selection)).collect() }
    }

    /// Sets the selection for the solution pair `configuration` and `platform`.
    pub fn insert(&mut self, configuration: &str, platform: &str, selection: ProjectSelection) {
        self.selections.insert(pair_key(configuration, platform), selection);
    }

    /// Returns what the project is built as in the solution pair, if the file maps that pair.
    pub fn selection(&self, configuration: &str, platform: &str) -> Option<&ProjectSelection> {
        self.selections.get(&pair_key(configuration, platform))
    }
}

/// Returns the key under which a solution pair is stored: both names in lower case, joined by a bar.
fn pair_key(configuration: &str, platform: &str) -> String {
    format!("{}|{}", configuration.to_lowercase(), platform.to_lowercase())
}

/// Returns those of `names` that are not empty, each once ignoring case, or `defaults` when there are none.
fn non_empty_unique(names: Vec<String>, defaults: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if !name.is_empty() && !kept.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            kept.push(name.to_owned());
        }
    }
    if kept.is_empty() { defaults.to_vec() } else { kept }
}

/// Returns the pair that the solution line `text` names, such as `Debug|Any CPU = Debug|Any CPU`.
pub(crate) fn parse_pair_line(line: &str) -> Option<(String, String)> {
    let left = line.split('=').next()?.trim();
    let (configuration, platform) = left.split_once('|')?;
    let configuration = configuration.trim();
    let platform = platform.trim();
    (!configuration.is_empty() && !platform.is_empty()).then(|| (configuration.to_owned(), platform.to_owned()))
}

/// Parses a project's mapped pair, such as `Debug|AnyCPU` from the right-hand side of a `.sln` line, or the value of a `.slnx` attribute.
pub(crate) fn parse_mapped_pair(text: &str) -> Option<(String, String)> {
    let (configuration, platform) = text.trim().split_once('|')?;
    let configuration = configuration.trim();
    let platform = platform.trim();
    (!configuration.is_empty() && !platform.is_empty()).then(|| (configuration.to_owned(), platform.to_owned()))
}

/// Returns whether a `.slnx` rule for the attribute `solution_pattern` applies to the solution pair. A missing pattern applies to every pair, and `*` in
/// either part matches every name there.
pub(crate) fn pattern_matches(solution_pattern: Option<&str>, pair: &(String, String)) -> bool {
    let Some(pattern) = solution_pattern else { return true };
    let Some((pattern_configuration, pattern_platform)) = pattern.split_once('|') else { return false };
    let matches = |expected: &str, actual: &str| expected.trim() == "*" || expected.trim().eq_ignore_ascii_case(actual);
    matches(pattern_configuration, &pair.0) && matches(pattern_platform, &pair.1)
}

#[cfg(test)]
#[path = "../tests/unit/solution_configurations.rs"]
mod tests;
