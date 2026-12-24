//! The [`DesktopEntry`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fmt::Write as _,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use xxhash_rust::xxh3::xxh3_64;

use crate::{DesktopEntryError, private_folder::create_private_folder, user_data_folder::user_data_folder, write_whole_file};

/// The entry, seen from a data folder. Its name is what Rustide's windows call the program, because a desktop finds it by that.
const ENTRY_FILE: &str = "applications/rustide.desktop";

/// The folder of the icon theme that every desktop falls back to, seen from a data folder.
const THEME_FOLDER: &str = "icons/hicolor";

/// The folder with the program icon in all its sizes, seen from the assets folder.
const EXPORTED_ICONS: &str = "icons/application";

/// The key of the line that marks an entry as Rustide's. Its value lists the icons that belong to it: size, colon and checksum of each, with semicolons
/// between them.
const ICONS_KEY: &str = "X-Rustide-Icons=";

/// The key of the line that names the program.
const PROGRAM_KEY: &str = "Exec=";

/// The system's data folders when the environment names none, as the XDG base directory specification says.
const USUAL_SYSTEM_FOLDERS: [&str; 2] = ["/usr/local/share", "/usr/share"];

/// How many bytes an entry or an icon of Rustide has at most. What is larger is somebody else's.
const LARGEST_FILE: u64 = 1 << 20;

/// The entry for the application menu and the icons from which a desktop on Linux knows what Rustide's windows belong to (MAINWIN-050), as the desktop entry
/// and the icon theme specification of freedesktop.org describe them, in the data folder of the user.
///
/// Everything here blocks, so it belongs on a background thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The user's data folder. It need not be there.
    data: PathBuf,
    /// The data folders of the system.
    system: Vec<PathBuf>,
    /// The program that the entry starts.
    program: PathBuf,
    /// The folder with the icon in all sizes, `rustide-<size>.png`.
    exported_icons: PathBuf,
    /// Whose data folder it is.
    account: AccountKind,
}

/// The kinds of accounts, as far as they matter here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    /// An ordinary user.
    User,
    /// Root, for whom Rustide writes nothing: with the home of another user, the files would belong to the wrong one.
    Superuser,
}

/// Whether something was written or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEntryChange {
    /// It was.
    Changed,
    /// Everything was right already.
    Unchanged,
}

/// What is at the path of a file of Rustide.
enum Found {
    /// Nothing.
    Nothing,
    /// A file with this content.
    File(Vec<u8>),
    /// Something that is not Rustide's in any case: a folder, a link that leads nowhere, or a file that is too large.
    Other,
}

/// The entry that is there, as far as it matters.
#[derive(Default)]
struct WrittenEntry {
    /// The line that names the program.
    program: String,
    /// The checksum of each icon that was written with it, by size.
    icons: BTreeMap<u16, u64>,
}

