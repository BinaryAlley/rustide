//! The [`ChosenFolders`] type, and the setting that keeps the earlier ones (FINDFILES-010, FINDFILES-076, FINDFILES-081).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{list_argument_item, split_list_argument};
use rustide_platform::normalize_lexically;
use rustide_user_interface::{EarlierTexts, Setting, SettingsRegistry};

use crate::path_key::PathKey;

/// What stands between two folders.
const SEPARATOR: char = ';';

/// The folders that the user searched last.
const EARLIER_FOLDERS: Setting<EarlierTexts> = Setting {
    name: "find-in-files.earlier-folders",
    default: EarlierTexts::new(),
    description: "The last 20 choices of folders that were searched in Find in Files, the latest first, each with the paths of the folders separated by ;.",
};

/// The folders that somebody chose to look in: whole paths, separated by ";". They stay as they were written. Nothing here asks the disk whether they exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChosenFolders {
    /// The folders as they were written. At least one is in it, and each has its whole path.
    text: String,
}

impl ChosenFolders {
    /// Returns the folders that `text` names.
    ///
    /// # Errors
    ///
    /// Returns which part of it is not the whole path of a folder, or that there is none.
    pub(crate) fn new(text: &str) -> Result<Self, String> {
        let pieces = split_list_argument(text)?;
        if pieces.is_empty() {
            return Err("There is no folder to look in.".to_owned());
        }
        if let Some(piece) = pieces.iter().find(|piece| !Path::new(piece).is_absolute()) {
            return Err(format!("\"{piece}\" is neither a place to look in nor the whole path of a folder."));
        }
        Ok(Self { text: text.to_owned() })
    }

    /// Returns the folder at `folder` alone.
    ///
    /// # Errors
    ///
    /// Returns that its path cannot stand among others.
    pub(crate) fn of_folder(folder: &Path) -> Result<Self, String> {
        Self::new(&written(folder)?)
    }

    /// Returns these folders with `folder` behind them, or as they are when it is one of them.
    ///
    /// # Errors
    ///
    /// Returns that its path cannot stand among others.
    pub(crate) fn with(&self, folder: &Path) -> Result<Self, String> {
        let key = PathKey::new(&normalize_lexically(folder));
        if self.paths().iter().any(|path| PathKey::new(path) == key) {
            return Ok(self.clone());
        }
        let before = self.text.trim_end().trim_end_matches(SEPARATOR);
        Self::new(&format!("{before}{SEPARATOR}{}", written(folder)?))
    }

    /// Returns them as they were written.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns the paths of the folders, each once, in the order in which they were written.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let mut known = HashSet::new();
        let paths = split_list_argument(&self.text).unwrap_or_default().into_iter().map(|piece| normalize_lexically(Path::new(&piece)));
        paths.filter(|path| known.insert(PathKey::new(path))).collect()
    }

    /// Registers the setting that keeps the earlier ones.
    ///
    /// # Errors
    ///
    /// Returns the name of the setting when it is already registered.
    pub(crate) fn register_settings(app: &mut App) -> Result<(), &'static str> {
        SettingsRegistry::register(app, &EARLIER_FOLDERS)
    }

    /// Returns those that the user searched last, the latest first. What somebody wrote into the settings file that names no folders is left out.
    pub(crate) fn earlier(app: &App) -> Vec<Self> {
        SettingsRegistry::get(app, &EARLIER_FOLDERS).texts().iter().filter_map(|text| Self::new(text).ok()).collect()
    }

    /// Keeps them as those that the user searched last.
    pub(crate) fn keep(&self, app: &mut App) {
        let texts = SettingsRegistry::get(app, &EARLIER_FOLDERS).with_latest(&self.text);
        SettingsRegistry::set(app, &EARLIER_FOLDERS, texts);
    }
}

/// Returns the path of `folder` as it stands among others.
///
/// # Errors
///
/// Returns that it is no text, or that it has both what separates paths and what stands around them.
fn written(folder: &Path) -> Result<String, String> {
    let unusable = || format!("The folder {} cannot stand among others, because of the characters in its name.", folder.display());
    let path = folder.to_str().ok_or_else(unusable)?;
    list_argument_item(path).ok_or_else(unusable)
}

#[cfg(test)]
#[path = "../tests/unit/chosen_folders.rs"]
mod tests;
