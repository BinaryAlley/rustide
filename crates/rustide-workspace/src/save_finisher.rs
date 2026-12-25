//! The [`SaveFinisher`] type.

use std::{
    cmp::Reverse,
    fs, io, mem,
    path::{Path, PathBuf},
    thread,
};

use async_channel::Sender;
use rustide_platform::{SaveRecovery, UnfinishedSave, is_same_path, is_temporary_file};

use crate::{RecoveredSave, SolutionLoadEvent, SolutionSaves, recovered_save::FURTHER_LOOKS};

/// Folders that are not looked through, in lower case: they hold no work of the user, and often many files. No save goes into the first two (FILECMD-044).
const FOLDERS_OF_TOOLS: [&str; 5] = [".git", ".rt", "bin", "node_modules", "obj"];

/// Finishes the saves in a solution that were cut off, and reports what became of each (FILECMD-042).
#[derive(Debug)]
pub(crate) struct SaveFinisher<'load> {
    /// Where that is reported.
    events: &'load Sender<SolutionLoadEvent>,
    /// The saves that were still running when they were looked at last.
    running: Vec<UnfinishedSave>,
    /// The temporary files that stay although what became of them was reported. Their folder can be looked into again.
    reported: Vec<PathBuf>,
}

impl<'load> SaveFinisher<'load> {
    /// Creates a finisher that has found nothing yet and reports to `events`.
    pub(crate) const fn new(events: &'load Sender<SolutionLoadEvent>) -> Self {
        Self { events, running: Vec::new(), reported: Vec::new() }
    }

    /// Finishes the saves in the folder for them of the solution at `solution_path`, and those that are directly beside the solution file. When somebody is
    /// just saving the solution file, this waits for that.
    pub(crate) fn finish_before_reading(&mut self, solution_path: &Path) {
        if let Some(folder) = SolutionSaves::new(solution_path).folder() {
            // Both can have one of the solution file, and the newest goes first.
            self.finish([(UnfinishedSave::in_saves_folder(folder), folder.path()), (UnfinishedSave::in_folder(folder.root()), folder.root())]);
        }
        self.wait_for(solution_path);
    }

    /// Finishes the saves of those of `project_paths` that are missing, so that no project is reported as missing while its text is there. When somebody is
    /// just saving one, this waits for that.
    pub(crate) fn finish_missing(&mut self, project_paths: &[PathBuf]) {
        for path in project_paths.iter().filter(|path| !path.exists()) {
            self.finish([(UnfinishedSave::of_file(path), path.as_path())]);
            self.wait_for(path);
        }
    }

    /// Looks through `folders` and all that is below them for saves beside their files, finishes these, and reports in the end which of all the saves are still
    /// running. Links are not followed. This ends early when nobody listens any more.
    pub(crate) fn finish_the_rest(mut self, mut folders: Vec<PathBuf>) {
        while let Some(folder) = folders.pop() {
            if self.events.is_closed() {
                return;
            }
            match read_folder(&folder) {
                Ok(content) => {
                    folders.extend(content.folders);
                    if content.has_temporary_files {
                        self.finish_in(&folder);
                    }
                }
                Err(error) => tracing::debug!(%error, folder = %folder.display(), "a folder is not looked through for saves that were cut off"),
            }
        }
        self.wait_while(|finisher| !finisher.running.is_empty());
        let last_look = self.running.iter().map(RecoveredSave::of);
        for recovered in last_look.filter(|known| known.recovery != SaveRecovery::Gone) {
            self.send(recovered);
        }
    }

    /// Finishes the saves beside their files directly in `folder`.
    fn finish_in(&mut self, folder: &Path) {
        self.finish([(UnfinishedSave::in_folder(folder), folder)]);
    }