impl DesktopEntry {
    /// Returns the entry for the program that runs, with the icons in the folder `assets`, or `None` when the desktops of this system look for no such entry or
    /// the user has no home.
    pub fn of_this_program(assets: &Path) -> Option<Self> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let program = env::current_exe().inspect_err(|error| tracing::warn!(%error, "nobody knows where this program is")).ok()?;
        Self::from_environment(|name| env::var_os(name), &program, assets, current_account())
    }

    /// Returns the entry for `program` with the icons in the folder `assets`, where the environment variables that `variable` reads put it, for a user with
    /// `account`, or `None` when they name no home.
    pub fn from_environment(variable: impl Fn(&str) -> Option<OsString>, program: &Path, assets: &Path, account: AccountKind) -> Option<Self> {
        let named = variable("XDG_DATA_DIRS").filter(|folders| !folders.is_empty());
        let system = named.map_or_else(
            || USUAL_SYSTEM_FOLDERS.map(PathBuf::from).to_vec(),
            |folders| env::split_paths(&folders).filter(|folder| folder.is_absolute()).collect(),
        );
        let data = user_data_folder(variable)?;
        Some(Self { data, system, program: program.to_path_buf(), exported_icons: assets.join(EXPORTED_ICONS), account })
    }

    /// Writes the entry and the icons as far as they are missing, start another program or are other ones. What Rustide did not write stays.
    ///
    /// # Errors
    ///
    /// Returns why Rustide adds no entry here, or why something could not be written. The entry comes last, so it never names icons that are not there.
    pub fn add(&self) -> Result<DesktopEntryChange, DesktopEntryError> {
        self.check_account()?;
        if let Some(path) = self.entry_of_the_system() {
            return Err(DesktopEntryError::SystemHasOne { path });
        }
        let unusable = || DesktopEntryError::UnusableProgram { path: self.program.clone() };
        let program = quoted_program(&self.program).filter(|_| self.program.is_file()).ok_or_else(unusable)?;
        let written = self.written_entry()?;
        let exported = self.read_exported_icons()?;
        if exported.is_empty() {
            return Err(DesktopEntryError::NoIcons { path: self.exported_icons.clone() });
        }
        let before = written.as_ref().map(|entry| entry.icons.clone()).unwrap_or_default();
        let (icons, has_new_icons) = self.write_icons(&exported, &before)?;
        let wanted = WrittenEntry { program: format!("{PROGRAM_KEY}{program}"), icons };
        let is_right = written.is_some_and(|entry| entry.program == wanted.program && entry.icons == wanted.icons);
        if !is_right {
            self.write(&self.data.join(ENTRY_FILE), wanted.text().as_bytes())?;
        }
        Ok(if has_new_icons || !is_right { DesktopEntryChange::Changed } else { DesktopEntryChange::Unchanged })
    }

    /// Deletes the entry and its icons. What Rustide did not write stays, and so do the folders.
    ///
    /// # Errors
    ///
    /// Returns that the entry is not Rustide's, or why something could not be deleted. The entry goes last, because it says which icons belong to it.
    pub fn remove(&self) -> Result<DesktopEntryChange, DesktopEntryError> {
        self.check_account()?;
        let written = self.written_entry()?;
        let has_entry = written.is_some();
        let recorded = written.unwrap_or_default().icons;
        let exported = self.read_exported_icons().unwrap_or_else(|error| {
            tracing::debug!(%error, "only the icons that the entry lists are deleted");
            BTreeMap::new()
        });
        let current: BTreeMap<u16, u64> = exported.iter().map(|(size, content)| (*size, xxh3_64(content))).collect();
        let mut has_deleted = false;
        for size in recorded.keys().chain(current.keys()).collect::<BTreeSet<_>>() {
            has_deleted |= self.delete_icon(*size, &[recorded.get(size), current.get(size)])?;
        }
        if has_deleted {
            self.renew_date_of_theme();
        }
        if has_entry {
            delete(&self.data.join(ENTRY_FILE))?;
        }
        Ok(if has_deleted || has_entry { DesktopEntryChange::Changed } else { DesktopEntryChange::Unchanged })
    }

    /// Checks that the user is not root.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopEntryError::Superuser`] for root.
    fn check_account(&self) -> Result<(), DesktopEntryError> {
        match self.account {
            AccountKind::User => Ok(()),
            AccountKind::Superuser => Err(DesktopEntryError::Superuser),
        }
    }

    /// Returns the entry for Rustide in a data folder of the system, if there is one. Some systems name the user's own data folder among them, which does not
    /// count.
    fn entry_of_the_system(&self) -> Option<PathBuf> {
        let own = fs::canonicalize(&self.data).ok();
        let is_own = |folder: &Path| *folder == self.data || own.is_some() && fs::canonicalize(folder).ok() == own;
        self.system.iter().filter(|folder| !is_own(folder)).map(|folder| folder.join(ENTRY_FILE)).find(|entry| entry.is_file())
    }

    /// Returns the entry that Rustide has written, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopEntryError::NotRustides`] when something else has its name, and why it could not be read.
    fn written_entry(&self) -> Result<Option<WrittenEntry>, DesktopEntryError> {
        let path = self.data.join(ENTRY_FILE);
        let written = match find(&path)? {
            Found::Nothing => return Ok(None),
            Found::File(content) => String::from_utf8(content).ok().and_then(|text| WrittenEntry::from_text(&text)),
            Found::Other => None,
        };
        written.map(Some).ok_or(DesktopEntryError::NotRustides { path })
    }

    /// Returns the content of the program icon in each size that it is exported in.
    ///
    /// # Errors
    ///
    /// Returns why the icons could not be read. A folder that is not there has none.
    fn read_exported_icons(&self) -> Result<BTreeMap<u16, Vec<u8>>, DesktopEntryError> {
        let failed = |source: io::Error| DesktopEntryError::Failed { path: self.exported_icons.clone(), source };
        let items = match fs::read_dir(&self.exported_icons) {
            Ok(items) => items,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(error) => return Err(failed(error)),
        };
        let mut icons = BTreeMap::new();
        for item in items {
            let name = item.map_err(failed)?.file_name();
            let size = name.to_str().and_then(|text| text.strip_prefix("rustide-")?.strip_suffix(".png")?.parse::<u16>().ok());
            if let Some(size) = size {
                icons.insert(size, fs::read(self.exported_icons.join(name)).map_err(failed)?);
            }
        }
        Ok(icons)
    }

    /// Returns the place of the icon of `size` pixels.
    fn icon_file(&self, size: u16) -> PathBuf {
        self.data.join(THEME_FOLDER).join(format!("{size}x{size}")).join("apps").join("rustide.png")
    }

    /// Writes those of the icons `exported` that are not there, and deletes those of `before` that are not among them any more. `before` has the checksums of
    /// those that Rustide has written. Returns the checksums of those that are Rustide's now, and whether anything had to be done.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be written or deleted.
    fn write_icons(&self, exported: &BTreeMap<u16, Vec<u8>>, before: &BTreeMap<u16, u64>) -> Result<(BTreeMap<u16, u64>, bool), DesktopEntryError> {
        let mut icons = BTreeMap::new();
        let mut has_changed = false;
        for (size, content) in exported {
            let path = self.icon_file(*size);
            let checksum = xxh3_64(content);
            let is_written = match find(&path)? {
                Found::Nothing => true,
                Found::File(earlier) if earlier == *content => false,
                Found::File(earlier) if before.get(size) == Some(&xxh3_64(&earlier)) => true,
                Found::File(_) | Found::Other => {
                    tracing::debug!(path = %path.display(), "an icon that Rustide did not write stays");
                    continue;
                }
            };
            if is_written {
                self.write(&path, content)?;
                has_changed = true;
            }
            icons.insert(*size, checksum);
        }
        for size in before.keys().filter(|size| !exported.contains_key(size)) {
            has_changed |= self.delete_icon(*size, &[before.get(size)])?;
        }
        if has_changed {
            self.renew_date_of_theme();
        }
        Ok((icons, has_changed))
    }

    /// Deletes the icon of `size` pixels when it has one of `checksums`, and returns whether it did.
    ///
    /// # Errors
    ///
    /// Returns why it could not be read or deleted.
    fn delete_icon(&self, size: u16, checksums: &[Option<&u64>]) -> Result<bool, DesktopEntryError> {
        let path = self.icon_file(size);
        let is_rustides = matches!(find(&path)?, Found::File(content) if checksums.contains(&Some(&xxh3_64(&content))));
        if is_rustides {
            delete(&path)?;
        }
        Ok(is_rustides)
    }

    /// Gives the file at `path` the content `content`, and creates the folders on the way to it.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible. Then the file is as it was.
    fn write(&self, path: &Path, content: &[u8]) -> Result<(), DesktopEntryError> {
        let folder = path.parent().unwrap_or(&self.data);
        create_private_folder(folder).and_then(|()| write_whole_file(path, content)).map_err(|source| DesktopEntryError::Failed { path: path.to_path_buf(), source })
    }

    /// Renews the date of the folder of the icon theme. The icon theme specification asks for that: whoever keeps icons in a cache looks only at this date to
    /// see whether there are others.
    fn renew_date_of_theme(&self) {
        let theme = self.data.join(THEME_FOLDER);
        // Windows does not open a folder like this, but no desktop there looks at it either.
        if let Err(error) = File::open(&theme).and_then(|folder| folder.set_modified(SystemTime::now())) {
            tracing::debug!(%error, "a desktop may show the earlier icon for a while");
        }
    }
}

