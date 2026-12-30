//! The [`TestRepository`] type.

use std::{
    ffi::OsStr,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use rustide_platform::fixtures::recycle_bin_in;
use tempfile::TempDir;

use crate::GitProgram;

/// The variables that point Git to a repository or change what it does. They are taken out, so that tests do not depend on where they are started from.
const INHERITED_VARIABLES: [&str; 8] =
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE", "GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"];

/// A repository in a temporary folder, made and changed with the installed Git as a user does in a terminal.
///
/// Git never sees the configuration of this computer or its user: it gets an empty home folder, a configuration file of its own with an invented name, and it
/// looks for no repository above the temporary folder.
#[derive(Debug)]
pub struct TestRepository {
    /// The temporary folder that holds the home folder, the repository and whatever else the test makes.
    root: TempDir,
}

impl TestRepository {
    /// Creates an empty repository, whose first branch is `main`, in the folder `Shop`.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be created, or what Git said, also when there is no Git on this computer.
    pub fn new() -> io::Result<Self> {
        let repository = Self::without_repository()?;
        repository.git(["init", "--quiet"])?;
        Ok(repository)
    }

    /// Creates the folder `Shop` with no repository in it.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be created.
    pub fn without_repository() -> io::Result<Self> {
        let repository = Self { root: TempDir::new()? };
        fs::create_dir_all(repository.folder())?;
        fs::create_dir_all(repository.root().join("home"))?;
        fs::write(
            repository.user_configuration(),
            "[user]\n\tname = Ada Example\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n[protocol \"file\"]\n\tallow = always\n",
        )?;
        Ok(repository)
    }

    /// Returns the temporary folder around the repository.
    pub fn root(&self) -> &Path {
        self.root.path()
    }

    /// Returns the repository's top folder.
    pub fn folder(&self) -> PathBuf {
        self.root().join("Shop")
    }

    /// Returns the path of `name`, whose parts are separated by slashes, in the repository's top folder.
    pub fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder(), |path, part| path.join(part))
    }

    /// Returns the file with the user's own Git configuration.
    pub fn user_configuration(&self) -> PathBuf {
        self.root().join("home").join("gitconfig")
    }

    /// Writes `text` into the file `name` of the repository, creating its folders.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    pub fn write(&self, name: &str, text: &str) -> io::Result<()> {
        let path = self.path(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)
    }

    /// Writes `text` into the file `name` and commits all changes with `name` as the message.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    pub fn commit_file(&self, name: &str, text: &str) -> io::Result<()> {
        self.write(name, text)?;
        self.git(["add", "--all"])?;
        self.git(["commit", "--quiet", "--message", name]).map(drop)
    }

    /// Runs Git with `arguments` in the repository's top folder and returns what it printed.
    ///
    /// # Errors
    ///
    /// Returns what Git said when it fails.
    pub fn git<Argument: AsRef<OsStr>>(&self, arguments: impl IntoIterator<Item = Argument>) -> io::Result<String> {
        self.git_in(&self.folder(), arguments, b"")
    }

    /// Runs Git with `arguments` in `folder`, hands it `input`, and returns what it printed.
    ///
    /// # Errors
    ///
    /// Returns what Git said when it fails.
    pub fn git_in<Argument: AsRef<OsStr>>(&self, folder: &Path, arguments: impl IntoIterator<Item = Argument>, input: &[u8]) -> io::Result<String> {
        let mut command = Command::new("git");
        self.prepare(command.args(arguments).current_dir(folder).env("GIT_EDITOR", "true"));
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        if let Some(mut standard_input) = child.stdin.take() {
            standard_input.write_all(input)?;
        }
        let output = child.wait_with_output()?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim_end().to_owned())
        } else {
            Err(io::Error::other(format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))))
        }
    }

    /// Puts entries into the index as they are, without files on disk, so that names and states are possible that this computer's disk cannot hold. An entry is
    /// a mode, a stage (0, or 1 to 3 for a conflict) and the bytes of a path.
    ///
    /// # Errors
    ///
    /// Returns what Git said when it fails.
    pub fn add_to_index(&self, entries: &[(&str, u8, &[u8])]) -> io::Result<()> {
        let blob = self.git_in(&self.folder(), ["hash-object", "-w", "--stdin"], b"text\n")?;
        let mut input = Vec::new();
        for (mode, stage, path) in entries {
            input.extend_from_slice(format!("{mode} {blob} {stage}\t").as_bytes());
            input.extend_from_slice(path);
            input.push(0);
        }
        self.git_in(&self.folder(), ["-c", "core.protectNTFS=false", "update-index", "--add", "-z", "--index-info"], &input).map(drop)
    }

    /// Gives `command` the environment of [`TestRepository::git`], for Git itself and for programs that run it, such as Rustide. Rustide's own configuration is
    /// then in the repository's home folder too.
    pub fn prepare(&self, command: &mut Command) {
        command.envs(self.variables());
        for variable in INHERITED_VARIABLES {
            command.env_remove(variable);
        }
    }

    /// Returns the installed Git as Rustide runs it, in the same environment as [`TestRepository::git`].
    pub fn program(&self) -> GitProgram {
        self.with_variables(GitProgram::from_environment())
    }

    /// Returns the installed Git as [`TestRepository::program`] does, but one that does not know the setting `safe.bareRepository`, as versions before 2.38.
    ///
    /// # Errors
    ///
    /// Returns why the program that stands for it could not be written.
    pub fn older_program(&self) -> io::Result<GitProgram> {
        write_older_git(self.root()).map(|path| self.with_variables(GitProgram::new(path)))
    }

    /// Returns the program at `path`, which stands for Git, in the same environment as [`TestRepository::git`].
    pub fn program_at(&self, path: PathBuf) -> GitProgram {
        self.with_variables(GitProgram::new(path))
    }

    /// Returns `program` with the variables of this repository, and with a recycle bin beside it, so that no test puts anything into that of the computer.
    fn with_variables(&self, program: GitProgram) -> GitProgram {
        let program = program.with_recycle_bin(recycle_bin_in(&self.root().join("trash"), None));
        self.variables().into_iter().fold(program, |changed, (name, value)| changed.with_variable(name, value))
    }

    /// Returns the variables that keep Git away from this computer's configuration and from repositories around the temporary folder.
    fn variables(&self) -> [(&'static str, PathBuf); 7] {
        let home = self.root().join("home");
        [
            ("HOME", home.clone()),
            ("XDG_CONFIG_HOME", home),
            ("GIT_CONFIG_GLOBAL", self.user_configuration()),
            ("GIT_CONFIG_NOSYSTEM", PathBuf::from("1")),
            ("GIT_CEILING_DIRECTORIES", self.root().to_owned()),
            ("GIT_TERMINAL_PROMPT", PathBuf::from("0")),
            ("LC_ALL", PathBuf::from("C")),
        ]
    }
}

/// Writes a program into `folder` that runs the installed Git with another name for the setting `safe.bareRepository`, which Git then ignores, and returns its
/// path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(windows)]
fn write_older_git(folder: &Path) -> io::Result<PathBuf> {
    let path = folder.join("older-git.cmd");
    fs::write(&path, "@echo off\r\nset \"given=%*\"\r\ngit %given:safe.bareRepository=safe.unknownSetting%\r\n")?;
    Ok(path)
}

/// Writes a program into `folder` that runs the installed Git with another name for the setting `safe.bareRepository`, which Git then ignores, and returns its
/// path.
///
/// # Errors
///
/// Returns why it could not be written.
#[cfg(unix)]
fn write_older_git(folder: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;

    let path = folder.join("older-git");
    let text = "#!/bin/sh\nfor given do\n\tshift\n\tcase $given in safe.bareRepository=*) given=safe.unknownSetting=1 ;; esac\n\tset -- \"$@\" \"$given\"\ndone\nexec git \"$@\"\n";
    fs::write(&path, text)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}