    /// Finishes the saves `found`, each with the place where they were looked for, except those that were found before: the newest of all first.
    fn finish<'place>(&mut self, found: impl IntoIterator<Item = (io::Result<Vec<UnfinishedSave>>, &'place Path)>) {
        let mut new_saves = Vec::new();
        for (saves, place) in found {
            match saves {
                Ok(some) => new_saves.extend(some),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => tracing::warn!(%error, place = %place.display(), "nobody can tell whether a save was cut off here"),
            }
        }
        let is_known =
            |path: &Path| self.running.iter().map(UnfinishedSave::temporary_path).chain(self.reported.iter().map(PathBuf::as_path)).any(|known| known == path);
        new_saves.retain(|save| !is_known(save.temporary_path()));
        new_saves.sort_by_key(|save| Reverse(save.modified()));
        self.try_each(new_saves);
    }

    /// Finishes each of `saves` that is not running any more, and reports it.
    fn try_each(&mut self, saves: Vec<UnfinishedSave>) {
        for save in saves {
            let recovered = RecoveredSave::of(&save);
            match recovered.recovery {
                SaveRecovery::StillRunning => self.running.push(save),
                // Somebody else has finished it.
                SaveRecovery::Gone => {}
                SaveRecovery::Finished => self.send(recovered),
                SaveRecovery::Incomplete | SaveRecovery::Changed(_) | SaveRecovery::Failed { .. } => {
                    self.reported.push(recovered.temporary_path.clone());
                    self.send(recovered);
                }
            }
        }
    }

    /// Waits until no save of the file at `path` is running any more, but not forever.
    fn wait_for(&mut self, path: &Path) {
        self.wait_while(|finisher| finisher.running.iter().any(|save| is_same_path(save.target(), path)));
    }

    /// Looks at the running saves again and again as long as `is_needed`, but not forever, and not when nobody listens any more.
    fn wait_while(&mut self, is_needed: impl Fn(&Self) -> bool) {
        let (count, pause) = FURTHER_LOOKS;
        for _ in 0..count {
            if !is_needed(self) || self.events.is_closed() {
                return;
            }
            thread::park_timeout(pause);
            let running = mem::take(&mut self.running);
            self.try_each(running);
        }
    }

    /// Reports `recovered`, unless nobody listens.
    fn send(&self, recovered: RecoveredSave) {
        let RecoveredSave { target, temporary_path, recovery } = recovered;
        if self.events.send_blocking(SolutionLoadEvent::SaveRecovered { target, temporary_path, recovery }).is_err() {
            tracing::debug!("nobody listens any more to what became of a save");
        }
    }
}

/// Returns whether there is a temporary file of a save of the solution file at `solution_path`, wherever [`SaveFinisher::finish_before_reading`] looks for one.
pub(crate) fn has_unfinished_save(solution_path: &Path) -> bool {
    let saves = SolutionSaves::new(solution_path);
    let found = saves.folder().map(|folder| [UnfinishedSave::in_saves_folder(folder), UnfinishedSave::in_folder(folder.root())]);
    found.into_iter().flatten().flatten().flatten().any(|save| is_same_path(save.target(), solution_path))
}

/// What matters in a folder that is looked through.
#[derive(Debug, Default)]
struct FolderContent {
    /// The folders in it that are to be looked through as well.
    folders: Vec<PathBuf>,
    /// Whether there are temporary files of saves.
    has_temporary_files: bool,
}

/// Reads what is in `folder`.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
fn read_folder(folder: &Path) -> io::Result<FolderContent> {
    let mut content = FolderContent::default();
    for listed in fs::read_dir(folder)? {
        let entry = listed?;
        let name = entry.file_name();
        if is_temporary_file(Path::new(&name)) {
            content.has_temporary_files = true;
        } else if entry.file_type()?.is_dir() && !name.to_str().is_some_and(is_folder_of_tools) {
            content.folders.push(entry.path());
        }
    }
    Ok(content)
}

/// Returns whether a folder with this name is not looked through.
fn is_folder_of_tools(name: &str) -> bool {
    FOLDERS_OF_TOOLS.iter().any(|known| name.eq_ignore_ascii_case(known))
}

#[cfg(test)]
#[path = "../tests/unit/save_finisher.rs"]
mod tests;