impl WrittenEntry {
    /// Returns what the entry `text` says, or `None` when Rustide did not write it.
    fn from_text(text: &str) -> Option<Self> {
        let list = text.lines().find_map(|line| line.strip_prefix(ICONS_KEY))?;
        let icon = |part: &str| {
            let (size, checksum) = part.split_once(':')?;
            Some((size.parse().ok()?, u64::from_str_radix(checksum, 16).ok()?))
        };
        let program = text.lines().find(|line| line.starts_with(PROGRAM_KEY)).unwrap_or_default().to_owned();
        Some(Self { program, icons: list.split(';').filter_map(icon).collect() })
    }

    /// Returns the whole text of the entry.
    fn text(&self) -> String {
        let mut icons = String::new();
        for (size, checksum) in &self.icons {
            // Writing to a string cannot fail.
            let _: Result<(), std::fmt::Error> = write!(icons, "{size}:{checksum:016x};");
        }
        format!(
            "# Rustide has written this file and keeps it up to date, because the desktop finds its icon here.\n\
             # Tools > Show in Application Menu takes it away. To change it yourself, delete the line that begins with\n\
             # {ICONS_KEY} and Rustide leaves the file alone.\n\
             [Desktop Entry]\n\
             Type=Application\n\
             Name=Rustide\n\
             Comment=Edit, build, test and debug programs\n\
             {}\n\
             Icon=rustide\n\
             Terminal=false\n\
             StartupWMClass=rustide\n\
             Categories=Development;IDE;\n\
             {ICONS_KEY}{icons}\n",
            self.program
        )
    }
}

