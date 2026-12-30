//! The [`RunFolder`] type, and putting back what earlier runs left ([`recover_runs`]).

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{TestCollector, TestCollectorSetting};
use rustide_platform::HeldFolder;

use crate::kept_files::{PutBack, has_list, is_link, is_number, kept_folders, put_back_kept_files};

/// The name by which the test platform knows the collector.
pub(crate) const COLLECTOR_NAME: &str = "XPlat Code Coverage";

/// The type of the collector's part inside the test program.
const IN_PROCESS_TYPE: &str = "Coverlet.Collector.DataCollection.CoverletInProcDataCollector";

/// The collector's assembly in its folder, for tests of .NET and for those of the .NET Framework.
const ASSEMBLIES: [&str; 2] = ["net8.0/coverlet.collector.dll", "netstandard2.0/coverlet.collector.dll"];

/// The folder of a run that takes the results.
const RESULTS: &str = "files";

/// The folder of a run that takes the originals of what the collector changes.
const ORIGINALS: &str = "kept";

/// The name of the file with all results, for other tools.
pub(crate) const RESULTS_FILE: &str = "coverage.cobertura.xml";

/// The name of the file with the risk hotspots.
pub(crate) const HOTSPOTS_FILE: &str = "risk-hotspots.xml";

/// The folder of one run of tests. While this lives, no other Rustide touches it.
#[derive(Debug)]
pub(crate) struct RunFolder {
    /// The folder.
    held: HeldFolder,
}

impl RunFolder {
    /// Creates the folder of a new run in `runs_folder`.
    ///
    /// # Errors
    ///
    /// Returns a sentence that says why there can be none.
    pub(crate) fn create(runs_folder: &Path) -> Result<Self, String> {
        let created = HeldFolder::create_in(runs_folder);
        created.map(|held| Self { held }).map_err(|error| format!("The folder for the results cannot be created: {error}"))
    }

    /// Returns the folder that takes the results.
    pub(crate) fn results(&self) -> PathBuf {
        self.held.path().join(RESULTS)
    }

    /// Returns the collector in `collector_folder`, set up to measure `assemblies` and to leave its results here.
    ///
    /// # Errors
    ///
    /// Returns a sentence that says why nothing can be measured.
    pub(crate) fn collector(&self, collector_folder: Option<&Path>, assemblies: &[String]) -> Result<TestCollector, String> {
        if assemblies.is_empty() {
            return Err("No project of the solution says which assembly it builds.".to_owned());
        }
        let [assembly, framework_assembly] = ASSEMBLIES.map(|name| collector_folder.map(|folder| folder.join(name)).filter(|path| path.is_file()));
        let assembly = assembly.ok_or_else(|| "The collector that comes with Rustide is missing.".to_owned())?;
        let included = assemblies.iter().map(|name| format!("[{name}]*")).collect::<Vec<String>>().join(",");
        let setting = |name: &str, value: String| TestCollectorSetting { name: name.to_owned(), value };
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        Ok(TestCollector {
            name: COLLECTOR_NAME.to_owned(),
            in_process_type_name: IN_PROCESS_TYPE.to_owned(),
            assembly_path: text(assembly),
            dotnet_framework_assembly_path: framework_assembly.map(text),
            settings: vec![
                setting("Format", "json".to_owned()),
                setting("Include", included),
                setting("IncludeTestAssembly", "true".to_owned()),
                // The collector itself leaves out what has the attribute ExcludeFromCodeCoverage.
                setting("ExcludeByAttribute", "GeneratedCodeAttribute".to_owned()),
            ],
            files_folder: text(self.results()),
            kept_folder: text(self.held.path().join(ORIGINALS)),
            kept_assembly_names: assemblies.to_vec(),
        })
    }

    /// Puts back what the run has changed and nobody has put back yet. No process of the run may live any more.
    pub(crate) fn put_back(&self) -> PutBack {
        put_back_kept_files(&self.held.path().join(ORIGINALS))
    }

