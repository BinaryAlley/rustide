//! The [`LaunchProfilesFile`] type.

use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read as _},
    path::{Path, PathBuf},
};

use rustide_platform::part_key;
use rustide_text::{EncodingDetection, LineEnding, TextEncoding};

use crate::{
    FileFingerprint, FileSave, LaunchAction, LaunchProfile, LaunchProfileKey, LaunchProfilesError, LaunchProject, SolutionSaves, TextFile,
    ordered_json::OrderedJson, solution_file::resolve_path,
};

/// The field with the name of a profile.
pub(crate) const NAME: &str = "Name";
/// The field with the projects of a profile.
pub(crate) const PROJECTS: &str = "Projects";
/// The field with the path of a project.
pub(crate) const PATH: &str = "Path";
/// The field with the action of a project.
pub(crate) const ACTION: &str = "Action";

/// The most bytes that a file is read with.
const MOST_BYTES: usize = 4 * 1024 * 1024;
/// The most bytes that the path of a project has.
const LONGEST_PATH: usize = 4_096;
/// The most characters that the name of a profile has.
pub(crate) const LONGEST_NAME: usize = 200;
/// How often a change is made anew because another program has written the file meanwhile.
pub(crate) const MOST_ATTEMPTS: usize = 5;

/// Says whether a file may be written, right before it is.
pub(crate) type WriteCheck<'check> = &'check dyn Fn(&Path) -> Result<(), String>;

/// One of the two files with the launch profiles of a solution (REFS-044). Others write it too, so nothing in it is trusted, and what Rustide does not know
/// in it stays as it is (REFS-061).
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LaunchProfilesFile {
    /// The file.
    path: PathBuf,
    /// Whether it is the one that is shared with others.
    is_shared: bool,
}

/// What a file holds.
pub(crate) struct Content {
    /// The entries of its list.
    entries: Vec<OrderedJson>,
    /// Its text as it was read, empty when there is no file.
    text: String,
    /// Its encoding.
    encoding: TextEncoding,
    /// Its line breaks.
    line_ending: LineEnding,
    /// What tells whether another program has changed it since, or `None` when there is no file.
    fingerprint: Option<FileFingerprint>,
}

impl Content {
    /// Returns the entries of the list.
    pub(crate) const fn entries(&self) -> &Vec<OrderedJson> {
        &self.entries
    }

    /// Returns the entries of the list, for changing them.
    pub(crate) const fn entries_mut(&mut self) -> &mut Vec<OrderedJson> {
        &mut self.entries
    }
}

impl LaunchProfilesFile {
    /// Names the file of the solution at `solution_path` that is shared, or the user's own, which does not have to exist.
    pub(crate) fn new(solution_path: &Path, is_shared: bool) -> Self {
        Self { path: solution_path.with_extension(if is_shared { "slnLaunch" } else { "slnLaunch.user" }), is_shared }
    }

    /// Returns where the file is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the profiles in the file, in order; none without a file. No path in it is opened.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError::Unreadable`], [`LaunchProfilesError::TooLarge`] and [`LaunchProfilesError::NotProfiles`].
    pub(crate) fn read(&self) -> Result<Vec<LaunchProfile>, LaunchProfilesError> {
        let content = self.content()?;
        let mut names = HashSet::new();
        let profiles = content.entries.iter().filter_map(|entry| {
            let name = name_of(entry)?;
            let key = LaunchProfileKey { name: name.to_owned(), is_shared: self.is_shared };
            Some(LaunchProfile { key, is_duplicate: !names.insert(name), projects: self.projects_of(entry).into_iter().map(|(_, project)| project).collect() })
        });
        Ok(profiles.collect())
    }

    /// Returns the projects that the profile `entry` starts, each with its place among everything in the list there. A project that comes twice counts once.
    pub(crate) fn projects_of(&self, entry: &OrderedJson) -> Vec<(usize, LaunchProject)> {
        let mut known = HashSet::new();
        let listed = entry.field(PROJECTS).and_then(OrderedJson::as_list).unwrap_or_default().iter().enumerate();
        listed
            .filter_map(|(place, value)| {
                let path = self.project_path_of(value)?;
                let action = value.field(ACTION).and_then(OrderedJson::as_text).and_then(LaunchAction::of_word)?;
                known.insert(key_of(&path)).then_some((place, LaunchProject { path, action }))
            })
            .collect()
    }

    /// Returns the path of the project that the entry `value` of a profile names, if it names one.
    pub(crate) fn project_path_of(&self, value: &OrderedJson) -> Option<PathBuf> {
        let written = value.field(PATH).and_then(OrderedJson::as_text).filter(|written| !written.trim().is_empty() && written.len() <= LONGEST_PATH)?;
        Some(resolve_path(self.folder(), written))
    }

