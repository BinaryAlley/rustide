//! The [`PathPolicy`] type.

use std::{
    ffi::OsStr,
    fs, io,
    path::{self, Component, Path, PathBuf},
};

/// The name of Git's own data folder, or of the file or link that stands for it.
const GIT_FOLDER_NAME: &str = ".git";

/// How often a path is followed on from the place that a link names before nobody can say where it leads, as for links that lead to each other.
const MOST_DETOURS: usize = 40;

/// Decides which paths an agent may pass to a command: absolute paths inside the folders the server was given or
/// inside the open solution's folder (AGENTS.md rule 63), but none in Git's own data folder (GITBASE-098).
///
/// Paths are compared after following them as the operating system would: each link leads on to its target, also when nothing is there yet, every entry that
/// exists takes the name that is stored on disk, and `..` leads to the folder above the one that was reached. A path cannot escape a folder through `..`,
/// a link or a different spelling of the folder's name. A path that cannot be followed to its end is refused.
///
/// The answer holds for the moment it is given. Whoever can change links at the same time can make the path lead elsewhere before the command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathPolicy {
    /// The folders, besides the open solution's folder, whose contents agents may access.
    allowed_folders: Vec<PathBuf>,
}

impl PathPolicy {
    /// Creates a policy that allows paths inside `allowed_folders` and, when a solution is open, its folder.
    pub(crate) fn new(allowed_folders: &[PathBuf]) -> Self {
        Self { allowed_folders: allowed_folders.to_vec() }
    }

    /// Returns whether `path` is absolute and lies inside one of the allowed folders or inside `solution_folder`, and not in Git's data folder.
    /// A path equal to one of those folders counts as inside it.
    pub(crate) fn allows(&self, path: &Path, solution_folder: Option<&Path>) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let Destination::Ordinary(resolved_path) = Destination::of(path) else { return false };
        self.allowed_folders.iter().map(PathBuf::as_path).chain(solution_folder).any(|folder| match Destination::of(folder) {
            Destination::Ordinary(resolved_folder) => resolved_path.starts_with(resolved_folder),
            Destination::GitFolder | Destination::Unknown => false,
        })
    }

    /// Returns whether `path` is refused because it leads to Git's data folder, which no folder that agents may use changes.
    pub(crate) fn is_in_git_folder(path: &Path) -> bool {
        path.is_absolute() && Destination::of(path) == Destination::GitFolder
    }
}

/// Where a path leads.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Destination {
    /// To this path, which holds no link and is spelled as on disk as far as it exists.
    Ordinary(PathBuf),
    /// To an entry named `.git`, or through one.
    GitFolder,
    /// Nobody can say, because an entry on the way cannot be read or links lead to each other.
    Unknown,
}

impl Destination {
    /// Follows the absolute path `path` from its root.
    fn of(path: &Path) -> Self {
        // On Windows this does what the system does with a path before it looks at the disk: it takes away `..` together with the name before it, and dots and
        // spaces at the end of names.
        let Ok(mut path) = path::absolute(path) else { return Self::Unknown };
        for _ in 0..MOST_DETOURS {
            match follow(&path) {
                Step::Detour(next) => path = next,
                Step::End(destination) => return destination,
            }
        }
        Self::Unknown
    }
}

/// What following a path has led to.
#[derive(Debug)]
enum Step {
    /// The path goes on from another place: this one has to be followed instead.
    Detour(PathBuf),
    /// This is where it leads.
    End(Destination),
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
                let Ok(root) = fs::canonicalize(&reached) else { return Step::End(Destination::Unknown) };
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
        let entry = reached.join(name);
        let unreadable = || Step::End(destination_in_doubt(&entry.join(components.as_path())));
        match fs::symlink_metadata(&entry) {
            // What a link named `.git` leads to can have any name.
            Ok(metadata) if metadata.is_symlink() && is_git_folder_name(name) => return Step::End(Destination::GitFolder),
            Ok(metadata) if metadata.is_symlink() => {
                let target = fs::read_link(&entry);
                return target.map_or_else(|_| unreadable(), |target| Step::Detour(reached.join(target).join(components.as_path())));
            }
            Ok(_) => {
                let Ok(stored) = fs::canonicalize(&entry) else { return unreadable() };
                reached = stored;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let rest = normalize_lexically(&entry.join(components.as_path()));
                // Nothing below a missing entry can be a link, but `..` may lead out of it again.
                return if rest.starts_with(&entry) { Step::End(destination_at(rest)) } else { Step::Detour(rest) };
            }
            // Such as `.git/config` on Linux and macOS when `.git` is a file.
            Err(_) => return unreadable(),
        }
    }
    Step::End(destination_at(reached))
}

/// Returns the destination `path`, which holds no link.
fn destination_at(path: PathBuf) -> Destination {
    let is_git_folder = path.components().any(|component| matches!(component, Component::Normal(name) if is_git_folder_name(name)));
    if is_git_folder { Destination::GitFolder } else { Destination::Ordinary(path) }
}

/// Returns the destination `path`, on which an entry cannot be read. Its names still tell when it is in Git's folder.
fn destination_in_doubt(path: &Path) -> Destination {
    match destination_at(normalize_lexically(path)) {
        Destination::GitFolder => Destination::GitFolder,
        Destination::Ordinary(_) | Destination::Unknown => Destination::Unknown,
    }
}

/// Returns whether some operating system or disk takes `name` for `.git`. It is the same on every system, because a disk can come from another one: many ignore
/// case, Windows leaves out dots and spaces at the end and reads what follows a colon as the name of a stream, and older disks of macOS leave out characters
/// that nobody sees.
fn is_git_folder_name(name: &OsStr) -> bool {
    let text = name.to_string_lossy();
    let visible: String = text.chars().filter(|character| !is_invisible(*character)).collect();
    let before_stream = visible.split(':').next().unwrap_or_default();
    before_stream.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(GIT_FOLDER_NAME)
}

/// Returns whether `character` only says how the text around it is shown, such as a joiner or a mark for the direction of writing.
const fn is_invisible(character: char) -> bool {
    matches!(character, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Returns `path` with `.` segments removed and each `..` segment removed together with the segment before it,
/// without looking at the disk. A `..` at the root stays at the root.
fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => normalized.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
        }
    }
    normalized
}

#[cfg(test)]
#[path = "../tests/unit/path_policy.rs"]
mod tests;
