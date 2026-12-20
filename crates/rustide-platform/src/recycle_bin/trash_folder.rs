//! The [`TrashFolder`] type.

use std::{
    ffi::{OsStr, OsString},
    fmt::Write as _,
    fs::{self, DirBuilder, File},
    io::{self, Write as _},
    path::{Path, PathBuf, absolute},
};

use jiff::Zoned;

use crate::{RecycleBinError, temporary_file::is_short_enough};

/// The name of the folder for what was thrown away.
const FILES_FOLDER: &str = "files";

/// The name of the folder that says where each of these was.
const INFORMATION_FOLDER: &str = "info";

/// What the name of a file there has after that of the item it is about.
const INFORMATION_ENDING: &str = ".trashinfo";

/// How many names are tried for an item. As many items of one name mean that something else is wrong.
const MOST_NAMES: u32 = 10_000;

/// How much shorter a name that is too long gets at once.
const SHORTENING: usize = 8;

/// How many bytes an ending can have that a name keeps when it gets shorter. A longer one is no ending that says what a file is.
const LONGEST_ENDING: usize = 32;

/// The signs that stand for themselves in the path of an item, besides letters and digits.
const PLAIN_SIGNS: &[u8] = b"-_.!~*'()/";

/// A folder in which the desktops on Linux keep what was deleted, as the trash specification of freedesktop.org describes it
/// (<https://specifications.freedesktop.org/trash/latest/>): the items are in `files`, and for each there is a file in `info` that says where it was.
///
/// The specification also recommends a list of the sizes of folders, `directorysizes`. It is only there to make others faster, so it is not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrashFolder {
    /// The folder. It need not be there.
    path: PathBuf,
    /// The top folder of the drive that this is on, from which on the items are named, or `None` when they are named from the root.
    drive: Option<PathBuf>,
    /// How many bytes an item can have, or `None` without a limit.
    largest_item: Option<u64>,
}

impl TrashFolder {
    /// Names the trash folder `path`. With `drive`, the items are named as that folder sees them. Nothing is created.
    pub(crate) const fn new(path: PathBuf, drive: Option<PathBuf>) -> Self {
        Self { path, drive, largest_item: None }
    }

    /// Returns the same folder that keeps only items with up to `largest_item` bytes.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn with_largest_item(self, largest_item: Option<u64>) -> Self {
        Self { largest_item, ..self }
    }

    /// Returns whether the folder is there with everything it needs, or could be made. This changes nothing.
    pub(crate) fn can_be_made(&self) -> bool {
        [FILES_FOLDER, INFORMATION_FOLDER].iter().all(|name| {
            let folder = self.path.join(name);
            let known = folder.ancestors().find_map(|parent| fs::metadata(parent).ok().map(|metadata| (parent, metadata)));
            known.is_some_and(|(parent, metadata)| metadata.is_dir() && may_write(parent))
        })
    }

    /// Moves `item` into this folder and returns where it is then.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible. Then the item is where it was, and nothing about it is left here.
    pub(crate) fn take(&self, item: &Path) -> Result<PathBuf, RecycleBinError> {
        let origin = absolute(item)?;
        let name = origin.file_name().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidFilename))?;
        if !self.can_be_made() {
            return Err(RecycleBinError::Missing);
        }
        if let Some(largest) = self.largest_item
            && size_of(&origin)? > largest
        {
            return Err(RecycleBinError::TooLarge);
        }
        let [files, information] = self.create_folders()?;
        for number in 1..=MOST_NAMES {
            let own_name = numbered(name, number);
            let mut information_name = own_name.clone();
            information_name.push(INFORMATION_ENDING);
            let information_path = information.join(information_name);
            // Whoever creates this file has the name, so two who delete something at once never take the same one.
            let file = match File::options().write(true).create_new(true).open(&information_path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            };
            let place = files.join(own_name);
            let is_free = fs::symlink_metadata(&place).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
            if is_free {
                let moved = self.write_information(file, &origin).and_then(|()| fs::rename(&origin, &place));
                let Err(error) = moved else { return Ok(place) };
                remove_information(&information_path);
                return Err(if error.kind() == io::ErrorKind::CrossesDevices { RecycleBinError::Missing } else { error.into() });
            }
            drop(file);
            remove_information(&information_path);
        }
        Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
    }

    /// Creates what is missing of the folder for the items and the one for what is known about them, and returns both. Only this user can look into them.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    fn create_folders(&self) -> io::Result<[PathBuf; 2]> {
        let folders = [FILES_FOLDER, INFORMATION_FOLDER].map(|name| self.path.join(name));
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        for folder in &folders {
            builder.create(folder)?;
        }
        Ok(folders)
    }

    /// Writes into `file` where the item at `origin` was and that it was deleted now.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the file cannot be written.
    fn write_information(&self, mut file: File, origin: &Path) -> io::Result<()> {
        let named = self.drive.as_ref().and_then(|drive| origin.strip_prefix(drive).ok()).unwrap_or(origin);
        let now = Zoned::now().strftime("%Y-%m-%dT%H:%M:%S");
        file.write_all(format!("[Trash Info]\nPath={}\nDeletionDate={now}\n", encoded(named.as_os_str())).as_bytes())?;
        file.sync_all()
    }
}

