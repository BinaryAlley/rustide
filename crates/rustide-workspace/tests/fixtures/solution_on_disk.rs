//! The [`SolutionOnDisk`] type.

use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome};
use tempfile::TempDir;

use crate::{SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionStateFolder, StateFileName, fixtures::fake_host_program::project_of};

/// The folder of the solution, inside the temporary folder.
const SOLUTION_FOLDER: &str = "Shop";

/// The name of the solution file in it.
const SOLUTION_NAME: &str = "Shop.slnx";

/// The folder for what belongs to this computer, inside the temporary folder, where the key of [`SolutionOnDisk::state_folder`] is.
const KEY_FOLDER: &str = "Computer/Rustide";

/// The solution `Shop`, whose files are really on disk, for the features that read them. Its projects are evaluated without a language host: they hold the
/// files the test names, whether these exist or not.
///
/// All paths are written with `/`, relative to a temporary folder that is removed with this value. The solution's folder is `Shop` in it, so a path such as
/// `Outside/Shared.cs` is outside the solution.
///
/// Every method panics when the disk refuses what the test needs, which makes the test fail.
#[derive(Debug)]
pub struct SolutionOnDisk {
    /// The temporary folder.
    _root: TempDir,
    /// The folder in it that all paths are relative to.
    base: PathBuf,
    /// The solution file's elements.
    elements: Vec<String>,
    /// The project files, each with the files the project holds.
    projects: Vec<(PathBuf, Vec<PathBuf>)>,
}

impl SolutionOnDisk {
    /// Creates a solution that holds nothing.
    pub fn new() -> Self {
        Self::below("")
    }

    /// Creates a solution that holds nothing, all of whose paths are in the folder `parents` of the temporary folder, such as `bin`.
    pub fn below(parents: &str) -> Self {
        // The usual name of a temporary folder begins with a dot, and folders with such names are left out of searches.
        let root = done(tempfile::Builder::new().prefix("rustide-").tempdir());
        let base = parents.split('/').fold(root.path().to_path_buf(), |folder, segment| folder.join(segment));
        done(fs::create_dir_all(base.join(SOLUTION_FOLDER)));
        Self { _root: root, base, elements: Vec::new(), projects: Vec::new() }
    }

