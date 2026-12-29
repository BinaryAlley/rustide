//! The [`NewItem`] type.

use std::{
    collections::HashSet,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, ErrorKind, Write as _},
    path::{Path, PathBuf},
};

use rustide_platform::is_device_name;
use rustide_text::{EncodingDetection, LineEnding};

use crate::{CreatedItem, FileOperationError, NewItemNameError};

/// How many characters a name may have.
const MAXIMUM_NAME_LENGTH: usize = 255;

/// A file or folder to be made below a folder that exists, as the user named it: folders, and in the last of them a file unless only folders were named
/// (FILEOP-023).
///
/// Its names can be used on every system (FILEOP-075), and none of them leads out of the folder it is made in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItem {
    /// The folders, from the outermost to the innermost one.
    folders: Vec<String>,
    /// The file, unless only folders are to be made.
    file_name: Option<String>,
}

impl NewItem {
    /// Returns the items that `text` names, separated by commas, in their order. Folders stand before a name with `/` or `\` after each of them, and a name
    /// that ends with one of these is that of a folder. Spaces around a name do not count. `ignores_letter_case` says whether two names that differ in their
    /// letter case only are the same one on the disk.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with the first name that cannot be used.
    pub fn parse_list(text: &str, ignores_letter_case: bool) -> Result<Vec<Self>, NewItemNameError> {
        let entries: Vec<&str> = text.split(',').collect();
        let is_list = entries.len() > 1;
        let mut items = Vec::with_capacity(entries.len());
        let mut taken = TakenNames { ignores_letter_case, files: HashSet::new(), folders: HashSet::new(), only_folders: HashSet::new() };
        for entry in entries {
            if is_list && entry.trim().is_empty() {
                return Err(NewItemNameError::MissingBetweenCommas);
            }
            let item = Self::parse(entry)?;
            taken.add(&item)?;
            items.push(item);
        }
        Ok(items)
    }

    /// Returns the folder named `name`, to be made directly in a folder that exists. Separators cannot be in it.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with the name when it cannot be used.
    pub fn folder(name: &str) -> Result<Self, NewItemNameError> {
        Ok(Self { folders: vec![item_name_of(name)?.to_owned()], file_name: None })
    }

    /// Returns the item that `entry` names.
    fn parse(entry: &str) -> Result<Self, NewItemNameError> {
        let entry = entry.trim();
        let mut characters = entry.chars();
        let begins_with_a_drive = characters.next().is_some_and(|letter| letter.is_ascii_alphabetic()) && characters.next() == Some(':');
        if begins_with_a_drive || entry.starts_with(['/', '\\']) {
            return Err(NewItemNameError::OutsideFolder);
        }
        let mut names: Vec<&str> = entry.split(['/', '\\']).map(str::trim).collect();
        if names.contains(&"..") {
            return Err(NewItemNameError::OutsideFolder);
        }
        // What follows the last separator is the file, and nothing when the text ends with one.
        let file_name = names.pop().filter(|name| !name.is_empty() || names.is_empty());
        for name in names.iter().copied().chain(file_name) {
            check_item_name(name)?;
        }
        Ok(Self { folders: names.into_iter().map(str::to_owned).collect(), file_name: file_name.map(str::to_owned) })
    }

    /// Returns the names of the folders, from the outermost to the innermost one. Some of them may exist.
    pub fn folders(&self) -> &[String] {
        &self.folders
    }

