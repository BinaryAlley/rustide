//! The [`RememberedConfigurationsFile`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;
use serde_json::{Map, Value};

use crate::{
    RememberedConfigurationsFileError, StartupChoice,
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT, take_newer_format},
};

/// The format that this Rustide reads and writes.
const CURRENT_FORMAT: u64 = 1;

/// The name of the list in the file.
const SOLUTIONS: &str = "solutions";

/// How many solutions the file remembers.
const CAPACITY: usize = 100;

/// The fields of one remembered solution.
const PATH: &str = "path";
/// The field of the configuration chosen last for a solution.
const CONFIGURATION: &str = "configuration";
/// The field of the platform chosen last for a solution.
const PLATFORM: &str = "platform";
/// The field of the startup project chosen last for a solution.
const STARTUP_PROJECT: &str = "startupProject";
/// The field that says what is started, unless it is the startup project.
const STARTUP_CHOICE: &str = "startupChoice";

/// The configuration, platform and startup project chosen last for one solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedConfiguration {
    /// The absolute path of the solution file.
    pub solution_path: PathBuf,
    /// The solution configuration chosen last.
    pub configuration: String,
    /// The solution platform chosen last.
    pub platform: String,
    /// The absolute path of the startup project chosen last, when one was chosen (STARTBAR-013).
    pub startup_project: Option<PathBuf>,
    /// Which of the ways to say what is started was chosen last (REFS-058).
    pub startup_choice: StartupChoice,
}

/// What an entry gets besides the pair, where `None` keeps what the solution had.
#[derive(Clone, Copy, Default)]
struct StartupPart<'part> {
    /// The startup project.
    project: Option<&'part Path>,
    /// Which of the ways to say what is started.
    choice: Option<&'part StartupChoice>,
}

/// The file beside the settings that keeps the active configuration and platform of each solution (BUILDCONFIG-022), and its startup project
/// (STARTBAR-013). Several Rustides can use it at once.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedConfigurationsFile {
    /// The file.
    file: ConfigurationFile,
}

impl RememberedConfigurationsFile {
    /// Names the file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::RememberedConfigurations, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Reads the remembered pairs. Without a file the list is empty, and entries without a full path and both names are left out.
    ///
    /// # Errors
    ///
    /// Returns [`RememberedConfigurationsFileError::Unusable`] when the file cannot be read or makes no sense, after which it has another name; and
    /// [`RememberedConfigurationsFileError::Newer`] when a newer Rustide wrote it.
    pub fn read(&self) -> Result<Vec<RememberedConfiguration>, RememberedConfigurationsFileError> {
        let mut kept = self.file.read()?;
        self.check_format(&mut kept)?;
        Ok(remembered_in(&kept))
    }

    /// Remembers `configuration` and `platform` for the solution at `solution_path`, replacing the pair it had, and keeping the newest first. The startup
    /// project remembered for the solution and everything else in the file stay. A new file takes the place of the old one in one step.
    ///
    /// # Errors
    ///
    /// Returns [`RememberedConfigurationsFileError::Unusable`] when the file cannot be read or written, and [`RememberedConfigurationsFileError::Newer`]
    /// when a newer Rustide wrote it. Either way the file is as it was.
    pub fn remember(&self, solution_path: &Path, configuration: &str, platform: &str) -> Result<(), RememberedConfigurationsFileError> {
        self.remember_entry(solution_path, configuration, platform, StartupPart::default())
    }

    /// Remembers `startup_project` as the startup project of the solution at `solution_path`, together with `configuration` and `platform`, its active pair,
    /// replacing what the solution had, and keeping the newest first. Everything else in the file stays. A new file takes the place of the old one in one
    /// step.
    ///
    /// # Errors
    ///
    /// Returns [`RememberedConfigurationsFileError::Unusable`] when the file cannot be read or written, and [`RememberedConfigurationsFileError::Newer`]
    /// when a newer Rustide wrote it. Either way the file is as it was.
    pub fn remember_startup_project(
        &self,
        solution_path: &Path,
        configuration: &str,
        platform: &str,
        startup_project: &Path,
    ) -> Result<(), RememberedConfigurationsFileError> {
        self.remember_entry(solution_path, configuration, platform, StartupPart { project: Some(startup_project), choice: None })
    }