    /// Returns the path of `relative`. An absolute path, such as that of a file on another computer, stays as it is.
    pub fn path(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.base.clone(), |folder, segment| folder.join(segment))
    }

    /// Returns the folder of the solution file.
    pub fn solution_folder(&self) -> PathBuf {
        self.path(SOLUTION_FOLDER)
    }

    /// Returns the path of the solution file, which is there once [`Self::load`] was called.
    pub fn solution_path(&self) -> PathBuf {
        self.solution_folder().join(SOLUTION_NAME)
    }

    /// Returns the folder of the key that marks what Rustide remembers of the solution. It does not exist at first.
    pub fn key_folder(&self) -> PathBuf {
        self.path(KEY_FOLDER)
    }

    /// Returns the folder in which Rustide remembers things about the solution, as a Rustide sees it that has just started. Nothing is created.
    pub fn state_folder(&self) -> SolutionStateFolder {
        SolutionStateFolder::new(&self.solution_path(), &self.key_folder())
    }

    /// Returns `name` as the name of a file or folder in [`Self::state_folder`], such as `builds/a.json`.
    pub fn state_name(name: &str) -> StateFileName {
        done(StateFileName::try_new(name).map_err(|error| io::Error::other(format!("{error:?}"))))
    }

    /// Remembers `content` in the file `name` of [`Self::state_folder`].
    pub fn remember(&self, name: &str, content: &[u8]) {
        done(self.state_folder().write(&Self::state_name(name), content).map_err(|error| io::Error::other(format!("{error:?}"))));
    }

    /// Returns everything below the folder `relative` as it is on the disk now: the paths, relative to the temporary folder and with `/`, and the content of
    /// each file, or `None` for a folder or a link. Links are not followed. A file that is locked, as that of a folder in use, has a content that says so.
    pub fn everything_below(&self, relative: &str) -> BTreeMap<String, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![relative.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(self.path(&folder)).into_iter().flatten().filter_map(Result::ok) {
                let kind = done(entry.file_type());
                let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
                let is_file = !kind.is_dir() && !kind.is_symlink();
                if kind.is_dir() {
                    folders.push(name.clone());
                }
                found.insert(name, is_file.then(|| content_of(&entry.path())));
            }
        }
        found
    }

    /// Lets nobody create anything directly in the folder `relative`, or lifts that again, which the removal of the temporary folder needs. Returns whether
    /// the system keeps this account from it, which some do not for an administrator.
    pub fn refuse_new_entries(&self, relative: &str, is_refused: bool) -> bool {
        let folder = self.path(relative);
        if cfg!(windows) {
            // Everybody, by the number that is the same in every language of Windows, and the rights to create files and folders.
            let change: &[&str] = if is_refused { &["/deny", "*S-1-1-0:(WD,AD)"] } else { &["/remove:d", "*S-1-1-0"] };
            run(Command::new("icacls").arg(&folder).args(change));
        } else {
            run(Command::new("chmod").arg(if is_refused { "555" } else { "755" }).arg(&folder));
        }
        let attempt = folder.join("attempt");
        let is_created = fs::write(&attempt, "").is_ok();
        if is_created {
            done(fs::remove_file(&attempt));
        }
        !is_created
    }

    /// Writes `contents` to the file `relative`, whose folders are created, and returns its path.
    pub fn write(&self, relative: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(relative);
        if let Some(folder) = path.parent() {
            done(fs::create_dir_all(folder));
        }
        done(fs::write(&path, contents));
        path
    }

    /// Adds the project `name`, in a folder of its own, that holds `files`. The project file is written; the files are not.
    pub fn add_project(&mut self, name: &str, files: &[&str]) {
        self.add_project_file(name, "csproj", files);
    }

    /// Adds the container project `name` (SETREE-046) as [`Self::add_project`] adds another one.
    pub fn add_container_project(&mut self, name: &str, files: &[&str]) {
        self.add_project_file(name, "dcproj", files);
    }

    /// Adds the project `name`, whose file ends with `extension`.
    fn add_project_file(&mut self, name: &str, extension: &str, files: &[&str]) {
        let project_path = self.write(&format!("{SOLUTION_FOLDER}/{name}/{name}.{extension}"), "<Project />");
        self.elements.push(format!("<Project Path=\"{name}/{name}.{extension}\" />"));
        self.projects.push((project_path, files.iter().map(|file| self.path(file)).collect()));
    }

    /// Adds the file `relative`, which is inside the solution's folder, to a solution folder. The file is not written.
    pub fn add_solution_item(&mut self, relative: &str) {
        let path = relative.trim_start_matches(SOLUTION_FOLDER).trim_start_matches('/');
        self.elements.push(format!("<Folder Name=\"/items{}/\"><File Path=\"{path}\" /></Folder>", self.elements.len()));
    }

    /// Creates a folder in `parent` that the system hides and returns its path, as [`Self::write`] takes it.
    pub fn add_hidden_folder(&self, parent: &str) -> String {
        let relative = format!("{parent}/{}", if cfg!(windows) { "hidden" } else { ".hidden" });
        let path = self.path(&relative);
        done(fs::create_dir_all(&path));
        if cfg!(windows) {
            run(Command::new("attrib").arg("+h").arg(&path));
        }
        relative
    }

    /// Makes the folder `relative` a link to the folder `target`.
    pub fn link_folder(&self, relative: &str, target: &str) {
        let (link, target) = (self.path(relative), self.path(target));
        if cfg!(windows) {
            // A junction, unlike a symbolic link, needs no special rights.
            run(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target));
        } else {
            run(Command::new("ln").arg("-s").arg(target).arg(link));
        }
    }

    /// Makes the file `relative` a link to the file `target`, which need not exist, and returns whether that was possible. Windows lets only some accounts.
    pub fn link_file(&self, relative: &str, target: &str) -> bool {
        link_file(&self.path(target), &self.path(relative)).is_ok()
    }

    /// Writes `contents` to a file in the folder `relative` whose name is not valid text, and returns its path, or `None` where the file system has no such
    /// names.
    pub fn write_with_invalid_name(&self, relative: &str, contents: &str) -> Option<PathBuf> {
        let folder = self.path(relative);
        done(fs::create_dir_all(&folder));
        let mut program = if cfg!(windows) {
            let script = "[IO.File]::WriteAllText($env:RUSTIDE_TEST_FOLDER + '\\odd' + [char]0xD800 + '.txt', $env:RUSTIDE_TEST_CONTENTS)";
            let mut shell = Command::new("powershell");
            shell.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            shell
        } else {
            let mut shell = Command::new("sh");
            shell.args(["-c", "printf %s \"$RUSTIDE_TEST_CONTENTS\" > \"$RUSTIDE_TEST_FOLDER/$(printf 'odd\\377').txt\""]);
            shell
        };
        done(program.env("RUSTIDE_TEST_FOLDER", &folder).env("RUSTIDE_TEST_CONTENTS", contents).stdout(Stdio::null()).stderr(Stdio::null()).status());
        done(fs::read_dir(folder)).filter_map(Result::ok).map(|entry| entry.path()).find(|path| path.file_name().is_some_and(|name| name.to_str().is_none()))
    }

    /// Writes the solution file and returns a load that reports the solution and all its projects. Each call returns a load of its own.
    pub fn load(&self) -> SolutionLoad {
        let text = format!("<Solution>{}</Solution>", self.elements.concat());
        let path = self.write(&format!("{SOLUTION_FOLDER}/{SOLUTION_NAME}"), &text);
        let solution = done(SolutionFile::parse(&path, &text).map_err(io::Error::other));
        let (sender, events) = async_channel::unbounded();
        let evaluated = self.projects.iter().map(|(project_path, files)| {
            let file_references: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
            let assembly_name = project_path.file_stem().map(|name| name.to_string_lossy().into_owned());
            let project = EvaluatedProject { assembly_name, ..project_of(&file_references) };
            let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(project) };
            SolutionLoadEvent::ProjectEvaluated { project_path: project_path.clone(), outcome }
        });
        for event in [SolutionLoadEvent::SolutionRead(solution)].into_iter().chain(evaluated).chain([SolutionLoadEvent::Finished]) {
            done(sender.try_send(event).map_err(|_| io::Error::other("the load is closed")));
        }
        SolutionLoad::with_events(events)
    }
}

