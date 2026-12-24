//! The [`PathDestination`] type.

use std::{
    borrow::Cow,
    ffi::OsStr,
    fs, io,
    path::{self, Component, Components, MAIN_SEPARATOR_STR, Path, PathBuf, Prefix},
};

use crate::path_spelling::small_letter;

/// The name of Git's own data folder, or of the file or link that stands for it.
const GIT_FOLDER_NAME: &str = ".git";

/// The name of the folder beside a solution file in which Rustide keeps what belongs to the solution (ADR 0007).
const RUSTIDE_FOLDER_NAME: &str = ".rt";

/// How often a path is followed on from the place that a link names before nobody can say where it leads, as for links that lead to each other.
const MOST_DETOURS: usize = 40;

/// Whether the disks of this operating system usually find a file by its name in other upper and lower case.
pub const DISKS_USUALLY_IGNORE_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// Where a path leads, and whether that is Git's own data folder: an entry named `.git`, or something in one or behind one.
///
/// [`PathDestination::of`] follows the path as the operating system would: each link leads on to its target, also when nothing is there yet, every entry that
/// exists takes the name that is stored on disk, and `..` leads to the folder above the one that was reached. So `..`, a link or a different spelling of a name
/// hides nothing. [`PathDestination::by_name`] only reads the path itself, which is all that can be done where the disk must not be asked.
///
/// The answer holds for the moment it is given. Whoever can change links at the same time can make the path lead elsewhere afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathDestination {
    /// The path that is reached, or `None` when nobody can say, because an entry on the way cannot be read or links lead to each other.
    path: Option<PathBuf>,
    /// Whether that is an entry named `.git`, or the way there goes through one.
    is_in_git_folder: bool,
}

impl PathDestination {
    /// Follows `path` from its root. This reads the disk, so it belongs on a background thread.
    pub fn of(path: &Path) -> Self {
        let mut destination = Self { path: None, is_in_git_folder: false };
        // On Windows this does what the system does with a path before it looks at the disk: it takes away `..` together with the name before it, and dots and
        // spaces at the end of names.
        let Ok(mut path) = path::absolute(path) else { return destination };
        if let Some(stored) = stored_without_links(&path) {
            destination.is_in_git_folder = has_git_folder_name(&stored);
            destination.path = Some(stored);
            return destination;
        }
        for _ in 0..MOST_DETOURS {
            match follow(&path) {
                Step::Detour { next, is_git_folder } => {
                    destination.is_in_git_folder |= is_git_folder;
                    path = next;
                }
                Step::End(reached) => {
                    destination.is_in_git_folder |= has_git_folder_name(&reached);
                    destination.path = Some(reached);
                    break;
                }
                Step::Unknown(in_doubt) => {
                    // The names still tell when it is in Git's folder.
                    destination.is_in_git_folder |= has_git_folder_name(&normalize_lexically(&in_doubt));
                    break;
                }
            }
        }
        destination
    }

    /// Takes `path` as it is written, without `.` and `..`, and does not look at the disk. Links are not noticed.
    pub fn by_name(path: &Path) -> Self {
        let path = path::absolute(path).ok().map(|absolute| normalize_lexically(&absolute));
        let is_in_git_folder = path.as_deref().is_some_and(has_git_folder_name);
        Self { path, is_in_git_folder }
    }

    /// Returns the path that is reached, which holds no link and is spelled as on disk as far as it exists if the path was followed. It is `None` when nobody
    /// can say where the path leads.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Returns whether this is an entry named `.git`, in any spelling that some operating system takes for it, or lies in one or behind one.
    pub const fn is_in_git_folder(&self) -> bool {
        self.is_in_git_folder
    }

    /// Returns whether this is an entry named `.rt`, in any spelling that some operating system takes for it, or lies in one: the folder in which Rustide keeps
    /// what belongs to a solution.
    pub fn is_in_rustide_folder(&self) -> bool {
        self.path.as_deref().is_some_and(is_in_rustide_folder)
    }

    /// Returns whether this is `folder` or lies in it, for refusing what does: where disks usually ignore case, so does this, and both ways in which Windows
    /// writes a drive or a share count as the same.
    pub fn lies_in(&self, folder: &Path) -> bool {
        let Some(path) = &self.path else { return false };
        let mut parts = path.components().map(part_key);
        folder.components().map(part_key).all(|part| parts.next() == Some(part))
    }
}