    /// Remembers `startup_choice` for the solution at `solution_path`, together with `configuration` and `platform`, its active pair, as
    /// [`Self::remember_startup_project`] remembers a startup project, which stays (REFS-058).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::remember_startup_project`] returns.
    pub fn remember_startup_choice(
        &self,
        solution_path: &Path,
        configuration: &str,
        platform: &str,
        startup_choice: &StartupChoice,
    ) -> Result<(), RememberedConfigurationsFileError> {
        self.remember_entry(solution_path, configuration, platform, StartupPart { project: None, choice: Some(startup_choice) })
    }

    /// Writes the entry of the solution at `solution_path` with `configuration`, `platform` and `startup`.
    fn remember_entry(
        &self,
        solution_path: &Path,
        configuration: &str,
        platform: &str,
        startup: StartupPart<'_>,
    ) -> Result<(), RememberedConfigurationsFileError> {
        let path = PathBuf::from(solution_path);
        self.file.change(|kept| {
            self.check_format(kept)?;
            let (same, mut entries): (Vec<Value>, Vec<Value>) = remembered_values_in(kept).into_iter().partition(|value| is_for_solution(value, &path));
            let kept_project = same.first().and_then(|value| value.get(STARTUP_PROJECT)).cloned();
            let kept_choice = same.first().and_then(|value| value.get(STARTUP_CHOICE)).cloned();
            let choice = startup.choice.map_or(kept_choice, StartupChoice::to_json);
            let project = startup.project.map(|project| Value::from(project.to_string_lossy().into_owned())).or(kept_project);
            let mut entry = Map::from_iter([
                (PATH.to_owned(), Value::from(path.to_string_lossy().into_owned())),
                (CONFIGURATION.to_owned(), Value::from(configuration)),
                (PLATFORM.to_owned(), Value::from(platform)),
            ]);
            entry.extend(project.map(|project| (STARTUP_PROJECT.to_owned(), project)));
            entry.extend(choice.map(|choice| (STARTUP_CHOICE.to_owned(), choice)));
            entries.insert(0, Value::Object(entry));
            entries.truncate(CAPACITY);
            kept.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
            kept.insert(SOLUTIONS.to_owned(), Value::Array(entries));
            Ok::<(), RememberedConfigurationsFileError>(())
        })
    }

    /// Takes the number of the format out of `kept`.
    ///
    /// # Errors
    ///
    /// Returns [`RememberedConfigurationsFileError::Newer`] when it is higher than the one that this Rustide knows.
    fn check_format(&self, kept: &mut Map<String, Value>) -> Result<(), RememberedConfigurationsFileError> {
        take_newer_format(kept, CURRENT_FORMAT)
            .map_or(Ok(()), |format| Err(RememberedConfigurationsFileError::Newer { path: self.path().to_path_buf(), format }))
    }
}

/// Returns the remembered pairs in `kept`, each solution once.
fn remembered_in(kept: &Map<String, Value>) -> Vec<RememberedConfiguration> {
    remembered_values_in(kept).iter().filter_map(entry_of).collect()
}

/// Returns the objects of the list in `kept`, in order.
fn remembered_values_in(kept: &Map<String, Value>) -> Vec<Value> {
    kept.get(SOLUTIONS).and_then(Value::as_array).into_iter().flatten().cloned().collect()
}

/// Returns whether `value` is a remembered entry for the solution at `path`.
fn is_for_solution(value: &Value, path: &Path) -> bool {
    value.get(PATH).and_then(Value::as_str).is_some_and(|known| is_same_path(Path::new(known), path))
}

/// Returns the remembered pair that `value` holds, when it is complete.
fn entry_of(value: &Value) -> Option<RememberedConfiguration> {
    let solution_path = PathBuf::from(value.get(PATH)?.as_str()?);
    let configuration = value.get(CONFIGURATION)?.as_str()?.to_owned();
    let platform = value.get(PLATFORM)?.as_str()?.to_owned();
    if !solution_path.is_absolute() || configuration.trim().is_empty() || platform.trim().is_empty() {
        return None;
    }
    let startup_project = value.get(STARTUP_PROJECT).and_then(Value::as_str).map(PathBuf::from).filter(|project| project.is_absolute());
    let startup_choice = value.get(STARTUP_CHOICE).map_or_default(StartupChoice::of_json);
    Some(RememberedConfiguration { solution_path, configuration, platform, startup_project, startup_choice })
}

#[cfg(test)]
#[path = "../tests/unit/remembered_configurations.rs"]
mod tests;
