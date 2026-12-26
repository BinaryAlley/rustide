//! The configurations and platforms of the open solution, and how they are changed (BUILDCONFIG-020 to BUILDCONFIG-047).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rustide_workspace::{ConfigurationRenames, NameRenames, ProjectConfigurations, ProjectMapping, ProjectSelection, SolutionConfigurations, SolutionFile};

/// The characters that a configuration or platform name may not contain, because names become folder names and parts of the solution file
/// (BUILDCONFIG-047).
const FORBIDDEN_CHARACTERS: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// What is wrong with a name that the user typed for a configuration or platform (BUILDCONFIG-047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NameProblem {
    /// The name is empty, which only disables OK, without a message.
    Empty,
    /// Another configuration or platform already has the name, ignoring case.
    AlreadyExists,
    /// The name holds a character that is not allowed.
    ForbiddenCharacter,
}

impl NameProblem {
    /// Returns what a line under the box says, or `None` when the box is empty and OK is disabled without a message.
    pub(crate) fn message(&self) -> Option<&'static str> {
        match self {
            Self::Empty => None,
            Self::AlreadyExists => Some("There is already one with this name."),
            Self::ForbiddenCharacter => Some("A name cannot contain \\ / : * ? \" < > | ; or a line break."),
        }
    }

    /// Returns the message that a command gives when it receives such a name.
    pub(crate) fn command_message(&self) -> String {
        self.message().unwrap_or("The name is empty.").to_owned()
    }
}

/// A configuration or platform that a project was given when one was made, and the one its settings are copied from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopiedName {
    /// The name of the new configuration or platform.
    pub name: String,
    /// The project's configuration or platform whose settings it copies, when it has one.
    pub copied_from: Option<String>,
}

/// One project in the Configuration Manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelProject {
    /// The project file's absolute path.
    pub path: PathBuf,
    /// The project's name as the solution shows it, with its folder when two share a name (edge case).
    pub name: String,
    /// The project's own configurations and platforms.
    pub own: ProjectConfigurations,
    /// The configurations that the project had when the solution was opened.
    pub initial_configurations: Vec<String>,
    /// The platforms that the project had when the solution was opened.
    pub initial_platforms: Vec<String>,
    /// The new configurations the project was given, with what their settings copy.
    pub copied_configurations: Vec<CopiedName>,
    /// The new platforms the project was given, with what their settings copy.
    pub copied_platforms: Vec<CopiedName>,
    /// Whether the project loaded, so that its boxes can be changed (edge case).
    pub is_usable: bool,
}

impl ModelProject {
    /// Creates the project at `path`, with its name from `names` and its configurations from `own`, which are the default ones when it is not there.
    fn new(path: &Path, names: &HashMap<PathBuf, String>, own: &HashMap<PathBuf, ProjectConfigurations>) -> Self {
        let project_own = own.get(path).cloned().unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            name: project_name(path, names),
            initial_configurations: project_own.configurations().to_vec(),
            initial_platforms: project_own.platforms().to_vec(),
            own: project_own,
            copied_configurations: Vec::new(),
            copied_platforms: Vec::new(),
            is_usable: true,
        }
    }

    /// Returns whether the project file's configurations or platforms differ from what it had when opened.
    pub(crate) fn is_dirty(&self) -> bool {
        let has_other_names = self.own.configurations() != self.initial_configurations.as_slice() || self.own.platforms() != self.initial_platforms.as_slice();
        has_other_names || !self.own.renames().is_empty()
    }

    /// Takes in that the project file says now what `saved`, which was this project when the writing began, wanted of it.
    pub(crate) fn note_saved(&mut self, saved: &Self) {
        self.initial_configurations = saved.own.configurations().to_vec();
        self.initial_platforms = saved.own.platforms().to_vec();
        let later = self.own.renames().since(saved.own.renames());
        self.own = self.own.clone().with_renames(later);
    }

    /// Gives the project the names `configurations` and `platforms`.
    fn set_names(&mut self, configurations: Vec<String>, platforms: Vec<String>) {
        self.own = ProjectConfigurations::new(configurations, platforms).with_renames(self.own.renames().clone());
    }

    /// Takes in `change` to the names of `kind`, for the project file and, in `in_solution`, for the solution file, which are written apart from each other.
    fn note_change(&mut self, in_solution: &mut HashMap<PathBuf, ConfigurationRenames>, kind: NameKind, change: impl Fn(&mut NameRenames)) {
        let mut renames = self.own.renames().clone();
        change(kind.renames(&mut renames));
        self.own = self.own.clone().with_renames(renames);
        change(kind.renames(in_solution.entry(self.path.clone()).or_default()));
    }
}

/// The configuration model of the open solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigurationModel {
    /// The solution file's absolute path.
    pub solution_path: PathBuf,
    /// The solution's configurations, in order.
    pub configurations: Vec<String>,
    /// The solution's platforms, in order.
    pub platforms: Vec<String>,
    /// The active solution configuration.
    pub active_configuration: String,
    /// The active solution platform.
    pub active_platform: String,
    /// Each project's mapping, by project path, for every solution pair.
    pub mappings: HashMap<PathBuf, ProjectMapping>,
    /// The projects that can be built, in alphabetical order (BUILDCONFIG-031).
    pub projects: Vec<ModelProject>,
    /// Whether the solution file has changes that are not saved.
    pub is_solution_dirty: bool,
    /// A number that grows with every change.
    pub revision: u64,
    /// The solution's configurations as they were when the solution file was read or written last, to rebuild mappings when a project's configurations are
    /// read, and to tell what has changed since (BUILDCONFIG-055).
    pub parsed: SolutionConfigurations,
    /// What the mappings were at that time.
    pub parsed_mappings: HashMap<PathBuf, ProjectMapping>,
    /// What happened to the solution's names since that time (BUILDCONFIG-055).
    pub renames: ConfigurationRenames,
    /// What happened to the names of the projects since that time, by project path.
    pub project_renames: HashMap<PathBuf, ConfigurationRenames>,
}

