//! The [`CrashShell`] type.

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, SolutionState, StateRegistry, WindowLayout};
use rustide_workspace::{CopiedDocument, RecoveryStore, fixtures::SolutionOnDisk};
use serde_json::Value;
use tempfile::TempDir;

use crate::workbench::git_that_reads_nothing;

/// The desktop app as it starts for a person, with folders of its own for the settings and for what belongs to this computer.
pub(crate) struct CrashShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// Its services.
    pub(crate) workbench: Workbench,
    /// The folder of the settings.
    _settings: TempDir,
}

impl CrashShell {
    /// Starts the desktop app without a solution. Copies of unsaved changes are kept below the folder of the key of `files`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    pub(crate) fn start(files: &SolutionOnDisk) -> Result<Self, Box<dyn Error>> {
        Self::start_with(files, None)
    }

    /// Starts the desktop app as [`Self::start`] does, with the solution at `solution` when there is one, as its command line names it.
    ///
    /// # Errors
    ///
    /// Returns why it could not be started.
    pub(crate) fn start_with(files: &SolutionOnDisk, solution: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let settings = tempfile::tempdir()?;
        let context = TestAppContext::single();
        let workbench = context.update(|app| {
            SettingsRegistry::start(app, Some(settings.path().to_path_buf()));
            WindowLayout::start(app, Some(settings.path().to_path_buf()));
            SolutionState::start(app, Some(files.key_folder()));
            let bounds = main_window_bounds(app, false);
            start_desktop(app, solution, &settings.path().join("endpoint.json"), bounds, git_that_reads_nothing())
        })?;
        context.run_until_parked();
        Ok(Self { context, workbench, _settings: settings })
    }

    /// Runs the command `id` with `arguments`, as a person, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, arguments: &[(&'static str, &str)]) -> CommandOutcome {
        let all = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &all, app));
        self.context.run_until_parked();
        outcome
    }

    /// Opens the file at `path` and types `text` at its start.
    pub(crate) fn open_and_type(&self, path: &Path, text: &str) {
        self.run("file.open-file", &[("path", &path.to_string_lossy())]);
        self.run("editor.insert-text", &[("text", text)]);
    }

    /// Returns the registered state `name`.
    pub(crate) fn state(&self, name: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
    }

    /// Lets `seconds` pass, one after the other.
    pub(crate) fn pass(&self, seconds: u64) {
        for _ in 0..seconds {
            self.context.executor().advance_clock(Duration::from_secs(1));
            self.context.run_until_parked();
        }
    }
}

/// Returns what the next Rustide would find if everything that runs with the folders of `files` crashed now: each document with the text of its copy, ordered
/// by name. Nothing is changed by that.
///
/// # Errors
///
/// Returns why the copies could not be read.
pub(crate) fn after_a_crash(files: &SolutionOnDisk) -> Result<Vec<(CopiedDocument, String)>, Box<dyn Error>> {
    let elsewhere = tempfile::tempdir()?;
    let store = RecoveryStore::new(elsewhere.path());
    let kept = RecoveryStore::new(&files.key_folder()).folder().to_path_buf();
    if !kept.exists() {
        return Ok(Vec::new());
    }
    for folder in fs::read_dir(kept)? {
        let folder = folder?;
        let copied = store.folder().join(folder.file_name());
        copy_files(&folder.path(), &copied)?;
    }
    let left = store.find_left()?;
    let mut found = Vec::new();
    for copy in left.copies() {
        let document = copy.document().cloned().ok_or("a copy is damaged")?;
        found.push((document, left.text(copy.id())?));
    }
    found.sort_by(|(one, _), (other, _)| one.name.cmp(&other.name));
    Ok(found)
}

/// Copies the files in the folder `from` into the new folder `to`. A file that cannot be read is the one that is locked, and what is in it means nothing.
///
/// # Errors
///
/// Returns the error of the operating system.
fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        fs::write(to.join(entry.file_name()), fs::read(entry.path()).unwrap_or_default())?;
    }
    Ok(())
}
