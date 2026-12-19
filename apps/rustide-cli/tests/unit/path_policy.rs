//! Unit tests for [`PathPolicy`].

use std::{
    fs, io,
    path::{Path, PathBuf},
    slice,
};

use tempfile::TempDir;

use crate::path_policy::{PathPolicy, normalize_lexically};

/// What lies at the path `.git` of a folder.
#[derive(Debug, Clone, Copy)]
enum GitEntry {
    /// Nothing yet.
    Missing,
    /// Git's data folder, as `git init` makes it.
    Folder,
    /// The file that a submodule and a linked worktree have there. It says where the data folder is.
    File,
}

impl GitEntry {
    /// Every one of them.
    const ALL: [Self; 3] = [Self::Missing, Self::Folder, Self::File];

    /// Makes the entry in `folder`, which is created when it is missing.
    ///
    /// # Errors
    ///
    /// Returns why it could not be made.
    fn create_in(self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let entry = folder.join(".git");
        match self {
            Self::Missing => Ok(()),
            Self::Folder => fs::create_dir_all(entry.join("hooks")).and_then(|()| fs::write(entry.join("config"), "[core]\n")),
            Self::File => fs::write(entry, "gitdir: elsewhere\n"),
        }
    }
}

/// Returns `folder` followed by `rest` exactly as it is written, because joining two paths would change the spelling of some.
fn spelled(folder: &Path, rest: &str) -> PathBuf {
    PathBuf::from(format!("{}/{rest}", folder.display()))
}

/// Returns those of `paths` that an agent may use when `folder` is allowed, and those it may use when that is the open solution's folder.
fn usable(folder: &Path, paths: &[PathBuf]) -> Vec<PathBuf> {
    let given = PathPolicy::new(&[folder.to_path_buf()]);
    let solution = PathPolicy::new(&[]);
    let by_folder = paths.iter().filter(|path| given.allows(path, None));
    by_folder.chain(paths.iter().filter(|path| solution.allows(path, Some(folder)))).cloned().collect()
}

/// Makes `link` lead to `folder`. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(windows)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let status = Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, folder]).stdout(Stdio::null()).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("mklink did not work")) }
}

/// Makes `link` lead to `folder`.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

#[test]
fn allows_when_path_is_an_existing_file_inside_an_allowed_folder_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let file = allowed_folder.path().join("Program.cs");
    fs::write(&file, "class Program {}").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&file, None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_does_not_exist_yet_inside_an_allowed_folder_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&allowed_folder.path().join("new-folder").join("New.cs"), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_is_the_allowed_folder_itself_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(allowed_folder.path(), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_has_dot_segments_that_stay_inside_should_return_true() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(allowed_folder.path().join("source")).expect("a folder can be created in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&allowed_folder.path().join(".").join("source").join("..").join("Program.cs"), None);

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_path_is_outside_every_allowed_folder_should_return_false() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let other_folder = TempDir::new().expect("a temporary folder can be created");
    let file = other_folder.path().join("secret.txt");
    fs::write(&file, "secret").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(&file, None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_is_relative_should_return_false() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[allowed_folder.path().to_path_buf()]);

    // Act
    let is_allowed = policy.allows(Path::new("Program.cs"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_parent_segments_climb_out_of_the_allowed_folder_should_return_false() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("allowed");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    fs::write(parent_folder.path().join("secret.txt"), "secret").expect("a file can be written in a temporary folder");
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));
    let cases = [
        ("through an existing folder", allowed_folder.join("..").join("secret.txt")),
        ("through a missing folder", allowed_folder.join("missing").join("..").join("..").join("secret.txt")),
        ("to a missing file", allowed_folder.join("..").join("missing.txt")),
    ];

    for (case, path) in cases {
        // Act
        let is_allowed = policy.allows(&path, None);

        // Assert
        assert!(!is_allowed, "case: {case}");
    }
}

#[test]
fn allows_when_path_is_in_a_sibling_whose_name_starts_with_the_allowed_folder_name_should_return_false() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("project");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    fs::create_dir_all(parent_folder.path().join("project-secrets")).expect("a folder can be created in a temporary folder");
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));

    // Act
    let is_allowed = policy.allows(&parent_folder.path().join("project-secrets").join("key.txt"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_is_inside_the_solution_folder_should_return_true() {
    // Arrange
    let solution_folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[]);

    // Act
    let is_allowed = policy.allows(&solution_folder.path().join("App").join("App.csproj"), Some(solution_folder.path()));

    // Assert
    assert!(is_allowed);
}

#[test]
fn allows_when_no_folder_is_allowed_and_no_solution_is_open_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let policy = PathPolicy::new(&[]);

    // Act
    let is_allowed = policy.allows(&folder.path().join("Program.cs"), None);

    // Assert
    assert!(!is_allowed);
}

