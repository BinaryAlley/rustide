//! The [`ProjectChoicesFile`] type.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::{
    ProjectChoices, ProjectChoicesFileError, UsedProjectKind,
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT, take_newer_format},
};

/// The format that this Rustide reads and writes. It goes up only when an older Rustide would misread the file.
const CURRENT_FORMAT: u64 = 1;

/// The name of the locations in the file.
const LOCATIONS: &str = "locations";

/// The name of the box for the same directory in the file.
const SAME_DIRECTORY: &str = "sameDirectory";

/// The name of the kinds in the file, each of which has a [`KIND`], a [`LANGUAGE`] and a [`GROUP`].
const KINDS: &str = "kinds";

/// The name of the short name of a kind.
const KIND: &str = "kind";

/// The name of the language of a kind, which is null for a kind that is for none.
const LANGUAGE: &str = "language";

/// The name of what the .NET SDK names a kind by, which is left out when that is not known.
const GROUP: &str = "group";

/// The file beside the settings that keeps what was chosen for the projects that were created last (NEWPROJ-113). Several Rustides can use it at once.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectChoicesFile {
    /// The file.
    file: ConfigurationFile,
}

impl ProjectChoicesFile {
    /// How many locations and how many kinds the file keeps.
    pub const CAPACITY: usize = 10;

    /// Names the file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::ProjectChoices, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Reads the choices. Without a file there are none, and what makes no sense among them is left out.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectChoicesFileError::Unusable`] when the file cannot be read or makes no sense, after which it has another name; and
    /// [`ProjectChoicesFileError::Newer`] when a newer Rustide wrote it.
    pub fn read(&self) -> Result<ProjectChoices, ProjectChoicesFileError> {
        let mut kept = self.file.read()?;
        self.check_format(&mut kept)?;
        Ok(choices_in(&kept))
    }

    /// Lets `change` change the choices that are in the file now, whoever wrote them, and returns them. Everything else in the file stays. A new file takes
    /// the place of the old one in one step.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectChoicesFileError::Unusable`] when the file cannot be read or written, and [`ProjectChoicesFileError::Newer`] when a newer Rustide
    /// wrote it. Either way the file is as it was.
    pub fn change(&self, change: impl FnOnce(&mut ProjectChoices)) -> Result<ProjectChoices, ProjectChoicesFileError> {
        let mut choices = ProjectChoices::default();
        self.file.change(|kept| {
            self.check_format(kept)?;
            choices = choices_in(kept);
            change(&mut choices);
            choices.locations.truncate(Self::CAPACITY);
            choices.kinds.truncate(Self::CAPACITY);
            let kinds = choices.kinds.iter().map(entry_of).collect();
            kept.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
            kept.insert(LOCATIONS.to_owned(), json!(choices.locations));
            kept.insert(SAME_DIRECTORY.to_owned(), choices.is_same_directory.into());
            kept.insert(KINDS.to_owned(), Value::Array(kinds));
            Ok::<(), ProjectChoicesFileError>(())
        })?;
        Ok(choices)
    }

    /// Takes the number of the format out of `kept`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectChoicesFileError::Newer`] when it is higher than the one that this Rustide knows.
    fn check_format(&self, kept: &mut Map<String, Value>) -> Result<(), ProjectChoicesFileError> {
        take_newer_format(kept, CURRENT_FORMAT).map_or(Ok(()), |format| Err(ProjectChoicesFileError::Newer { path: self.path().to_path_buf(), format }))
    }
}

/// Returns the choices in `kept`.
fn choices_in(kept: &Map<String, Value>) -> ProjectChoices {
    let listed = |name: &str| kept.get(name).and_then(Value::as_array).into_iter().flatten();
    let locations = listed(LOCATIONS).filter_map(Value::as_str).filter(|location| Path::new(location).is_absolute()).map(str::to_owned);
    ProjectChoices {
        locations: locations.take(ProjectChoicesFile::CAPACITY).collect(),
        is_same_directory: kept.get(SAME_DIRECTORY).and_then(Value::as_bool).unwrap_or_default(),
        kinds: listed(KINDS).filter_map(kind_in).take(ProjectChoicesFile::CAPACITY).collect(),
    }
}

/// Returns the entry for `used`, without a group when none is known.
fn entry_of(used: &UsedProjectKind) -> Value {
    let mut entry = json!({ KIND: used.kind, LANGUAGE: used.language });
    if let (Some(fields), Some(group)) = (entry.as_object_mut(), &used.group) {
        fields.insert(GROUP.to_owned(), group.clone().into());
    }
    entry
}

/// Returns the kind that `entry` names, if it is one.
fn kind_in(entry: &Value) -> Option<UsedProjectKind> {
    let kind = entry.get(KIND)?.as_str().filter(|name| !name.is_empty())?.to_owned();
    let group = entry.get(GROUP).and_then(Value::as_str).map(str::to_owned);
    match entry.get(LANGUAGE) {
        None | Some(Value::Null) => Some(UsedProjectKind { kind, language: None, group }),
        Some(language) => Some(UsedProjectKind { kind, language: Some(language.as_str()?.to_owned()), group }),
    }
}