    /// Deletes what Rustide wrote into the folder, and then the folder. It stays while there is something to put back, and when somebody else has put something
    /// into it, which is never deleted (COVERAGE-081).
    pub(crate) fn delete(self) {
        let (results, originals) = (self.results(), self.held.path().join(ORIGINALS));
        let lock_path = self.held.path().join(HeldFolder::LOCK_FILE_NAME);
        let emptied = delete_results(&results).and_then(|()| remove_if_empty(&results)).and_then(|()| remove_if_empty(&originals));
        match emptied.and_then(|()| self.held.remove()) {
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                // The file only says that the folder is in use, which it is not any more.
                if let Err(lock_error) = fs::remove_file(lock_path) {
                    tracing::debug!(%lock_error, "the file that says that a folder is in use cannot be deleted");
                }
            }
            Err(error) => tracing::warn!(%error, "the folder of a run of tests cannot be deleted yet"),
            Ok(()) => {}
        }
    }
}

/// Puts back what earlier runs in `runs_folder` have changed and did not come to put back, because the computer or Rustide stopped (COVERAGE-011), and deletes
/// their folders. The folder of a run that goes on in another Rustide is left alone, and so is every folder that is not one of a run (COVERAGE-081). This works
/// on the disk, so it belongs on a background thread, and no build of the solution may run.
pub(crate) fn recover_runs(runs_folder: &Path) -> PutBack {
    let mut outcome = PutBack::default();
    if is_link(runs_folder) {
        return outcome;
    }
    let entries = match fs::read_dir(runs_folder) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                outcome.failures.push(format!("The folder with earlier runs cannot be read: {error}"));
            }
            return outcome;
        }
    };
    for entry in entries.filter_map(Result::ok).filter(|entry| is_of_run(&entry.path())) {
        match HeldFolder::take(&entry.path()) {
            Ok(Some(held)) => {
                let run = RunFolder { held };
                outcome.add(run.put_back());
                run.delete();
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "nobody can tell whether the folder of an earlier run is in use"),
        }
    }
    outcome
}

/// Returns whether the folder at `path` is one of a run: it has a name such as Rustide gives, the file that says who holds it, or a list of originals.
fn is_of_run(path: &Path) -> bool {
    if is_link(path) {
        return false;
    }
    let has_own_name = path
        .file_name()
        .map(OsStr::as_encoded_bytes)
        .is_some_and(|name| name.len() == 16 && name.iter().all(|character| character.is_ascii_digit() || matches!(character, b'a'..=b'f')));
    let originals = path.join(ORIGINALS);
    let has_originals = || !is_link(&originals) && kept_folders(&originals).is_ok_and(|folders| folders.iter().any(|folder| has_list(folder)));
    has_own_name || path.join(HeldFolder::LOCK_FILE_NAME).is_file() || has_originals()
}

/// Deletes the files in the folder `results` that Rustide or its language host wrote there.
///
/// # Errors
///
/// Returns the error of the operating system, but not that there is no such folder.
fn delete_results(results: &Path) -> io::Result<()> {
    if is_link(results) {
        return Ok(());
    }
    let entries = match fs::read_dir(results) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        #[expect(clippy::filetype_is_file, reason = "whatever is no ordinary file, such as a link, is none of ours and stays")]
        let is_ordinary = entry.file_type()?.is_file();
        if is_ordinary && is_result(&entry.file_name()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Returns whether a file called `name` is one that Rustide wrote, or one of a collector, before whose name the host writes the numbers of the test project and
/// of the file.
fn is_result(name: &OsStr) -> bool {
    let text = name.to_string_lossy();
    let mut parts = text.splitn(3, '-');
    let has_numbers = [parts.next(), parts.next()].into_iter().all(|part| part.is_some_and(|number| is_number(OsStr::new(number))));
    text == RESULTS_FILE || text == HOTSPOTS_FILE || (has_numbers && parts.next().is_some())
}

/// Deletes the folder at `path` if there is one and nothing is in it. A link stays, since Rustide makes none.
///
/// # Errors
///
/// Returns the error of the operating system.
fn remove_if_empty(path: &Path) -> io::Result<()> {
    if is_link(path) {
        return Ok(());
    }
    match fs::remove_dir(path) {
        Err(error) if !matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty) => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/run_folder.rs"]
mod tests;