/// Returns the value of the key `Exec` that starts `program`, or `None` when a desktop cannot start it: the desktop entry specification allows no equals sign
/// in its path, and only text in UTF-8 without control characters.
///
/// Two rules apply one after the other. In a quoted argument, a backslash goes before a quote, a backtick, a dollar sign and a backslash, and a percent sign is
/// doubled. In every value of the file, a backslash is doubled.
pub(crate) fn quoted_program(program: &Path) -> Option<String> {
    let path = program.to_str().filter(|path| !path.is_empty() && !path.contains('=') && !path.chars().any(char::is_control))?;
    let mut value = String::from("\"");
    for character in path.chars() {
        match character {
            '\\' => value.push_str(r"\\\\"),
            '"' | '`' | '$' => value.extend(['\\', '\\', character]),
            '%' => value.push_str("%%"),
            other => value.push(other),
        }
    }
    value.push('"');
    Some(value)
}

/// Returns what is at `path`, behind all links.
///
/// # Errors
///
/// Returns why nobody can say.
fn find(path: &Path) -> Result<Found, DesktopEntryError> {
    let failed = |source: io::Error| DesktopEntryError::Failed { path: path.to_path_buf(), source };
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Found::Nothing),
        Err(error) => return Err(failed(error)),
    }
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.len() <= LARGEST_FILE => fs::read(path).map(Found::File).map_err(failed),
        Ok(_) => Ok(Found::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Found::Other),
        Err(error) => Err(failed(error)),
    }
}

/// Deletes the file at `path`.
///
/// # Errors
///
/// Returns why that was not possible.
fn delete(path: &Path) -> Result<(), DesktopEntryError> {
    fs::remove_file(path).map_err(|source| DesktopEntryError::Failed { path: path.to_path_buf(), source })
}

/// Returns the kind of the account that runs Rustide.
#[cfg(unix)]
fn current_account() -> AccountKind {
    if rustix::process::geteuid().is_root() { AccountKind::Superuser } else { AccountKind::User }
}

/// Returns the kind of the account that runs Rustide. Without such entries it does not matter.
#[cfg(not(unix))]
const fn current_account() -> AccountKind {
    AccountKind::User
}

#[cfg(test)]
#[path = "../tests/unit/desktop_entry.rs"]
mod tests;