impl ConfigurationModel {
    /// Creates the model of `solution`, with the project names `names`, the project configurations `own` that were read, and whether each project is
    /// `usable`. A project missing from `own` has the default configurations. `remembered` is the active pair remembered for this solution, used when both
    /// names still exist.
    pub(crate) fn from_solution(
        solution: &SolutionFile,
        names: &HashMap<PathBuf, String>,
        own: &HashMap<PathBuf, ProjectConfigurations>,
        usable: &HashMap<PathBuf, bool>,
        remembered: Option<(&str, &str)>,
    ) -> Self {
        let parsed = solution.configurations();
        let configurations = parsed.configurations().to_vec();
        let platforms = parsed.platforms().to_vec();
        let (default_configuration, default_platform) = parsed.default_pair();
        let active_configuration =
            remembered.and_then(|(configuration, _)| parsed.configuration_named(configuration)).unwrap_or(&default_configuration).to_owned();
        let active_platform = remembered.and_then(|(_, platform)| parsed.platform_named(platform)).unwrap_or(&default_platform).to_owned();
        let mut projects = Vec::new();
        let mut mappings = HashMap::new();
        for path in solution.project_paths() {
            let mut project = ModelProject::new(&path, names, own);
            project.is_usable = usable.get(&path).copied().unwrap_or(true);
            mappings.insert(path.clone(), mapping_for(parsed, &path, &project.own, &configurations, &platforms));
            projects.push(project);
        }
        sort_by_name(&mut projects);
        Self {
            solution_path: solution.path().to_path_buf(),
            configurations,
            platforms,
            active_configuration,
            active_platform,
            parsed_mappings: mappings.clone(),
            mappings,
            projects,
            is_solution_dirty: false,
            revision: 1,
            parsed: parsed.clone(),
            renames: ConfigurationRenames::default(),
            project_renames: HashMap::new(),
        }
    }

    /// Takes in the projects of `own`, with the configurations that were read from their files, as far as `solution` has them and the model lacks them, with
    /// the project names `names` (NEWPROJ-067). `solution` is the solution file as it is now, after Rustide added them. Everything else stays, also what is
    /// not saved.
    pub(crate) fn add_projects(&mut self, solution: &SolutionFile, names: &HashMap<PathBuf, String>, own: &HashMap<PathBuf, ProjectConfigurations>) {
        let missing: Vec<PathBuf> = solution.project_paths().into_iter().filter(|path| own.contains_key(path) && self.project(path).is_none()).collect();
        if missing.is_empty() {
            return;
        }
        // Only the new projects are taken in: what else the file says by now is still to be told from what was changed here.
        let mut known = self.parsed.mappings().clone();
        known.extend(
            missing.iter().filter_map(|path| solution.configurations().mappings().get_key_value(path)).map(|(path, mapping)| (path.clone(), mapping.clone())),
        );
        self.parsed = SolutionConfigurations::new(self.parsed.configurations().to_vec(), self.parsed.platforms().to_vec(), known);
        for path in missing {
            let project = ModelProject::new(&path, names, own);
            let mapping = mapping_for(solution.configurations(), &path, &project.own, &self.configurations, &self.platforms);
            self.parsed_mappings.insert(path.clone(), mapping.clone());
            self.mappings.insert(path, mapping);
            self.projects.push(project);
        }
        sort_by_name(&mut self.projects);
        // The first revision is the one that still takes in what the files of the other projects say.
        if self.revision != 1 {
            self.touch();
        }
    }

    /// Updates the projects' own configurations after their files were read, and rebuilds each project's mapping, unless the solution has been changed.
    pub(crate) fn apply_project_configurations(&mut self, own: &HashMap<PathBuf, ProjectConfigurations>) {
        if self.revision != 1 {
            return;
        }
        let parsed = self.parsed.clone();
        let configurations = self.configurations.clone();
        let platforms = self.platforms.clone();
        for project in &mut self.projects {
            if let Some(read) = own.get(&project.path) {
                project.own = read.clone();
                project.initial_configurations = read.configurations().to_vec();
                project.initial_platforms = read.platforms().to_vec();
            }
            let mapping = mapping_for(&parsed, &project.path, &project.own, &configurations, &platforms);
            self.mappings.insert(project.path.clone(), mapping);
        }
        self.parsed_mappings = self.mappings.clone();
        self.revision = self.revision.saturating_add(1);
    }

    /// Returns whether `names` holds `name`, ignoring case.
    pub(crate) fn contains_name(names: &[String], name: &str) -> bool {
        names.iter().any(|known| known.eq_ignore_ascii_case(name))
    }

    /// Returns the spelling of `name` in `names`, ignoring case, or `None`.
    pub(crate) fn canonical_name(names: &[String], name: &str) -> Option<String> {
        names.iter().find(|known| known.eq_ignore_ascii_case(name)).cloned()
    }

    /// Checks whether `name` can be a new configuration or platform among `existing` (BUILDCONFIG-047).
    pub(crate) fn check_new_name(name: &str, existing: &[String]) -> Result<(), NameProblem> {
        if name.trim().is_empty() {
            return Err(NameProblem::Empty);
        }
        if Self::contains_name(existing, name) {
            return Err(NameProblem::AlreadyExists);
        }
        if name.chars().any(|character| FORBIDDEN_CHARACTERS.contains(&character) || character == '\r' || character == '\n' || character == ';') {
            return Err(NameProblem::ForbiddenCharacter);
        }
        Ok(())
    }

    /// Checks whether `name` can replace `old` among names, allowing a change of letter case.
    fn check_renamed_name(name: &str, old: &str, existing: &[String]) -> Result<(), NameProblem> {
        let others: Vec<String> = existing.iter().filter(|known| !known.eq_ignore_ascii_case(old)).cloned().collect();
        Self::check_new_name(name, &others)
    }

