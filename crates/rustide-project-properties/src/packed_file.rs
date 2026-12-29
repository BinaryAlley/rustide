//! The files that a project names for its package: [`PackedKind`], and whether a file can be one (PROJPROP-042).

use std::{
    fs,
    path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf},
};

use rustide_user_interface::FileAccess;
use rustide_workspace::ProjectProperties;

use crate::package_license::LICENSE_FILE;

/// The properties that name a file of the package.
pub(crate) const PACKED_PROPERTIES: [&str; 3] = ["PackageIcon", "PackageReadmeFile", LICENSE_FILE];

/// The most bytes that the icon of a package may have.
const MAXIMUM_ICON_SIZE: u64 = 1_048_576;

/// The characters that MSBuild takes for something else in the name of a file.
const SPECIAL_CHARACTERS: [char; 4] = [';', '*', '?', '%'];

/// Which files a row takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PackedKind {
    /// The endings that they can have. An empty one is that of a file without any.
    pub(crate) endings: &'static [&'static str],
    /// The most bytes that they may have, if there is a limit.
    pub(crate) most_bytes: Option<u64>,
}

impl PackedKind {
    /// The icon of a package.
    pub(crate) const ICON: Self = Self { endings: &["png", "jpg", "jpeg"], most_bytes: Some(MAXIMUM_ICON_SIZE) };
    /// The text of its license.
    pub(crate) const LICENSE: Self = Self { endings: &["txt", "md", ""], most_bytes: None };
    /// Its README.
    pub(crate) const README: Self = Self { endings: &["md"], most_bytes: None };

    /// Checks that `value`, the value of a row of the project at `project`, names a file that is there, in the folder of the project, and that can be used for
    /// this, as far as `access` allows to look. An expression is left to MSBuild. This reads the disk, so it runs in the background.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why it does not.
    pub(crate) fn check(&self, value: &str, project: &Path, access: &FileAccess) -> Result<(), String> {
        if value.is_empty() || is_expression(value) {
            return Ok(());
        }
        if value.contains(SPECIAL_CHARACTERS) {
            return Err(format!("\"{value}\" has a character that has another meaning in a project file. Rename the file first."));
        }
        let outside = || format!("\"{value}\" is not in the folder of the project. A package takes its files from there.");
        let relative = PathBuf::from(value.replace(['/', '\\'], MAIN_SEPARATOR_STR));
        if !relative.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) {
            return Err(outside());
        }
        let folder = project.parent().unwrap_or(project);
        let path = folder.join(relative);
        access.check_on_disk(&path)?;
        let missing = |_| format!("The project has no file \"{value}\".");
        // A link can lead out of the folder.
        let (real_folder, real_path) = (fs::canonicalize(folder).map_err(missing)?, fs::canonicalize(&path).map_err(missing)?);
        if !real_path.starts_with(&real_folder) {
            return Err(outside());
        }
        let found = fs::metadata(&real_path).map_err(missing)?;
        if !found.is_file() {
            return Err(format!("\"{value}\" is no file."));
        }
        self.check_form(value, &path, found.len())
    }

    /// Checks the ending of the file at `path`, which the project calls `value`, and its size of `byte_count` bytes.
    fn check_form(&self, value: &str, path: &Path, byte_count: u64) -> Result<(), String> {
        let ending = path.extension().unwrap_or_default();
        if !self.endings.iter().any(|known| ending.eq_ignore_ascii_case(known)) {
            let known: Vec<String> = self.endings.iter().filter(|known| !known.is_empty()).map(|known| format!(".{known}")).collect();
            return Err(format!("\"{value}\" cannot be used here. The name of the file has to end with {}.", known.join(" or ")));
        }
        match self.most_bytes {
            Some(limit) if byte_count > limit => Err(format!("\"{value}\" is too large. It can have at most {} KB.", limit / 1_024)),
            Some(_) | None => Ok(()),
        }
    }
}

/// Returns `input` as a project in `folder` names the file: from there on when it is below.
pub(crate) fn place_in_project(folder: &Path, input: &str) -> String {
    Path::new(input).strip_prefix(folder).map_or_else(|_| input.to_owned(), |below| below.to_string_lossy().into_owned())
}

/// Returns `after` with an entry for each file that it names for the package and `before` did not, and without those that only `before` named. The property
/// alone does not put a file into the package.
pub(crate) fn follow_packed_files(before: &ProjectProperties, after: ProjectProperties) -> ProjectProperties {
    let named = |properties: &ProjectProperties| -> Vec<String> {
        let last = |name: &&str| properties.entries(name).pop().map(|entry| entry.value.trim().to_owned());
        PACKED_PROPERTIES.iter().filter_map(last).filter(|value| !value.is_empty() && !is_expression(value)).collect()
    };
    let (old_files, new_files) = (named(before), named(&after));
    let without_old = old_files.iter().filter(|path| !new_files.contains(path)).fold(after, |properties, path| properties.without_packed_file(path));
    new_files.iter().filter(|path| !old_files.contains(path)).fold(without_old, |properties, path| properties.with_packed_file(path))
}

/// Returns whether only MSBuild can tell what `value` is.
fn is_expression(value: &str) -> bool {
    value.contains("$(")
}

#[cfg(test)]
#[path = "../tests/unit/packed_file.rs"]
mod tests;
