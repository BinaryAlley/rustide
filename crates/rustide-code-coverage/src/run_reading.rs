//! Making the results of a run from what the collector left for each test project ([`read_run`]).

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    thread,
    time::SystemTime,
};

use rustide_host_protocol::TestsCollectedNotification;
use rustide_platform::{PathDestination, processor_count};

use crate::{
    collected_coverage::CollectedCoverage,
    coverage_results::{CoverageResults, FileFacts},
    coverage_scope::CoverageScope,
    results_file::read_results_file,
};

/// The most bytes of a source file whose lines are counted.
const MAXIMUM_SOURCE_SIZE: u64 = 64 * 1024 * 1024;

/// What came of reading the results of a run.
#[derive(Debug, Default)]
pub(crate) struct ReadRun {
    /// The results, or `None` when there are none.
    pub(crate) results: Option<CoverageResults>,
    /// Sentences about what gave nothing, for the output.
    pub(crate) problems: Vec<String>,
}

/// Reads what the collector left in `results_folder` for each of `collected`, adds it up, and leaves out what `scope` does not have. `tested_at` is when the
/// tested assemblies were built from the sources. This reads the disk, so it belongs on a background thread.
pub(crate) fn read_run(collected: &[TestsCollectedNotification], results_folder: &Path, scope: &CoverageScope, tested_at: SystemTime) -> ReadRun {
    let mut problems = Vec::new();
    let mut all = CollectedCoverage::default();
    let mut read_count = 0_usize;
    for left in collected {
        for path in left.file_paths.iter().map(PathBuf::from) {
            // The host says where the files are, and only its own folder is believed.
            let read = if path.parent() == Some(results_folder) {
                read_results_file(&path, &|source| scope.has_source(source)).and_then(|file| all.absorb(file))
            } else {
                Err("The results are in a folder that was not named for them.".to_owned())
            };
            match read {
                Ok(()) => read_count = read_count.saturating_add(1),
                Err(reason) => problems.push(format!("{} ({}): {reason}", left.project_path, left.target_framework)),
            }
        }
    }
    if read_count == 0 {
        return ReadRun { results: None, problems };
    }
    let facts = facts_of_all(all.files(), tested_at);
    ReadRun { results: Some(CoverageResults::new(all, facts)), problems }
}

/// Returns what the disk says of each of `paths`, in their order, with several of them read at the same time.
fn facts_of_all(paths: &[PathBuf], tested_at: SystemTime) -> Vec<FileFacts> {
    let share = paths.len().div_ceil(usize::try_from(processor_count().get()).unwrap_or(1)).max(1);
    thread::scope(|scope| {
        #[expect(clippy::needless_collect, reason = "all threads have to be started before the first one is waited for")]
        let readers: Vec<_> = paths
            .chunks(share)
            .map(|part| (part.len(), scope.spawn(move || part.iter().map(|path| facts_of(path, tested_at)).collect::<Vec<FileFacts>>())))
            .collect();
        // A path without a name leads nowhere, so no agent is told of the file.
        let unknown = FileFacts { line_count: None, is_changed: true, destination: PathDestination::by_name(Path::new("")) };
        readers.into_iter().flat_map(|(count, reader)| reader.join().unwrap_or_else(|_| vec![unknown.clone(); count])).collect()
    })
}

/// Returns what the disk says of the source file at `path`.
fn facts_of(path: &Path, tested_at: SystemTime) -> FileFacts {
    FileFacts { line_count: line_count(path).ok(), is_changed: is_changed_since(path, tested_at), destination: PathDestination::of(path) }
}

/// Returns whether the file at `path` was written after `tested_at`, or cannot be found any more (COVERAGE-041).
pub(crate) fn is_changed_since(path: &Path, tested_at: SystemTime) -> bool {
    fs::metadata(path).and_then(|metadata| metadata.modified()).map_or(true, |modified| modified > tested_at)
}

/// Returns how many lines the file at `path` has. The empty end after the last line break is no line.
///
/// # Errors
///
/// Returns the error of the operating system, or one that says that the file is too large.
fn line_count(path: &Path) -> io::Result<u32> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAXIMUM_SOURCE_SIZE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "this is no file, or it is too large"));
    }
    let mut reader = BufReader::new(file.take(MAXIMUM_SOURCE_SIZE));
    let (mut count, mut last) = (0_u32, b'\n');
    loop {
        let part = reader.fill_buf()?;
        let length = part.len();
        if length == 0 {
            break;
        }
        for byte in part {
            // A return ends a line as well, together with the line feed that may follow it.
            if last == b'\r' || *byte == b'\n' {
                count = count.saturating_add(1);
            }
            last = *byte;
        }
        reader.consume(length);
    }
    Ok(if last == b'\n' { count } else { count.saturating_add(1) })
}

#[cfg(test)]
#[path = "../tests/unit/run_reading.rs"]
mod tests;