/// What following a path has led to.
#[derive(Debug)]
enum Step {
    /// The path goes on from another place.
    Detour {
        /// The path that has to be followed instead.
        next: PathBuf,
        /// Whether it was a link named `.git` that led there: what it leads to can have any name.
        is_git_folder: bool,
    },
    /// This is where it leads.
    End(PathBuf),
    /// An entry on this path cannot be read.
    Unknown(PathBuf),
}

/// Returns `path` with `.` segments removed and each `..` segment removed together with the segment before it,
/// without looking at the disk. A `..` at the root stays at the root.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => push_part(&mut normalized, component),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
        }
    }
    normalized
}

/// Adds `part` to the end of `path`. A name stays below `path` also when it reads like a path of its own, which `PathBuf::push` would put in the place of
/// `path`: after `\\?\` a name can hold slashes, such as `//server/share/Cart.cs`, and a colon can stand in a name everywhere. It costs the length of the name
/// only, where `PathBuf::push` goes through all of a path that begins with `\\?\`.
pub(crate) fn push_part(path: &mut PathBuf, part: Component<'_>) {
    let Component::Normal(name) = part else {
        path.push(part);
        return;
    };
    let text = path.as_mut_os_string();
    if needs_separator(text.as_encoded_bytes()) {
        text.push(MAIN_SEPARATOR_STR);
    }
    text.push(name);
}