    /// Returns the folder from which the paths in the file go.
    pub(crate) fn folder(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new(""))
    }

    /// Makes `change` to the entries of the file as it is now, writes it with `saves` once `check` allows that, and returns what `change` did. When another
    /// program writes the file meanwhile, the change is made to that again (REFS-062). A change that changes nothing writes nothing.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] and `change` return, [`LaunchProfilesError::Unwritable`] when the file cannot or may not be written, and
    /// [`LaunchProfilesError::KeepsChanging`]. The file is as it was then.
    pub(crate) fn change<T>(
        &self,
        saves: &SolutionSaves,
        check: WriteCheck<'_>,
        change: impl Fn(&mut Vec<OrderedJson>) -> Result<T, LaunchProfilesError>,
    ) -> Result<T, LaunchProfilesError> {
        for _ in 0..MOST_ATTEMPTS {
            let mut content = self.content()?;
            let before = content.entries.clone();
            let changed = change(&mut content.entries)?;
            if content.entries == before {
                return Ok(changed);
            }
            match self.write(&content, saves, check)? {
                FileSave::Saved(_) => return Ok(changed),
                FileSave::Changed(_) => {}
            }
        }
        Err(LaunchProfilesError::KeepsChanging { file: self.name() })
    }

    /// Writes the entries of `content` with `saves` once `check` allows that, provided that no other program has written the file since `content` was read.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError::TooLarge`] and [`LaunchProfilesError::Unwritable`]. The file is as it was then.
    pub(crate) fn write(&self, content: &Content, saves: &SolutionSaves, check: WriteCheck<'_>) -> Result<FileSave, LaunchProfilesError> {
        let text = self.text_of(content)?;
        let known: Vec<FileFingerprint> = content.fingerprint.into_iter().collect();
        saves
            .save_if_allowed(&self.path, (&text, content.encoding), &known, &|_| check(&self.path))
            .map_err(|source| LaunchProfilesError::Unwritable { file: self.name(), source })
    }

    /// Puts back the text of `content` as it was read, provided that the file still holds what was `written` since, and returns whether it did. A file that
    /// was not there gets an empty list.
    pub(crate) fn put_back(&self, content: &Content, written: FileFingerprint, saves: &SolutionSaves) -> bool {
        let text = if content.fingerprint.is_none() { "[]" } else { content.text.as_str() };
        match saves.save(&self.path, (text, content.encoding), &[written]) {
            Ok(FileSave::Saved(_)) => true,
            Ok(FileSave::Changed(_)) => false,
            Err(error) => {
                tracing::warn!(%error, "a file with launch profiles could not be put back");
                false
            }
        }
    }

    /// Returns the entries of the file, those that make no sense too.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub(crate) fn entries(&self) -> Result<Vec<OrderedJson>, LaunchProfilesError> {
        self.content().map(|content| content.entries)
    }

    /// Returns what the file holds now.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub(crate) fn content(&self) -> Result<Content, LaunchProfilesError> {
        let Some(bytes) = self.bytes()? else {
            let (text, line_ending) = (String::new(), LineEnding::of_system());
            return Ok(Content { entries: Vec::new(), text, encoding: TextEncoding::Utf8, line_ending, fingerprint: None });
        };
        let file = TextFile::decode(&self.path, &bytes, EncodingDetection::default())
            .map_err(|error| LaunchProfilesError::NotProfiles { file: self.name(), reason: error.reason() })?;
        let entries = if file.text.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&file.text).map_err(|error| LaunchProfilesError::NotProfiles { file: self.name(), reason: error.to_string() })?
        };
        let line_ending = file.line_ending.unwrap_or_else(LineEnding::of_system);
        Ok(Content { entries, text: file.text, encoding: file.encoding, line_ending, fingerprint: Some(FileFingerprint::of(&bytes)) })
    }

    /// Returns the bytes of the file, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError::Unreadable`] and [`LaunchProfilesError::TooLarge`].
    fn bytes(&self) -> Result<Option<Vec<u8>>, LaunchProfilesError> {
        let unreadable = |reason: String| LaunchProfilesError::Unreadable { file: self.name(), reason };
        let is_file = match self.path.metadata() {
            Ok(found) => found.is_file(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(unreadable(error.to_string())),
        };
        // A pipe or a device could answer never or without an end.
        if !is_file {
            return Err(unreadable("it is not a file".to_owned()));
        }
        let mut content = Vec::new();
        let limit = u64::try_from(MOST_BYTES).unwrap_or(u64::MAX).saturating_add(1);
        File::open(&self.path).and_then(|file| file.take(limit).read_to_end(&mut content)).map_err(|error| unreadable(error.to_string()))?;
        if content.len() > MOST_BYTES { Err(LaunchProfilesError::TooLarge { file: self.name() }) } else { Ok(Some(content)) }
    }

    /// Returns `content` as the text of the file.
    ///
    /// # Errors
    ///
    /// Returns [`LaunchProfilesError::TooLarge`] when Rustide would not read it again.
    fn text_of(&self, content: &Content) -> Result<String, LaunchProfilesError> {
        let written = serde_json::to_string_pretty(&content.entries)
            .map_err(|error| LaunchProfilesError::NotProfiles { file: self.name(), reason: error.to_string() })?;
        // Line breaks inside a text are written as escapes, so all of these are between the values.
        let text = format!("{written}\n").replace('\n', content.line_ending.as_str());
        if text.len() > MOST_BYTES { Err(LaunchProfilesError::TooLarge { file: self.name() }) } else { Ok(text) }
    }

    /// Returns the name of the file, for a message.
    pub(crate) fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

/// Returns the name of the profile `entry`, if it is one with a name that can be used (REFS-063).
pub(crate) fn name_of(entry: &OrderedJson) -> Option<&str> {
    entry.field(NAME).and_then(OrderedJson::as_text).filter(|name| is_name(name))
}

/// Returns whether a profile can have the name `name` (REFS-063).
pub(crate) fn is_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && name.chars().count() <= LONGEST_NAME && !name.chars().any(char::is_control)
}

/// Returns what two paths have in common when they are the same one, for looking one up among many.
pub(crate) fn key_of(path: &Path) -> Vec<String> {
    path.components().map(part_key).collect()
}

#[cfg(test)]
#[path = "../tests/unit/launch_profiles_file.rs"]
mod tests;
