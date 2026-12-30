//! The [`RunFolder`] type, and putting back what earlier runs left ([`recover_runs`]).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{TestCollector, TestCollectorSetting};
use rustide_platform::HeldFolder;

use crate::kept_files::{PutBack, put_back_kept_files};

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

    /// Deletes the folder with the results in it, unless there is still something to put back.
    pub(crate) fn delete(self) {
        let emptied = delete_if_there(&self.results()).and_then(|()| match fs::remove_dir(self.held.path().join(ORIGINALS)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            Ok(()) | Err(_) => Ok(()),
        });
        if let Err(error) = emptied.and_then(|()| self.held.remove()) {
            tracing::warn!(%error, "the folder of a run of tests cannot be deleted yet");
        }
    }
}

/// Puts back what earlier runs in `runs_folder` have changed and did not come to put back, because the computer or Rustide stopped (COVERAGE-011), and deletes
/// their folders. The folder of a run that goes on in another Rustide is left alone. This works on the disk, so it belongs on a background thread, and no build
/// of the solution may run.
pub(crate) fn recover_runs(runs_folder: &Path) -> PutBack {
    let mut outcome = PutBack::default();
    let entries = match fs::read_dir(runs_folder) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                outcome.failures.push(format!("The folder with earlier runs cannot be read: {error}"));
            }
            return outcome;
        }
    };
    for entry in entries.filter_map(Result::ok) {
        match HeldFolder::take(&entry.path()) {
            Ok(Some(held)) => {
                let run = RunFolder { held };
                let PutBack { restored, failures } = run.put_back();
                outcome.restored.extend(restored);
                outcome.failures.extend(failures);
                run.delete();
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "nobody can tell whether the folder of an earlier run is in use"),
        }
    }
    outcome
}

/// Deletes the folder at `path` with everything in it, if there is one.
///
/// # Errors
///
/// Returns the error of the operating system.
fn delete_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/run_folder.rs"]
mod tests;
