//! The [`SolutionOnDisk`] type.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use rustide_host_protocol::ProjectEvaluationOutcome;
use tempfile::TempDir;

use crate::{SolutionFile, SolutionLoad, SolutionLoadEvent, fixtures::fake_host_program::project_of};

/// The folder of the solution, inside the temporary folder.
const SOLUTION_FOLDER: &str = "Shop";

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
        let project_path = self.write(&format!("{SOLUTION_FOLDER}/{name}/{name}.csproj"), "<Project />");
        self.elements.push(format!("<Project Path=\"{name}/{name}.csproj\" />"));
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
        let path = self.write(&format!("{SOLUTION_FOLDER}/Shop.slnx"), &text);
        let solution = done(SolutionFile::parse(&path, &text).map_err(io::Error::other));
        let (sender, events) = async_channel::unbounded();
        let evaluated = self.projects.iter().map(|(project_path, files)| {
            let file_references: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
            let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&file_references)) };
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