/// Deletes the file at `path`, which says where an item was that did not come. One that stays is only logged: it does no harm, and desktops clean it up.
fn remove_information(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        tracing::warn!(%error, path = %path.display(), "a file about an item in the trash could not be deleted");
    }
}

/// Returns whether this user may create something in `folder`, as far as the system says it before.
#[cfg(unix)]
fn may_write(folder: &Path) -> bool {
    use rustix::fs::{Access, access};

    access(folder, Access::WRITE_OK | Access::EXEC_OK).is_ok()
}

/// Returns whether this user may create something in `folder`, as far as the system says it before. Windows does not.
#[cfg(windows)]
const fn may_write(_folder: &Path) -> bool {
    true
}

/// Returns how many bytes the file or folder at `path` has, with everything in it. A link counts by itself.
///
/// # Errors
///
/// Returns the error of the operating system when something cannot be read.
fn size_of(path: &Path) -> io::Result<u64> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        return Ok(metadata.len());
    }
    let mut size = 0_u64;
    for entry in fs::read_dir(path)? {
        size = size.saturating_add(size_of(&entry?.path())?);
    }
    Ok(size)
}

/// Returns the name of the item `name` in the trash when `number` names are tried: at first its own, then with the number before its ending. One that is too
/// long gets shorter in the middle.
fn numbered(name: &OsStr, number: u32) -> OsString {
    let fits = |text: &str| is_short_enough(&format!("{text}{INFORMATION_ENDING}"));
    let shown = name.to_string_lossy();
    if number == 1 && fits(&shown) {
        return name.to_os_string();
    }
    let path = Path::new(&*shown);
    let ending = path.extension().map(|extension| format!(".{}", extension.to_string_lossy())).filter(|text| text.len() <= LONGEST_ENDING).unwrap_or_default();
    let mark = if number == 1 { String::new() } else { format!(" ({number})") };
    let mut beginning: String = shown.strip_suffix(&ending).unwrap_or(&shown).to_owned();
    while !fits(&format!("{beginning}{mark}{ending}")) && !beginning.is_empty() {
        let kept = beginning.chars().count().saturating_sub(SHORTENING);
        beginning = beginning.chars().take(kept).collect();
    }
    format!("{beginning}{mark}{ending}").into()
}

/// Returns `path` as it stands in an address: each byte that is not a letter, a digit or one of [`PLAIN_SIGNS`] as a sign `%` and two digits.
fn encoded(path: &OsStr) -> String {
    let mut text = String::with_capacity(path.len());
    for byte in path.as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || PLAIN_SIGNS.contains(byte) {
            text.push(char::from(*byte));
        } else {
            let written = write!(text, "%{byte:02X}");
            debug_assert!(written.is_ok(), "a text takes everything");
        }
    }
    text
}

#[cfg(test)]
#[path = "../../tests/unit/recycle_bin/trash_folder.rs"]
mod tests;