#[test]
fn allows_when_path_spells_the_allowed_folder_in_another_case_should_follow_the_file_system() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("project");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    let other_spelling = parent_folder.path().join("PROJECT");
    // On a file system that ignores case both spellings name one folder, and the path is inside it; on one that does
    // not, "PROJECT" is a different, missing folder, and the path is outside.
    let is_same_folder = fs::canonicalize(&other_spelling).ok() == fs::canonicalize(&allowed_folder).ok();
    let policy = PathPolicy::new(slice::from_ref(&allowed_folder));

    // Act
    let is_allowed = policy.allows(&other_spelling.join("Program.cs"), None);

    // Assert
    assert_eq!(is_allowed, is_same_folder);
}

#[test]
fn normalize_lexically_when_path_has_dot_and_parent_segments_should_remove_them() {
    // Arrange
    let cases = [
        ("current folder", Path::new("/solution/./source"), Path::new("/solution/source")),
        ("parent folder", Path::new("/solution/source/../tests"), Path::new("/solution/tests")),
        ("parent of the root", Path::new("/../solution"), Path::new("/solution")),
        ("nothing to remove", Path::new("/solution/source"), Path::new("/solution/source")),
    ];

    for (case, path, expected) in cases {
        // Act
        let normalized = normalize_lexically(path);

        // Assert
        assert_eq!(normalized, expected, "case: {case}");
    }
}

/// Covers GITBASE-098 on every platform: the entry `.git` and everything in it, at any depth, whatever is there now, and however the way to it is written.
#[test]
fn allows_when_path_leads_to_gits_folder_should_return_false() {
    // Arrange
    let names = [
        ".git",
        ".git/",
        ".git/config",
        ".git/hooks/pre-commit",
        ".git/modules/library/config",
        ".git/new/file",
        "./.git/config",
        ".git/./config",
        ".git/hooks/../config",
        "source/../.git/config",
        "missing/../.git/config",
        "missing/deeper/../../.git/config",
        "source//.git//config",
        "source/.git/config",
        "missing/.git/config",
        "vendor/library/.git",
        "vendor/library/.git/config",
    ];

    for entry in GitEntry::ALL {
        let folder = TempDir::new().expect("a temporary folder can be created");
        for repository in ["", "source", "vendor/library"] {
            entry.create_in(&folder.path().join(repository)).expect("a temporary folder can be filled");
        }
        let paths: Vec<PathBuf> = names.iter().map(|name| spelled(folder.path(), name)).collect();

        // Act
        let usable = usable(folder.path(), &paths);

        // Assert
        assert_eq!(usable, Vec::<PathBuf>::new(), "case: {entry:?}");
    }
}

/// Covers GITBASE-098 for the spellings that count on Windows only. It takes a name in any case, leaves out dots and spaces at its end, reads what follows a
/// colon as the name of a stream, and takes both kinds of slashes. While nothing is there, only the name itself can tell.
#[cfg(windows)]
#[test]
fn allows_when_windows_takes_the_name_for_gits_folder_should_return_false() {
    // Arrange
    let spellings = [
        ".GIT",
        ".Git",
        ".git.",
        ".git...",
        ".git ",
        ".git  ",
        ".git. .",
        ".GIT. ",
        ".git::$INDEX_ALLOCATION",
        ".git:$I30:$INDEX_ALLOCATION",
        ".GIT::$index_allocation",
        ".git::$DATA",
        ".git:stream",
        ".git :stream",
    ];

    for entry in GitEntry::ALL {
        let folder = TempDir::new().expect("a temporary folder can be created");
        entry.create_in(folder.path()).expect("a temporary folder can be filled");
        let paths: Vec<PathBuf> = spellings
            .iter()
            .flat_map(|name| [name.to_string(), format!("{name}/config"), format!("{name}\\config"), format!("missing\\..\\{name}\\hooks\\pre-commit")])
            .chain([".git\\config", "source\\.git/config", ".\\.git\\hooks\\..\\config", "missing\\..\\.git\\config"].map(str::to_owned))
            .map(|rest| spelled(folder.path(), &rest))
            .collect();

        // Act
        let usable = usable(folder.path(), &paths);

        // Assert
        assert_eq!(usable, Vec::<PathBuf>::new(), "case: {entry:?}");
    }
}