/// Returns whether a separator has to come between the path `path` and a name that is added to it. None does after another one, nor after nothing, nor after a
/// drive alone, whose current folder the name is in then.
fn needs_separator(path: &[u8]) -> bool {
    let ends_in_separator = match path.last() {
        None => true,
        Some(b'\\') => cfg!(windows),
        // After `\\?\` a slash is a part of the name before it.
        Some(b'/') => !(cfg!(windows) && path.starts_with(br"\\?\")),
        Some(_) => false,
    };
    let is_drive_alone = cfg!(windows) && matches!(path, [letter, b':'] if letter.is_ascii_alphabetic());
    !ends_in_separator && !is_drive_alone
}

/// Returns the path that leads from `start` on over `rest`. Ordinary names are joined as the system does it. One that reads like a path of its own stays below
/// what stands before it ([`push_part`]).
fn joined(start: &Path, rest: &Components<'_>) -> PathBuf {
    let is_ordinary = |part: Component<'_>| match part {
        Component::Normal(name) => !name.as_encoded_bytes().iter().any(|byte| matches!(byte, b'/' | b':')),
        Component::CurDir | Component::ParentDir => true,
        Component::Prefix(_) | Component::RootDir => false,
    };
    if rest.clone().all(is_ordinary) {
        return start.join(rest.as_path());
    }
    let mut path = start.to_path_buf();
    for part in rest.clone() {
        push_part(&mut path, part);
    }
    path
}

/// Returns `path` as the disk has it when that is how it is written already, name for name: then no entry on the way is a link, and nothing has to be followed.
/// This asks the disk once instead of several times for each folder on the way, which counts when a search asks for thousands of files.
///
/// It says nothing about a path on another computer, which follows its links itself and does not tell.
fn stored_without_links(path: &Path) -> Option<PathBuf> {
    let is_on_a_disk_here = path.components().next().is_some_and(|first| match first {
        Component::Prefix(prefix) => matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
        Component::RootDir => true,
        Component::CurDir | Component::ParentDir | Component::Normal(_) => false,
    });
    if !is_on_a_disk_here {
        return None;
    }
    let stored = fs::canonicalize(path).ok()?;
    let is_same = path.components().map(exact_part).eq(stored.components().map(exact_part));
    is_same.then_some(stored)
}

/// Returns a part of a path for comparing it name for name, where only the two ways in which Windows writes a drive count as the same.
fn exact_part(component: Component<'_>) -> Cow<'_, OsStr> {
    match component {
        Component::Prefix(_) => Cow::Owned(part_key(component).into()),
        Component::RootDir | Component::CurDir | Component::ParentDir | Component::Normal(_) => Cow::Borrowed(component.as_os_str()),
    }
}

/// Follows `path` from its root to its end, to the first link, or to the first entry that does not exist.
fn follow(path: &Path) -> Step {
    let mut reached = PathBuf::new();
    let mut components = path.components();
    while let Some(component) = components.next() {
        let name = match component {
            Component::Prefix(_) => {
                reached.push(component);
                continue;
            }
            Component::RootDir => {
                reached.push(component);
                let Ok(root) = fs::canonicalize(&reached) else { return Step::Unknown(path.to_path_buf()) };
                reached = root;
                continue;
            }
            Component::CurDir => continue,
            Component::ParentDir => {
                reached.pop();
                continue;
            }
            Component::Normal(name) => name,
        };
        let mut entry = reached.clone();
        push_part(&mut entry, component);
        let unreadable = || Step::Unknown(joined(&entry, &components));
        match fs::symlink_metadata(&entry) {
            Ok(metadata) if metadata.is_symlink() => {
                let Ok(target) = fs::read_link(&entry) else { return unreadable() };
                return Step::Detour { next: joined(&reached.join(target), &components), is_git_folder: is_git_folder_name(name) };
            }
            Ok(_) => {
                let Ok(stored) = fs::canonicalize(&entry) else { return unreadable() };
                reached = stored;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let rest = normalize_lexically(&joined(&entry, &components));
                // Nothing below a missing entry can be a link, but `..` may lead out of it again.
                return if rest.starts_with(&entry) { Step::End(rest) } else { Step::Detour { next: rest, is_git_folder: false } };
            }
            // Such as `.git/config` on Linux and macOS when `.git` is a file.
            Err(_) => return unreadable(),
        }
    }
    Step::End(reached)
}

/// Returns whether one of the names in `path` is taken for `.rt`, the folder in which Rustide keeps what belongs to a solution. This goes by the path alone and
/// does not look at the disk.
pub fn is_in_rustide_folder(path: &Path) -> bool {
    has_name(path, RUSTIDE_FOLDER_NAME)
}

/// Returns whether one of the names in `path` is taken for `.git`.
fn has_git_folder_name(path: &Path) -> bool {
    has_name(path, GIT_FOLDER_NAME)
}

/// Returns whether some operating system or disk takes `name` for `.git`.
fn is_git_folder_name(name: &OsStr) -> bool {
    is_taken_for(name, GIT_FOLDER_NAME)
}

/// Returns whether one of the names in `path` is taken for `wanted`.
fn has_name(path: &Path, wanted: &str) -> bool {
    path.components().any(|component| matches!(component, Component::Normal(name) if is_taken_for(name, wanted)))
}

/// Returns whether some operating system or disk takes `name` for `wanted`. It is the same on every system, because a disk can come from another one: many
/// ignore case, Windows leaves out dots and spaces at the end and reads what follows a colon as the name of a stream, and older disks of macOS leave out
/// characters that nobody sees.
fn is_taken_for(name: &OsStr, wanted: &str) -> bool {
    let text = name.to_string_lossy();
    let visible: String = text.chars().filter(|character| !is_invisible(*character)).collect();
    let before_stream = visible.split(':').next().unwrap_or_default();
    before_stream.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(wanted)
}

/// Returns whether `character` only says how the text around it is shown, such as a joiner or a mark for the direction of writing.
const fn is_invisible(character: char) -> bool {
    matches!(character, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Returns what two parts of paths have in common when they mean the same, as [`is_same_path`](crate::is_same_path) compares them, for looking up a path among
/// many. Names that are not text can have it in common with others.
pub fn part_key(component: Component<'_>) -> String {
    let text = match component {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)),
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy()),
            Prefix::Verbatim(_) | Prefix::DeviceNS(_) => prefix.as_os_str().to_string_lossy().into_owned(),
        },
        Component::RootDir | Component::CurDir | Component::ParentDir | Component::Normal(_) => component.as_os_str().to_string_lossy().into_owned(),
    };
    if DISKS_USUALLY_IGNORE_CASE { text.chars().map(small_letter).collect() } else { text }
}

#[cfg(test)]
#[path = "../tests/unit/path_destination.rs"]
mod tests;