    /// Makes `configuration` and `platform` active, when the solution has both.
    pub(crate) fn set_active(&mut self, configuration: &str, platform: &str) -> Result<(), String> {
        let configuration =
            Self::canonical_name(&self.configurations, configuration).ok_or_else(|| unknown_name("configuration", configuration, &self.configurations))?;
        let platform = Self::canonical_name(&self.platforms, platform).ok_or_else(|| unknown_name("platform", platform, &self.platforms))?;
        if self.active_configuration != configuration || self.active_platform != platform {
            self.active_configuration = configuration;
            self.active_platform = platform;
            self.touch();
        }
        Ok(())
    }

    /// Returns what the project at `path` is built as in the active solution pair.
    pub(crate) fn selection_for(&self, path: &Path) -> ProjectSelection {
        self.selection_for_pair(path, &self.active_configuration, &self.active_platform)
    }

    /// Returns what the project at `path` is built as in the solution pair `configuration` and `platform`.
    pub(crate) fn selection_for_pair(&self, path: &Path, configuration: &str, platform: &str) -> ProjectSelection {
        self.mappings.get(path).and_then(|mapping| mapping.selection(configuration, platform).cloned()).unwrap_or_else(|| ProjectSelection {
            configuration: configuration.to_owned(),
            platform: platform.to_owned(),
            is_built: true,
        })
    }