/// Covers GITBASE-098 for every spelling that this computer's file system takes for `.git`, which depends on the disk more than on the operating system:
/// another case on most disks of Windows and macOS, the short name on Windows where the disk makes one, and characters nobody sees on older disks of macOS.
#[test]
fn allows_when_the_file_system_takes_the_name_for_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    let spellings = [".GIT", ".Git", ".giT", "GIT~1", "git~1", ".g\u{200c}it", ".git\u{200d}", ".git.", ".git ", ".git::$INDEX_ALLOCATION"];
    let is_same = |name: &&str| fs::read_to_string(folder.path().join(name).join("config")).is_ok_and(|text| text == "[core]\n");
    let taken: Vec<&str> = spellings.into_iter().filter(is_same).collect();
    let paths: Vec<PathBuf> =
        taken.iter().flat_map(|name| ["", "/config", "/hooks/pre-commit", "/new/file"].map(|rest| spelled(folder.path(), &format!("{name}{rest}")))).collect();

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new(), "taken for .git: {taken:?}");
}

/// Covers GITBASE-098 where the file system ignores case and `.git` is not there yet: a file made as `.GIT/config` is in Git's folder from then on.
#[test]
fn allows_when_gits_folder_is_missing_and_case_does_not_count_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join("source")).expect("a folder can be created in a temporary folder");
    let is_case_ignored = folder.path().join("SOURCE").exists();
    let paths = [".GIT/config", ".Git/hooks/pre-commit", "source/.GIT"].map(|rest| spelled(folder.path(), rest));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert!(!is_case_ignored || usable.is_empty(), "usable: {usable:?}");
}

/// Covers GITBASE-098 for links to folders, on every platform. On Windows they are junctions.
#[test]
fn allows_when_a_link_leads_to_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    let git_folder = folder.path().join(".git");
    for (target, link) in [(git_folder.clone(), "data"), (git_folder.join("hooks"), "scripts"), (folder.path().to_path_buf(), "again")] {
        link_folder(&target, &folder.path().join(link)).expect("the folder can be linked");
    }
    let names = ["data", "data/config", "data/new/file", "scripts/pre-commit", "again/.git/config", "again/data/config", "missing/../data/config"];
    let paths = names.map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098 for links to a folder in Git's folder that does not exist yet. On Windows they are junctions.
#[test]
fn allows_when_a_link_leads_to_a_missing_folder_in_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    link_folder(&folder.path().join(".git").join("later"), &folder.path().join("scripts")).expect("the folder can be linked");
    link_folder(&folder.path().join("scripts"), &folder.path().join("chained")).expect("the folder can be linked");
    let paths = ["scripts", "scripts/pre-commit", "chained/pre-commit"].map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098 for links to a file that does not exist yet: writing to such a link makes the hook. Only on Linux and macOS can every user make them.
#[cfg(unix)]
#[test]
fn allows_when_a_link_leads_to_a_missing_file_in_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    let hook = PathBuf::from(".git/hooks/pre-commit");
    for (target, link) in [(folder.path().join(&hook), "absolute.sh"), (hook, "relative.sh"), (PathBuf::from("relative.sh"), "chained.sh")] {
        link_folder(&target, &folder.path().join(link)).expect("a link can be created");
    }
    let paths = ["absolute.sh", "relative.sh", "chained.sh"].map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098 for `..` after a link, which leads out of the link's target on Linux and macOS. Windows takes both parts away before it looks at the
/// link.
#[cfg(unix)]
#[test]
fn allows_when_a_path_climbs_from_a_link_into_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    link_folder(&folder.path().join(".git/hooks"), &folder.path().join("scripts")).expect("the folder can be linked");
    let paths = ["scripts/../config", "scripts/../description"].map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098: a folder that was given with `--allow`, or a solution, opens nothing when it is in Git's folder itself.
#[test]
fn allows_when_the_allowed_folder_is_in_gits_folder_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    GitEntry::Folder.create_in(folder.path()).expect("a temporary folder can be filled");
    let link = folder.path().join("data");
    link_folder(&folder.path().join(".git"), &link).expect("the folder can be linked");
    let given = [spelled(folder.path(), ".git"), spelled(folder.path(), ".git/hooks"), spelled(folder.path(), ".git/modules/library"), link];

    for allowed_folder in given {
        let paths = ["", "config", "new/file"].map(|rest| allowed_folder.join(rest));

        // Act
        let usable = usable(&allowed_folder, &paths);

        // Assert
        assert_eq!(usable, Vec::<PathBuf>::new(), "case: {}", allowed_folder.display());
    }
}