impl Default for SolutionOnDisk {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes `link` lead to the file `file`.
#[cfg(windows)]
fn link_file(file: &Path, link: &Path) -> io::Result<()> {
    use std::os::windows::fs::symlink_file;

    symlink_file(file, link)
}

/// Makes `link` lead to the file `file`.
#[cfg(unix)]
fn link_file(file: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(file, link)
}

/// Returns the content of the file at `path`, or a word that says that another handle has locked it.
fn content_of(path: &Path) -> Vec<u8> {
    /// What Windows answers whoever reads a part of a file that another handle has locked (`ERROR_LOCK_VIOLATION`).
    const LOCKED: i32 = 33;
    match fs::read(path) {
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(LOCKED) => b"locked".to_vec(),
        read => done(read),
    }
}

/// Runs `program` to its end.
fn run(program: &mut Command) {
    let status = done(program.current_dir(env::temp_dir()).stdout(Stdio::null()).stderr(Stdio::null()).status());
    done(status.success().then_some(()).ok_or_else(|| io::Error::other(format!("{program:?} ended with {status}"))));
}

/// Returns what `result` holds.
#[expect(clippy::expect_used, reason = "a fixture that cannot prepare the disk must fail the test that asked for it")]
fn done<T>(result: io::Result<T>) -> T {
    result.expect("the disk can be prepared for the test")
}
