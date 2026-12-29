//! The different ways to write the path of one file: telling whether two paths are the same, and writing a path plainly.

use std::{
    ffi::OsStr,
    fs,
    path::{self, Component, Path, PathBuf},
};

use crate::path_destination::{DISKS_USUALLY_IGNORE_CASE, PathDestination, normalize_lexically, part_key, push_part};

/// Returns the absolute path `path` written plainly, by its text alone: without `.`, `..` and repeated separators. A path without those stays as it is written,
/// whichever separators it has, and so does a relative one.
///
/// It is `None` when only the disk can tell, which [`plain_path_on_disk`] asks. Windows takes away `..` together with the name before it, whatever that name
/// is. Linux and macOS go to the folder above the one that the name leads to, which is another one when the name is a link, so there only a `..` at the root
/// can go by the text.
pub fn plain_path(path: &Path) -> Option<PathBuf> {
    plain_by_text(path, !cfg!(windows))
}

/// Returns the absolute path `path` written plainly, as [`plain_path`] does, and looks at the disk where the text is not enough. A link stays in the path
/// unless a `..` follows it. It is `None` when nobody can say where such a link leads.
///
/// This reads the disk, so it belongs on a background thread.
pub fn plain_path_on_disk(path: &Path) -> Option<PathBuf> {
    plain_path(path).or_else(|| go_up_as_linux_does(path))
}

/// Returns `path` with the separator of this system between its names, where Windows takes `/` too, and without `.` and repeated separators. It stays the same
/// path. Whoever hands a path to a program that compares paths by their text, as the language host does, needs it written so.
pub fn with_own_separators(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut written, part| {
        push_part(&mut written, part);
        written
    })
}

/// Returns whether `first` and `second`, both written plainly ([`plain_path`]), are the same path. Where disks usually ignore case, so does this, and both ways
/// in which Windows writes a drive or a share count as the same. It does not look at the disk, so it knows nothing of links, nor of a disk or folder that
/// treats case in the unusual way.
pub fn is_same_path(first: &Path, second: &Path) -> bool {
    let mut rest = second.components();
    first.components().all(|part| rest.next().is_some_and(|other| is_same_part(part, other))) && rest.next().is_none()
}

/// Returns the path that what is at `path` has once the file or folder at `old` is called `new`: `new` itself, or the same place below it. It is `None` when
/// `path` is neither at nor below `old`. All of them are written plainly ([`plain_path`]), and compared as [`is_same_path`] does it.
pub fn path_after_rename(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let mut rest = path.components();
    if !old.components().all(|part| rest.next().is_some_and(|other| is_same_part(part, other))) {
        return None;
    }
    let below = rest.as_path();
    Some(if below.as_os_str().is_empty() { new.to_path_buf() } else { new.join(below) })
}

/// Returns `path` written plainly, or `None` when `follows_links` holds, which says that `..` leads out of where the name before it leads, and a name comes
/// before a `..`.
fn plain_by_text(path: &Path, follows_links: bool) -> Option<PathBuf> {
    if !path.is_absolute() {
        return Some(path.to_path_buf());
    }
    let is_below_the_root = |component: &Component<'_>| matches!(component, Component::Normal(_));
    if follows_links && path.components().skip_while(|component| !is_below_the_root(component)).any(|component| component == Component::ParentDir) {
        return None;
    }
    let plain = normalize_lexically(&path::absolute(path).ok()?);
    // Equal paths of the same length differ in their separators at most.
    let is_plain_already = plain == path && plain.as_os_str().len() == path.as_os_str().len();
    Some(if is_plain_already { path.to_path_buf() } else { plain })
}

/// Returns `path` without `..`, each of which leads to the folder above the one that the path before it leads to.
fn go_up_as_linux_does(path: &Path) -> Option<PathBuf> {
    let mut reached = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => push_part(&mut reached, component),
            Component::CurDir => {}
            Component::ParentDir => {
                if fs::symlink_metadata(&reached).is_ok_and(|metadata| metadata.is_symlink()) {
                    reached = PathDestination::of(&reached).path()?.to_path_buf();
                }
                reached.pop();
            }
        }
    }
    Some(reached)
}

/// Returns whether two parts of paths mean the same.
fn is_same_part(first: Component<'_>, second: Component<'_>) -> bool {
    match (first, second) {
        (Component::Prefix(_), Component::Prefix(_)) => part_key(first) == part_key(second),
        (Component::Normal(first_name), Component::Normal(second_name)) => is_same_name(first_name, second_name),
        (Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir | Component::Normal(_), _) => first == second,
    }
}

/// Returns whether two names of files mean the same. Names that are not text differ as soon as a byte does.
fn is_same_name(first: &OsStr, second: &OsStr) -> bool {
    let is_same_without_capitals = |(one, other): (&str, &str)| one.chars().map(small_letter).eq(other.chars().map(small_letter));
    first == second || (DISKS_USUALLY_IGNORE_CASE && first.to_str().zip(second.to_str()).is_some_and(is_same_without_capitals))
}

/// Returns the small letter that a disk which ignores capitals takes for the same as `character`, or that itself. Only a pair of one capital and one small
/// letter is the same there, and a letter that merely shares its small letter with another one, such as the capital sharp s or the sign for Kelvin, is not.
pub fn small_letter(character: char) -> char {
    only(character.to_lowercase()).filter(|small| only(small.to_uppercase()) == Some(character)).unwrap_or(character)
}

/// Returns the character of `characters` if it is the only one.
fn only(mut characters: impl Iterator<Item = char>) -> Option<char> {
    characters.next().filter(|_| characters.next().is_none())
}

#[cfg(test)]
#[path = "../tests/unit/path_spelling.rs"]
mod tests;