/// Covers GITBASE-098, last part: names that only look like `.git` are ordinary on every platform, whether they exist or not.
#[test]
fn allows_when_a_name_only_resembles_gits_folder_should_return_true() {
    // Arrange
    let names = [
        ".gitignore",
        ".gitattributes",
        ".gitmodules",
        ".gitkeep",
        ".git-blame-ignore-revs",
        ".github/workflows/build.yml",
        ".gitlab/ci.yml",
        "source/.gitignore",
        "my.git/config",
        "library.git",
        "git/config",
        "source/git/hooks/pre-commit",
        ".git.txt",
        ".git_old/config",
        "x.git.",
        "..git/config",
        ".gi/config",
    ];

    for entry in GitEntry::ALL {
        let folder = TempDir::new().expect("a temporary folder can be created");
        entry.create_in(folder.path()).expect("a temporary folder can be filled");
        let paths: Vec<PathBuf> = names.iter().map(|name| spelled(folder.path(), name)).collect();

        for is_there in [false, true] {
            if is_there {
                for path in &paths {
                    fs::create_dir_all(path).expect("a folder can be created in a temporary folder");
                }
            }

            // Act
            let usable = usable(folder.path(), &paths);

            // Assert
            assert_eq!(usable, [paths.clone(), paths.clone()].concat(), "case: {entry:?}, there: {is_there}");
        }
    }
}

/// Covers AGENTS.md rule 63 for links to a folder that does not exist yet: whatever is made through them is made outside. On Windows they are junctions.
#[test]
fn allows_when_a_link_leads_to_a_missing_folder_outside_should_return_false() {
    // Arrange
    let parent_folder = TempDir::new().expect("a temporary folder can be created");
    let allowed_folder = parent_folder.path().join("allowed");
    fs::create_dir_all(&allowed_folder).expect("a folder can be created in a temporary folder");
    for (target, link) in [(parent_folder.path().join("later"), "out"), (allowed_folder.join("out"), "chained"), (allowed_folder.join("new"), "inside")] {
        link_folder(&target, &allowed_folder.join(link)).expect("the folder can be linked");
    }
    let paths = ["out", "out/file.txt", "chained/new/file.txt", "missing/../out/file.txt", "inside/file.txt"].map(|name| spelled(&allowed_folder, name));

    // Act
    let usable = usable(&allowed_folder, &paths);

    // Assert
    let inside = spelled(&allowed_folder, "inside/file.txt");
    assert_eq!(usable, [inside.clone(), inside]);
}

/// Covers GITBASE-098 and AGENTS.md rule 63 in doubt: nobody can say where links lead that only lead to each other.
#[test]
fn allows_when_links_lead_to_each_other_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    for (target, link) in [("second", "first"), ("first", "second")] {
        link_folder(&folder.path().join(target), &folder.path().join(link)).expect("the folder can be linked");
    }
    let paths = ["first", "second/file.txt"].map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098 for an entry `.git` that is a link itself, to a folder with an ordinary name, also on the way of another link.
#[test]
fn allows_when_gits_folder_is_a_link_should_return_false() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join("data").join("hooks")).expect("a folder can be created in a temporary folder");
    let git_folder = folder.path().join(".git");
    for (target, link) in [(folder.path().join("data"), ".git"), (git_folder.join("hooks"), "scripts")] {
        link_folder(&target, &folder.path().join(link)).expect("the folder can be linked");
    }
    let paths = [".git", ".git/config", ".git/hooks/pre-commit", "scripts/pre-commit"].map(|name| spelled(folder.path(), name));

    // Act
    let usable = usable(folder.path(), &paths);

    // Assert
    assert_eq!(usable, Vec::<PathBuf>::new());
}

/// Covers GITBASE-098 for the reason that an agent is told, whatever is at the path `.git`. On Linux and macOS a path below a file cannot be read at all.
#[test]
fn is_in_git_folder_when_path_leads_there_should_return_true_for_no_other_path() {
    for entry in GitEntry::ALL {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be created");
        entry.create_in(folder.path()).expect("a temporary folder can be filled");
        let paths = [".git", ".git/config", ".git/hooks/pre-commit", ".gitignore", "source/Program.cs"].map(|name| spelled(folder.path(), name));

        // Act
        let closed = paths.each_ref().map(|path| PathPolicy::is_in_git_folder(path));

        // Assert
        assert_eq!(closed, [true, true, true, false, false], "case: {entry:?}");
    }
    assert!(!PathPolicy::is_in_git_folder(Path::new(".git/config")), "a relative path is refused for being one");
}