    /// Returns the name of the file, or `None` when only folders are to be made.
    pub fn file_name(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    /// Returns the name of the item itself: that of the file, or of the innermost folder when there is none.
    pub fn name(&self) -> &str {
        self.file_name().or_else(|| self.folders.last().map(String::as_str)).unwrap_or_default()
    }

    /// Returns the path the item has when it is made in `folder`.
    pub fn path_in(&self, folder: &Path) -> PathBuf {
        self.folders.iter().chain(&self.file_name).fold(folder.to_path_buf(), |path, name| path.join(name))
    }

    /// Makes the item in `root`, as [`Self::create_as`] does it on a system where every file is read as UTF-8.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::create_as`] returns.
    pub fn create(&self, root: &Path, contents: &str) -> Result<CreatedItem, FileOperationError> {
        self.create_as(root, contents, EncodingDetection::default())
    }

    /// Makes the item in `root`, with the folders that are missing, and returns what was made. A file gets `contents`, whose lines end with `\n`, as UTF-8 and
    /// with the line endings of the system (FILEOP-026). It gets a byte order mark only when `detection` would read it as something else without one
    /// (ENCODING-023). This waits for the disk, so it must not be called on the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns [`FileOperationError::AlreadyExists`] when something has the item's name, however late it appeared: nothing is ever replaced (FILEOP-003).
    /// Returns [`FileOperationError::Failed`] when it cannot be made for another reason, among them that `root` is gone. Whatever was made until then is taken
    /// back (FILEOP-002).
    pub fn create_as(&self, root: &Path, contents: &str, detection: EncodingDetection) -> Result<CreatedItem, FileOperationError> {
        let mut folders = Vec::new();
        match self.create_below(root, (contents, detection), &mut folders) {
            Ok(file) => Ok(CreatedItem { folders, file }),
            Err(error) => {
                for folder in folders.iter().rev() {
                    if let Err(reason) = fs::remove_dir(folder) {
                        tracing::warn!(?folder, %reason, "a folder made for a file that could not be made stays");
                    }
                }
                Err(error)
            }
        }
    }

    /// Makes the item in `root` with `contents` for its file and the detection that will read it, adding each folder it makes to `made`, and returns the file,
    /// if it has one.
    fn create_below(&self, root: &Path, contents: (&str, EncodingDetection), made: &mut Vec<PathBuf>) -> Result<Option<PathBuf>, FileOperationError> {
        let path = self.path_in(root);
        if fs::symlink_metadata(&path).is_ok() {
            return Err(FileOperationError::AlreadyExists { path });
        }
        let mut folder = root.to_path_buf();
        for name in &self.folders {
            folder.push(name);
            match DirBuilder::new().create(&folder) {
                Ok(()) => made.push(folder.clone()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists && folder != path && folder.is_dir() => {}
                Err(error) => return Err(FileOperationError::of_creating(&folder, &error)),
            }
        }
        if self.file_name.is_none() {
            return Ok(None);
        }
        write_new_file(&path, contents).map_err(|error| FileOperationError::of_creating(&path, &error))?;
        Ok(Some(path))
    }
}

/// Writes `contents` with the system's line endings into a file at `path` that does not exist yet and that `detection` will read, or takes back what it wrote.
fn write_new_file(path: &Path, (contents, detection): (&str, EncodingDetection)) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let text = contents.replace('\n', LineEnding::of_system().as_str());
    let encoding = detection.for_file(path, text.as_bytes()).encoding_of_new_file(&text);
    let written = file.write_all(&encoding.encode(&text));
    drop(file);
    if written.is_err()
        && let Err(error) = fs::remove_file(path)
    {
        tracing::warn!(?path, %error, "a file that could not be written stays");
    }
    written
}

/// Returns the name for one file or folder that `typed`, what a person typed for it, means. Spaces around it do not count, and separators cannot be in it. It
/// is quick enough to ask with every key.
///
/// # Errors
///
/// Returns what is wrong with the name when it cannot be used (FILEOP-075).
pub fn item_name_of(typed: &str) -> Result<&str, NewItemNameError> {
    let name = typed.trim();
    if name == ".." {
        return Err(NewItemNameError::Empty);
    }
    check_item_name(name).map(|()| name)
}

/// Checks that `name` can be the name of a file or folder on every system (FILEOP-075).
///
/// # Errors
///
/// Returns what is wrong with it.
pub fn check_item_name(name: &str) -> Result<(), NewItemNameError> {
    if name.is_empty() || name == "." {
        return Err(NewItemNameError::Empty);
    }
    let is_forbidden = |character: &char| character.is_control() || matches!(character, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
    if let Some(character) = name.chars().find(is_forbidden) {
        return Err(NewItemNameError::ForbiddenCharacter { character });
    }
    if name.ends_with('.') {
        return Err(NewItemNameError::TrailingDot);
    }
    if is_device_name(name) {
        return Err(NewItemNameError::Reserved);
    }
    if name.chars().count() > MAXIMUM_NAME_LENGTH { Err(NewItemNameError::TooLong) } else { Ok(()) }
}

/// The names that the items of a list take so far, with `/` between folders, in lower case when the letter case makes no difference.
#[derive(Debug)]
struct TakenNames {
    /// Whether the letter case makes no difference.
    ignores_letter_case: bool,
    /// The files.
    files: HashSet<String>,
    /// Every folder that an item is in or is.
    folders: HashSet<String>,
    /// The folders that are items themselves.
    only_folders: HashSet<String>,
}

impl TakenNames {
    /// Adds the names of `item`, unless one of them is taken by an earlier item.
    fn add(&mut self, item: &NewItem) -> Result<(), NewItemNameError> {
        let twice = |name: &str| Err(NewItemNameError::Twice { name: name.to_owned() });
        let mut path = String::new();
        for folder in &item.folders {
            self.extend(&mut path, folder);
            if self.files.contains(&path) {
                return twice(folder);
            }
            self.folders.insert(path.clone());
        }
        let Some(file_name) = item.file_name() else {
            return if self.only_folders.insert(path) { Ok(()) } else { twice(item.name()) };
        };
        self.extend(&mut path, file_name);
        if self.folders.contains(&path) || !self.files.insert(path) { twice(file_name) } else { Ok(()) }
    }

    /// Adds `name` to the end of `path`.
    fn extend(&self, path: &mut String, name: &str) {
        path.push('/');
        if self.ignores_letter_case {
            path.push_str(&name.to_lowercase());
        } else {
            path.push_str(name);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/new_item.rs"]
mod tests;