    /// Sets the project at `path`'s configuration, platform and Build check for the active solution pair (BUILDCONFIG-035, BUILDCONFIG-061).
    pub(crate) fn set_project_context(&mut self, path: &Path, configuration: &str, platform: &str, is_built: bool) -> Result<(), String> {
        let project = self.project(path).ok_or_else(|| format!("The solution has no project at {}.", path.display()))?;
        if !project.is_usable {
            return Err(format!("{} could not be loaded, so its configuration cannot be changed.", project.name));
        }
        let configuration = Self::canonical_name(project.own.configurations(), configuration)
            .ok_or_else(|| unknown_project_name(&project.name, "configuration", configuration, project.own.configurations()))?;
        let platform = Self::canonical_name(project.own.platforms(), platform)
            .ok_or_else(|| unknown_project_name(&project.name, "platform", platform, project.own.platforms()))?;
        let selection = ProjectSelection { configuration, platform, is_built };
        let (active_configuration, active_platform) = (self.active_configuration.clone(), self.active_platform.clone());
        if let Some(mapping) = self.mappings.get_mut(path) {
            mapping.insert(&active_configuration, &active_platform, selection);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Adds the solution configuration `name`, copying from `copy_from` or using the same-named project configurations when `None`, and makes it active
    /// (BUILDCONFIG-041). With `create_project_configurations`, each project that lacks the configuration gets it too.
    pub(crate) fn create_configuration(&mut self, name: &str, copy_from: Option<&str>, create_project_configurations: bool) -> Result<(), String> {
        Self::check_new_name(name, &self.configurations).map_err(|problem| problem.command_message())?;
        let copy_from = match copy_from.filter(|source| !source.is_empty()) {
            Some(source) => {
                Some(Self::canonical_name(&self.configurations, source).ok_or_else(|| unknown_name("configuration", source, &self.configurations))?)
            }
            None => None,
        };
        let platforms = self.platforms.clone();
        let mut selections: Vec<(PathBuf, String, String, ProjectSelection)> = Vec::new();
        for project in &mut self.projects {
            let source_mapping = self.mappings.get(&project.path).cloned().unwrap_or_default();
            let was_added = create_project_configurations && project.is_usable && Self::canonical_name(project.own.configurations(), name).is_none();
            if was_added {
                let copied = source_mapping
                    .selection(copy_from.as_deref().unwrap_or(""), platforms.first().map_or("", String::as_str))
                    .map(|selection| selection.configuration.clone())
                    .or_else(|| project.own.configurations().first().cloned());
                let mut configurations = project.own.configurations().to_vec();
                configurations.push(name.to_owned());
                project.set_names(configurations, project.own.platforms().to_vec());
                project.note_change(&mut self.project_renames, NameKind::Configuration, |noted| noted.add(name));
                project.copied_configurations.push(CopiedName { name: name.to_owned(), copied_from: copied });
            }
            for platform in &platforms {
                let raw = match copy_from.as_deref().and_then(|source| source_mapping.selection(source, platform)) {
                    Some(copied) => ProjectSelection {
                        configuration: if was_added { name.to_owned() } else { copied.configuration.clone() },
                        platform: copied.platform.clone(),
                        is_built: copied.is_built,
                    },
                    None => ProjectSelection {
                        configuration: if was_added || Self::contains_name(project.own.configurations(), name) {
                            Self::canonical_name(project.own.configurations(), name).unwrap_or_else(|| name.to_owned())
                        } else {
                            project.own.configurations().first().cloned().unwrap_or_else(|| name.to_owned())
                        },
                        platform: platform.clone(),
                        is_built: true,
                    },
                };
                let (configuration, platform_name) = project.own.resolve(&raw.configuration, &raw.platform);
                selections.push((
                    project.path.clone(),
                    name.to_owned(),
                    platform.clone(),
                    ProjectSelection { configuration, platform: platform_name, is_built: raw.is_built },
                ));
            }
        }
        self.configurations.push(name.to_owned());
        self.renames.configurations.add(name);
        for (path, configuration, platform, selection) in selections {
            if let Some(mapping) = self.mappings.get_mut(&path) {
                mapping.insert(&configuration, &platform, selection);
            }
        }
        name.clone_into(&mut self.active_configuration);
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Adds the solution platform `name`, copying from `copy_from` or using the same-named project platforms when `None`, and makes it active
    /// (BUILDCONFIG-041). With `create_project_platforms`, each project that lacks the platform gets it too.
    pub(crate) fn create_platform(&mut self, name: &str, copy_from: Option<&str>, create_project_platforms: bool) -> Result<(), String> {
        Self::check_new_name(name, &self.platforms).map_err(|problem| problem.command_message())?;
        let copy_from = match copy_from.filter(|source| !source.is_empty()) {
            Some(source) => Some(Self::canonical_name(&self.platforms, source).ok_or_else(|| unknown_name("platform", source, &self.platforms))?),
            None => None,
        };
        let configurations = self.configurations.clone();
        let mut selections: Vec<(PathBuf, String, String, ProjectSelection)> = Vec::new();
        for project in &mut self.projects {
            let source_mapping = self.mappings.get(&project.path).cloned().unwrap_or_default();
            let was_added = create_project_platforms && project.is_usable && Self::canonical_name(project.own.platforms(), name).is_none();
            if was_added {
                let copied = source_mapping
                    .selection(configurations.first().map_or("", String::as_str), copy_from.as_deref().unwrap_or(""))
                    .map(|selection| selection.platform.clone())
                    .or_else(|| project.own.platforms().first().cloned());
                let mut platforms = project.own.platforms().to_vec();
                platforms.push(name.to_owned());
                project.set_names(project.own.configurations().to_vec(), platforms);
                project.note_change(&mut self.project_renames, NameKind::Platform, |noted| noted.add(name));
                project.copied_platforms.push(CopiedName { name: name.to_owned(), copied_from: copied });
            }
            for configuration in &configurations {
                let raw = match copy_from.as_deref().and_then(|source| source_mapping.selection(configuration, source)) {
                    Some(copied) => ProjectSelection {
                        configuration: copied.configuration.clone(),
                        platform: if was_added { name.to_owned() } else { copied.platform.clone() },
                        is_built: copied.is_built,
                    },
                    None => ProjectSelection {
                        configuration: configuration.clone(),
                        platform: if was_added || Self::contains_name(project.own.platforms(), name) {
                            Self::canonical_name(project.own.platforms(), name).unwrap_or_else(|| name.to_owned())
                        } else {
                            project.own.platforms().first().cloned().unwrap_or_else(|| name.to_owned())
                        },
                        is_built: true,
                    },
                };
                let (configuration_name, platform_name) = project.own.resolve(&raw.configuration, &raw.platform);
                selections.push((
                    project.path.clone(),
                    configuration.clone(),
                    name.to_owned(),
                    ProjectSelection { configuration: configuration_name, platform: platform_name, is_built: raw.is_built },
                ));
            }
        }
        self.platforms.push(name.to_owned());
        self.renames.platforms.add(name);
        for (path, configuration, platform, selection) in selections {
            if let Some(mapping) = self.mappings.get_mut(&path) {
                mapping.insert(&configuration, &platform, selection);
            }
        }
        name.clone_into(&mut self.active_platform);
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Adds the configuration `name` to the project at `path`, copying settings from `copy_from`. With `create_in_solution`, the solution gets a
    /// configuration of that name too and it becomes active, while the other projects keep their platform in it (BUILDCONFIG-043).
    pub(crate) fn create_project_configuration(&mut self, path: &Path, name: &str, copy_from: Option<&str>, create_in_solution: bool) -> Result<(), String> {
        let project = self.project(path).ok_or_else(|| format!("The solution has no project at {}.", path.display()))?;
        if !project.is_usable {
            return Err(format!("{} could not be loaded, so its configuration cannot be changed.", project.name));
        }
        Self::check_new_name(name, project.own.configurations()).map_err(|problem| problem.command_message())?;
        let copied_from = match copy_from.filter(|source| !source.is_empty()) {
            Some(source) => Some(
                Self::canonical_name(project.own.configurations(), source)
                    .ok_or_else(|| unknown_project_name(&project.name, "configuration", source, project.own.configurations()))?,
            ),
            None => project.own.configurations().first().cloned(),
        };
        if create_in_solution {
            Self::check_new_name(name, &self.configurations).map_err(|problem| problem.command_message())?;
        }
        let platforms = project.own.platforms().to_vec();
        if let Some(target_project) = self.projects.iter_mut().find(|candidate| candidate.path == path) {
            let mut configurations = target_project.own.configurations().to_vec();
            configurations.push(name.to_owned());
            target_project.set_names(configurations, target_project.own.platforms().to_vec());
            target_project.note_change(&mut self.project_renames, NameKind::Configuration, |noted| noted.add(name));
            target_project.copied_configurations.push(CopiedName { name: name.to_owned(), copied_from });
        }
        if create_in_solution {
            let active_platform = self.active_platform.clone();
            let mut selections: Vec<(PathBuf, ProjectSelection)> = Vec::new();
            for candidate in &self.projects {
                if candidate.path == path {
                    let (configuration, platform) = candidate.own.resolve(name, &active_platform);
                    selections.push((candidate.path.clone(), ProjectSelection { configuration, platform, is_built: true }));
                } else {
                    let current = self.selection_for_pair(&candidate.path, &self.active_configuration, &active_platform);
                    selections.push((candidate.path.clone(), ProjectSelection { is_built: current.is_built, ..current }));
                }
            }
            self.configurations.push(name.to_owned());
            self.renames.configurations.add(name);
            for platform in &platforms {
                for (candidate_path, base) in &selections {
                    let Some(known) = self.projects.iter().find(|known_project| known_project.path == *candidate_path) else { continue };
                    let (configuration, platform_name) = if *candidate_path == path {
                        known.own.resolve(name, platform)
                    } else {
                        let selection = self.selection_for_pair(candidate_path, &self.active_configuration, platform);
                        (selection.configuration, selection.platform)
                    };
                    if let Some(mapping) = self.mappings.get_mut(candidate_path) {
                        mapping.insert(name, platform, ProjectSelection { configuration, platform: platform_name, is_built: base.is_built });
                    }
                }
            }
            name.clone_into(&mut self.active_configuration);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Adds the platform `name` to the project at `path`, copying settings from `copy_from`. With `create_in_solution`, the solution gets a platform of that
    /// name too and it becomes active, while the other projects keep their configuration in it (BUILDCONFIG-043).
    pub(crate) fn create_project_platform(&mut self, path: &Path, name: &str, copy_from: Option<&str>, create_in_solution: bool) -> Result<(), String> {
        let project = self.project(path).ok_or_else(|| format!("The solution has no project at {}.", path.display()))?;
        if !project.is_usable {
            return Err(format!("{} could not be loaded, so its platform cannot be changed.", project.name));
        }
        Self::check_new_name(name, project.own.platforms()).map_err(|problem| problem.command_message())?;
        let copied_from = match copy_from.filter(|source| !source.is_empty()) {
            Some(source) => Some(
                Self::canonical_name(project.own.platforms(), source)
                    .ok_or_else(|| unknown_project_name(&project.name, "platform", source, project.own.platforms()))?,
            ),
            None => project.own.platforms().first().cloned(),
        };
        if create_in_solution {
            Self::check_new_name(name, &self.platforms).map_err(|problem| problem.command_message())?;
        }
        let configurations = self.configurations.clone();
        if let Some(target_project) = self.projects.iter_mut().find(|candidate| candidate.path == path) {
            let mut platforms = target_project.own.platforms().to_vec();
            platforms.push(name.to_owned());
            target_project.set_names(target_project.own.configurations().to_vec(), platforms);
            target_project.note_change(&mut self.project_renames, NameKind::Platform, |noted| noted.add(name));
            target_project.copied_platforms.push(CopiedName { name: name.to_owned(), copied_from });
        }
        if create_in_solution {
            let active_configuration = self.active_configuration.clone();
            self.platforms.push(name.to_owned());
            self.renames.platforms.add(name);
            for configuration in &configurations {
                for candidate in &self.projects {
                    let current = self.selection_for_pair(&candidate.path, configuration, &self.active_platform);
                    let (configuration_name, platform_name) = if candidate.path == path {
                        candidate.own.resolve(configuration, name)
                    } else {
                        let base_configuration = if configuration.eq_ignore_ascii_case(&active_configuration) {
                            self.selection_for_pair(&candidate.path, configuration, &self.active_platform).configuration
                        } else {
                            current.configuration.clone()
                        };
                        candidate.own.resolve(&base_configuration, &current.platform)
                    };
                    if let Some(mapping) = self.mappings.get_mut(&candidate.path) {
                        mapping.insert(
                            configuration,
                            name,
                            ProjectSelection { configuration: configuration_name, platform: platform_name, is_built: current.is_built },
                        );
                    }
                }
            }
            name.clone_into(&mut self.active_platform);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Renames the solution configuration `old` to `new`, or, with `project`, the configuration of that project (BUILDCONFIG-045).
    pub(crate) fn rename_configuration(&mut self, project: Option<&Path>, old: &str, new: &str) -> Result<(), String> {
        if let Some(path) = project {
            return self.rename_project_name(path, old, new, NameKind::Configuration);
        }
        let old = Self::canonical_name(&self.configurations, old).ok_or_else(|| unknown_name("configuration", old, &self.configurations))?;
        Self::check_renamed_name(new, &old, &self.configurations).map_err(|problem| problem.command_message())?;
        if old == new {
            return Ok(());
        }
        for configuration in &mut self.configurations {
            if configuration.eq_ignore_ascii_case(&old) {
                new.clone_into(configuration);
            }
        }
        self.renames.configurations.rename(&old, new);
        self.rename_solution_mappings(NameKind::Configuration, &old, new);
        if self.active_configuration.eq_ignore_ascii_case(&old) {
            new.clone_into(&mut self.active_configuration);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Renames the solution platform `old` to `new`, or, with `project`, the platform of that project (BUILDCONFIG-045).
    pub(crate) fn rename_platform(&mut self, project: Option<&Path>, old: &str, new: &str) -> Result<(), String> {
        if let Some(path) = project {
            return self.rename_project_name(path, old, new, NameKind::Platform);
        }
        let old = Self::canonical_name(&self.platforms, old).ok_or_else(|| unknown_name("platform", old, &self.platforms))?;
        Self::check_renamed_name(new, &old, &self.platforms).map_err(|problem| problem.command_message())?;
        if old == new {
            return Ok(());
        }
        for platform in &mut self.platforms {
            if platform.eq_ignore_ascii_case(&old) {
                new.clone_into(platform);
            }
        }
        self.renames.platforms.rename(&old, new);
        self.rename_solution_mappings(NameKind::Platform, &old, new);
        if self.active_platform.eq_ignore_ascii_case(&old) {
            new.clone_into(&mut self.active_platform);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Removes the solution configuration `old`, or, with `project`, the configuration of that project (BUILDCONFIG-046). The last one cannot be removed.
    /// With `remove_from_projects`, a removed solution configuration is also taken out of the projects that no longer use it.
    pub(crate) fn remove_configuration(&mut self, project: Option<&Path>, old: &str, remove_from_projects: bool) -> Result<(), String> {
        if let Some(path) = project {
            return self.remove_project_name(path, old, NameKind::Configuration);
        }
        let old = Self::canonical_name(&self.configurations, old).ok_or_else(|| unknown_name("configuration", old, &self.configurations))?;
        if self.configurations.len() <= 1 {
            return Err("The last configuration cannot be removed.".to_owned());
        }
        let remaining: Vec<String> = self.configurations.iter().filter(|configuration| !configuration.eq_ignore_ascii_case(&old)).cloned().collect();
        self.configurations = remaining;
        self.renames.configurations.remove(&old);
        self.keep_mappings_of_existing_pairs();
        if self.active_configuration.eq_ignore_ascii_case(&old) {
            self.active_configuration = self.configurations.first().cloned().unwrap_or_default();
        }
        if remove_from_projects {
            self.remove_unused_project_name(NameKind::Configuration, &old);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Removes the solution platform `old`, or, with `project`, the platform of that project (BUILDCONFIG-046). The last one cannot be removed.
    pub(crate) fn remove_platform(&mut self, project: Option<&Path>, old: &str, remove_from_projects: bool) -> Result<(), String> {
        if let Some(path) = project {
            return self.remove_project_name(path, old, NameKind::Platform);
        }
        let old = Self::canonical_name(&self.platforms, old).ok_or_else(|| unknown_name("platform", old, &self.platforms))?;
        if self.platforms.len() <= 1 {
            return Err("The last platform cannot be removed.".to_owned());
        }
        let remaining: Vec<String> = self.platforms.iter().filter(|platform| !platform.eq_ignore_ascii_case(&old)).cloned().collect();
        self.platforms = remaining;
        self.renames.platforms.remove(&old);
        self.keep_mappings_of_existing_pairs();
        if self.active_platform.eq_ignore_ascii_case(&old) {
            self.active_platform = self.platforms.first().cloned().unwrap_or_default();
        }
        if remove_from_projects {
            self.remove_unused_project_name(NameKind::Platform, &old);
        }
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Returns the project at `path`.
    pub(crate) fn project(&self, path: &Path) -> Option<&ModelProject> {
        self.projects.iter().find(|project| project.path == path)
    }

    /// Returns the solution's configurations, platforms and mappings as the solution file is to say them (BUILDCONFIG-050).
    pub(crate) fn solution_configurations(&self) -> SolutionConfigurations {
        SolutionConfigurations::new(self.configurations.clone(), self.platforms.clone(), self.mappings.clone())
    }

    /// Returns what the solution file is to say, with everything that was not changed since it was read or written last as the file has it (BUILDCONFIG-055).
    /// A project's name for a configuration can differ from what the file says, when the project does not have that one or when it is spelled otherwise.
    pub(crate) fn configurations_to_save(&self) -> SolutionConfigurations {
        let shown = self.solution_configurations();
        let mut mappings = HashMap::new();
        for (path, mapping) in shown.mappings() {
            let mut written = ProjectMapping::default();
            for (configuration, platform) in self.configurations.iter().flat_map(|name| self.platforms.iter().map(move |platform| (name, platform))) {
                let Some(chosen) = mapping.selection(configuration, platform) else { continue };
                let before = self.parsed_mappings.get(path).and_then(|earlier| earlier.selection(configuration, platform));
                let in_file = before.map(|earlier| (earlier, self.parsed.selection_for(path, configuration, platform)));
                let mut selection = chosen.clone();
                if let Some((_, named)) = in_file.as_ref().filter(|(earlier, _)| earlier.configuration == chosen.configuration) {
                    named.configuration.clone_into(&mut selection.configuration);
                }
                match &in_file {
                    Some((earlier, named)) if earlier.platform == chosen.platform => named.platform.clone_into(&mut selection.platform),
                    // The file writes this one platform as the solution does.
                    Some(_) | None if is_any_cpu(&chosen.platform) && is_any_cpu(platform) => platform.clone_into(&mut selection.platform),
                    Some(_) | None => {}
                }
                written.insert(configuration, platform, selection);
            }
            mappings.insert(path.clone(), written);
        }
        SolutionConfigurations::new(self.configurations.clone(), self.platforms.clone(), mappings)
            .with_renames(self.renames.clone(), self.project_renames.clone())
    }

    /// Takes in that the solution file says now what `saved`, which was this model when the writing began, wanted of it.
    pub(crate) fn note_saved(&mut self, saved: &Self) {
        self.parsed = saved.configurations_to_save().with_renames(ConfigurationRenames::default(), HashMap::new());
        self.renames = self.renames.since(&saved.renames);
        for (path, renames) in &mut self.project_renames {
            if let Some(written) = saved.project_renames.get(path) {
                *renames = renames.since(written);
            }
        }
        self.parsed_mappings.clone_from(&saved.mappings);
        if self.revision == saved.revision {
            self.is_solution_dirty = false;
        }
    }

    /// Returns whether any solution or project file has changes that are not saved.
    pub(crate) fn has_unsaved_changes(&self) -> bool {
        self.is_solution_dirty || self.projects.iter().any(ModelProject::is_dirty)
    }

    /// Returns the paths of the files that hold what differs between this model and `earlier`, the model that this one was made from: the solution file
    /// first, then the project files in the order of the projects (BUILDCONFIG-065). The solution file holds the solution's names and what each project is
    /// built as; it also counts when only this model marks it as unsaved. A project file holds the project's own names. The active pair is in no file.
    pub(crate) fn files_changed_since(&self, earlier: &Self) -> Vec<&Path> {
        let is_solution_changed = self.configurations != earlier.configurations
            || self.platforms != earlier.platforms
            || self.mappings != earlier.mappings
            || (self.is_solution_dirty && !earlier.is_solution_dirty);
        let solution = is_solution_changed.then_some(self.solution_path.as_path());
        // No change adds, removes or reorders projects, so the two lists go side by side.
        let projects = self.projects.iter().zip(&earlier.projects).filter(|(now, before)| now != before).map(|(now, _)| now.path.as_path());
        solution.into_iter().chain(projects).collect()
    }

    /// Returns the spelling of the project's name in class, or an error listing what the project has.
    fn project_canonical(project: &ModelProject, kind: NameKind, name: &str) -> Result<String, String> {
        let names = kind.names(&project.own);
        Self::canonical_name(names, name).ok_or_else(|| unknown_project_name(&project.name, kind.word(), name, names))
    }

    /// Renames one of the project's configurations or platforms.
    fn rename_project_name(&mut self, path: &Path, old: &str, new: &str, kind: NameKind) -> Result<(), String> {
        let project = self.project(path).ok_or_else(|| format!("The solution has no project at {}.", path.display()))?;
        if !project.is_usable {
            return Err(format!("{} could not be loaded, so its names cannot be changed.", project.name));
        }
        let names = kind.names(&project.own);
        let old_canonical = Self::canonical_name(names, old).ok_or_else(|| unknown_project_name(&project.name, kind.word(), old, names))?;
        Self::check_renamed_name(new, &old_canonical, names).map_err(|problem| problem.command_message())?;
        if old_canonical == new {
            return Ok(());
        }
        if let Some(target_project) = self.projects.iter_mut().find(|candidate| candidate.path == path) {
            let rename = |name: &String| if name.eq_ignore_ascii_case(&old_canonical) { new.to_owned() } else { name.clone() };
            let configurations: Vec<String> = match kind {
                NameKind::Configuration => target_project.own.configurations().iter().map(rename).collect(),
                NameKind::Platform => target_project.own.configurations().to_vec(),
            };
            let platforms: Vec<String> = match kind {
                NameKind::Platform => target_project.own.platforms().iter().map(rename).collect(),
                NameKind::Configuration => target_project.own.platforms().to_vec(),
            };
            target_project.set_names(configurations, platforms);
            target_project.note_change(&mut self.project_renames, kind, |noted| noted.rename(&old_canonical, new));
            let copied = match kind {
                NameKind::Configuration => &mut target_project.copied_configurations,
                NameKind::Platform => &mut target_project.copied_platforms,
            };
            for entry in copied {
                if entry.name.eq_ignore_ascii_case(&old_canonical) {
                    new.clone_into(&mut entry.name);
                }
                if entry.copied_from.as_ref().is_some_and(|source| source.eq_ignore_ascii_case(&old_canonical)) {
                    entry.copied_from = Some(new.to_owned());
                }
            }
        }
        self.replace_in_mappings(path, &old_canonical, new, kind);
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Removes one of the project's configurations or platforms, when it is not the last one.
    fn remove_project_name(&mut self, path: &Path, old: &str, kind: NameKind) -> Result<(), String> {
        let project = self.project(path).ok_or_else(|| format!("The solution has no project at {}.", path.display()))?;
        if !project.is_usable {
            return Err(format!("{} could not be loaded, so its names cannot be changed.", project.name));
        }
        let old_canonical = Self::project_canonical(project, kind, old)?;
        if kind.names(&project.own).len() <= 1 {
            return Err(format!("The last {} cannot be removed.", kind.word()));
        }
        let first_remaining = kind.names(&project.own).iter().find(|name| !name.eq_ignore_ascii_case(&old_canonical)).cloned().unwrap_or_default();
        if let Some(target_project) = self.projects.iter_mut().find(|candidate| candidate.path == path) {
            let keep = |name: &String| !name.eq_ignore_ascii_case(&old_canonical);
            let configurations: Vec<String> = match kind {
                NameKind::Configuration => target_project.own.configurations().iter().filter(|name| keep(name)).cloned().collect(),
                NameKind::Platform => target_project.own.configurations().to_vec(),
            };
            let platforms: Vec<String> = match kind {
                NameKind::Platform => target_project.own.platforms().iter().filter(|name| keep(name)).cloned().collect(),
                NameKind::Configuration => target_project.own.platforms().to_vec(),
            };
            target_project.set_names(configurations, platforms);
            target_project.note_change(&mut self.project_renames, kind, |noted| noted.remove(&old_canonical));
            let copied = match kind {
                NameKind::Configuration => &mut target_project.copied_configurations,
                NameKind::Platform => &mut target_project.copied_platforms,
            };
            copied.retain(|entry| !entry.name.eq_ignore_ascii_case(&old_canonical));
        }
        self.replace_in_mappings(path, &old_canonical, &first_remaining, kind);
        self.is_solution_dirty = true;
        self.touch();
        Ok(())
    }

    /// Renames the pair keys of every mapping that uses `old`, for the configurations or the platforms as `kind` says.
    fn rename_solution_mappings(&mut self, kind: NameKind, old: &str, new: &str) {
        let configurations = self.configurations.clone();
        let platforms = self.platforms.clone();
        for mapping in self.mappings.values_mut() {
            let mut renamed = ProjectMapping::default();
            for configuration in &configurations {
                for platform in &platforms {
                    let source_configuration = match kind {
                        NameKind::Configuration if configuration.eq_ignore_ascii_case(new) => old,
                        NameKind::Configuration | NameKind::Platform => configuration.as_str(),
                    };
                    let source_platform = match kind {
                        NameKind::Platform if platform.eq_ignore_ascii_case(new) => old,
                        NameKind::Configuration | NameKind::Platform => platform.as_str(),
                    };
                    if let Some(selection) = mapping.selection(source_configuration, source_platform) {
                        renamed.insert(configuration, platform, selection.clone());
                    }
                }
            }
            *mapping = renamed;
        }
    }

    /// Replaces `old` by `new` in the selections of the project at `path`, for the configurations or the platforms, whichever `kind` says.
    fn replace_in_mappings(&mut self, path: &Path, old: &str, new: &str, kind: NameKind) {
        let Some(old_mapping) = self.mappings.get(path).cloned() else { return };
        let configurations = self.configurations.clone();
        let platforms = self.platforms.clone();
        let mut mapping = ProjectMapping::default();
        for configuration in &configurations {
            for platform in &platforms {
                if let Some(selection) = old_mapping.selection(configuration, platform) {
                    let mut selection = selection.clone();
                    match kind {
                        NameKind::Configuration if selection.configuration.eq_ignore_ascii_case(old) => new.clone_into(&mut selection.configuration),
                        NameKind::Platform if selection.platform.eq_ignore_ascii_case(old) => new.clone_into(&mut selection.platform),
                        NameKind::Configuration | NameKind::Platform => {}
                    }
                    mapping.insert(configuration, platform, selection);
                }
            }
        }
        self.mappings.insert(path.to_path_buf(), mapping);
    }

    /// Drops the selections of pairs that are no longer a configuration and a platform of the solution.
    fn keep_mappings_of_existing_pairs(&mut self) {
        let configurations = self.configurations.clone();
        let platforms = self.platforms.clone();
        for mapping in self.mappings.values_mut() {
            let old = mapping.clone();
            let mut kept = ProjectMapping::default();
            for configuration in &configurations {
                for platform in &platforms {
                    if let Some(selection) = old.selection(configuration, platform) {
                        kept.insert(configuration, platform, selection.clone());
                    }
                }
            }
            *mapping = kept;
        }
    }

    /// Takes `old` out of the projects that no longer use it in any remaining pair, when they have another name left.
    fn remove_unused_project_name(&mut self, kind: NameKind, old: &str) {
        let configurations = self.configurations.clone();
        let platforms = self.platforms.clone();
        for index in 0..self.projects.len() {
            let path = self.projects.get(index).map(|project| project.path.clone());
            let Some(path) = path else { continue };
            let Some(project) = self.projects.get(index) else { continue };
            if !project.is_usable || kind.names(&project.own).len() <= 1 {
                continue;
            }
            let is_used = configurations.iter().any(|configuration| {
                platforms.iter().any(|platform| {
                    self.mappings
                        .get(&path)
                        .and_then(|mapping| mapping.selection(configuration, platform))
                        .is_some_and(|selection| kind.selection_name(selection).eq_ignore_ascii_case(old))
                })
            });
            if is_used {
                continue;
            }
            if let Some(target_project) = self.projects.get_mut(index) {
                let keep = |name: &String| !name.eq_ignore_ascii_case(old);
                let kept_configurations: Vec<String> = match kind {
                    NameKind::Configuration => target_project.own.configurations().iter().filter(|name| keep(name)).cloned().collect(),
                    NameKind::Platform => target_project.own.configurations().to_vec(),
                };
                let kept_platforms: Vec<String> = match kind {
                    NameKind::Platform => target_project.own.platforms().iter().filter(|name| keep(name)).cloned().collect(),
                    NameKind::Configuration => target_project.own.platforms().to_vec(),
                };
                target_project.set_names(kept_configurations, kept_platforms);
                target_project.note_change(&mut self.project_renames, kind, |noted| noted.remove(old));
            }
        }
    }

    /// Grows the revision by one.
    fn touch(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

/// Whether a name is a configuration or a platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameKind {
    /// A configuration.
    Configuration,
    /// A platform.
    Platform,
}

impl NameKind {
    /// Returns the word for one of them.
    const fn word(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Platform => "platform",
        }
    }

    /// Returns the configuration or platform names of `project`.
    fn names(self, project: &ProjectConfigurations) -> &[String] {
        match self {
            Self::Configuration => project.configurations(),
            Self::Platform => project.platforms(),
        }
    }

    /// Returns what `renames` says of the configurations or the platforms.
    const fn renames(self, renames: &mut ConfigurationRenames) -> &mut NameRenames {
        match self {
            Self::Configuration => &mut renames.configurations,
            Self::Platform => &mut renames.platforms,
        }
    }

    /// Returns the configuration or platform that `selection` chooses.
    fn selection_name(self, selection: &ProjectSelection) -> &str {
        match self {
            Self::Configuration => &selection.configuration,
            Self::Platform => &selection.platform,
        }
    }
}

/// Returns the error message for an unknown solution name, listing the known ones (BUILDCONFIG-060).
pub(crate) fn unknown_name(kind: &str, name: &str, known: &[String]) -> String {
    format!("The solution has no {kind} \"{name}\". Known {kind}s: {}.", known.join(", "))
}

/// Returns the error message for an unknown name of a project.
fn unknown_project_name(project: &str, kind: &str, name: &str, known: &[String]) -> String {
    format!("{project} has no {kind} \"{name}\". Known {kind}s: {}.", known.join(", "))
}

/// Returns how `path` is named in the solution, with its folder in parentheses when two projects share a name.
pub(crate) fn project_name(path: &Path, names: &HashMap<PathBuf, String>) -> String {
    let base = names.get(path).cloned().unwrap_or_else(|| path.file_stem().map_or_default(|stem| stem.to_string_lossy().into_owned()));
    let count = names.values().filter(|name| name.eq_ignore_ascii_case(&base)).count();
    if count <= 1 {
        return base;
    }
    let folder = path.parent().and_then(Path::file_name).map_or_default(|name| name.to_string_lossy().into_owned());
    format!("{base} ({folder})")
}

/// Returns whether `platform` is Any CPU, in the spelling of solutions or of projects.
fn is_any_cpu(platform: &str) -> bool {
    platform.eq_ignore_ascii_case("Any CPU") || platform.eq_ignore_ascii_case("AnyCPU")
}

/// Puts `projects` in alphabetical order (BUILDCONFIG-031).
fn sort_by_name(projects: &mut [ModelProject]) {
    projects.sort_by(|first, second| first.name.to_lowercase().cmp(&second.name.to_lowercase()).then_with(|| first.name.cmp(&second.name)));
}

/// Builds the mapping of `path` for every solution pair, resolving each mapped name to the project's own names (BUILDCONFIG-023).
fn mapping_for(parsed: &SolutionConfigurations, path: &Path, own: &ProjectConfigurations, configurations: &[String], platforms: &[String]) -> ProjectMapping {
    let mut mapping = ProjectMapping::default();
    for configuration in configurations {
        for platform in platforms {
            let raw = parsed.selection_for(path, configuration, platform);
            let (project_configuration, project_platform) = own.resolve(&raw.configuration, &raw.platform);
            mapping.insert(
                configuration,
                platform,
                ProjectSelection { configuration: project_configuration, platform: project_platform, is_built: raw.is_built },
            );
        }
    }
    mapping
}

#[cfg(test)]
#[path = "../tests/unit/configuration_model.rs"]
mod tests;
