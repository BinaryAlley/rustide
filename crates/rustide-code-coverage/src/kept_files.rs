//! Putting back what a collector changed in the build output, when the language host did not come to it (COVERAGE-011).
//!
//! The host keeps the originals of a test project in a folder with the list `kept.json` ([`rustide_host_protocol::TestCollector::kept_folder`]). A folder that
//! is still there when the host has ended says what is to be put back. The list is read as what somebody else could have written (COVERAGE-015).

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{self, File, FileTimes},
    io::{self, Read},
    path::{Path, PathBuf},
    process,
};

use serde::Deserialize;

/// The name of the list.
const LIST_NAME: &str = "kept.json";

/// The most bytes of a list that is read.
const MAXIMUM_LIST_SIZE: u64 = 16 * 1024 * 1024;

/// The most bytes of an assembly or of its symbols that are looked at.
const MAXIMUM_FILE_SIZE: u64 = 1024 * 1024 * 1024;

/// What every assembly has in it that the collector has changed: the beginning of the name of the type that counts.
const MARK_OF_COLLECTOR: &[u8] = b"Coverlet.Core.Instrumentation.Tracker";

/// The list of what is kept in a folder.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeptList {
    /// The files.
    files: Vec<KeptFile>,
}

/// A file of which the original is kept.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeptFile {
    /// Where it belongs.
    path: PathBuf,
    /// The name of its original in the folder.
    copy: String,
}

/// An assembly and its symbols, which belong together. Each has the place where it belongs and that of its original.
#[derive(Default)]
struct KeptAssembly {
    /// The assembly.
    assembly: Option<(PathBuf, PathBuf)>,
    /// Its symbols.
    symbols: Option<(PathBuf, PathBuf)>,
}

/// What came of putting files back.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PutBack {
    /// The files that are as they were again.
    pub(crate) restored: Vec<PathBuf>,
    /// Sentences that say what could not be put back, and why.
    pub(crate) failures: Vec<String>,
}

/// Puts back what the folders in `kept_folder` say, and deletes each folder that is done. A folder of which something fails stays for the next time. An
/// assembly that was built again since is left alone. This reads and writes the disk, so it belongs on a background thread, and no build may run.
pub(crate) fn put_back_kept_files(kept_folder: &Path) -> PutBack {
    let mut outcome = PutBack::default();
    let folders = match fs::read_dir(kept_folder) {
        Ok(entries) => entries.filter_map(Result::ok).filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).map(|entry| entry.path()),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                outcome.failures.push(format!("What was kept cannot be read: {error}"));
            }
            return outcome;
        }
    };
    for folder in folders {
        let failure_count = outcome.failures.len();
        match kept_assemblies(&folder) {
            Ok(assemblies) => assemblies.iter().for_each(|kept| put_back_assembly(kept, &mut outcome)),
            Err(reason) => outcome.failures.push(reason),
        }
        if outcome.failures.len() == failure_count
            && let Err(error) = fs::remove_dir_all(&folder)
        {
            tracing::warn!(%error, "a folder with originals that are not needed any more cannot be deleted");
        }
    }
    outcome
}

/// Returns the assemblies that the list in `folder` names. Without a list nothing was changed yet, since it is written first.
///
/// # Errors
///
/// Returns a sentence that says why the list cannot be used.
fn kept_assemblies(folder: &Path) -> Result<Vec<KeptAssembly>, String> {
    let list_path = folder.join(LIST_NAME);
    let text = match read_whole(&list_path, MAXIMUM_LIST_SIZE) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("The list of what is to be put back cannot be read: {error}")),
    };
    let list: KeptList = serde_json::from_slice(&text).map_err(|error| format!("The list of what is to be put back is damaged: {error}"))?;
    let mut assemblies: BTreeMap<PathBuf, KeptAssembly> = BTreeMap::new();
    for KeptFile { path, copy } in list.files {
        let is_name = Path::new(&copy).file_name() == Some(OsStr::new(&copy)) && !copy.contains(['/', '\\', ':']);
        if !path.is_absolute() || !is_name {
            return Err("The list of what is to be put back names a place that it cannot name.".to_owned());
        }
        let extension = path.extension().map(OsStr::to_ascii_lowercase);
        let kept = Some((path.clone(), folder.join(&copy)));
        match extension.as_deref().and_then(OsStr::to_str) {
            Some("dll" | "exe") => {
                // A program can have the name of its assembly, so each has its own entry.
                let key = if assemblies.get(&path.with_extension("")).is_some_and(|known| known.assembly.is_some()) { path } else { path.with_extension("") };
                assemblies.entry(key).or_default().assembly = kept;
            }
            Some("pdb") => assemblies.entry(path.with_extension("")).or_default().symbols = kept,
            Some(_) | None => return Err("The list of what is to be put back names a file that is no assembly.".to_owned()),
        }
    }
    Ok(assemblies.into_values().collect())
}

/// Puts `kept` back when the collector has changed it, and notes in `outcome` what came of it.
fn put_back_assembly(kept: &KeptAssembly, outcome: &mut PutBack) {
    let mut put_back = |(path, copy): &(PathBuf, PathBuf)| match replace_file(path, copy) {
        Ok(()) => outcome.restored.push(path.clone()),
        Err(error) => outcome.failures.push(format!("{} could not be put back: {error}", path.display())),
    };
    let Some(assembly) = &kept.assembly else { return };
    let read = read_whole(&assembly.0, MAXIMUM_FILE_SIZE).and_then(|now| Ok((now, read_whole(&assembly.1, MAXIMUM_FILE_SIZE)?)));
    let (now, original) = match read {
        Ok(read) => read,
        // Somebody has cleaned the build output: the next build makes the file again.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            outcome.failures.push(format!("{} could not be looked at: {error}", assembly.0.display()));
            return;
        }
    };
    if has_mark(&original) {
        return;
    }
    let is_original = now == original;
    if !is_original && (has_mark(&now) || !is_whole_assembly(&now)) {
        put_back(assembly);
    } else if !is_original {
        return;
    }
    if let Some(symbols) = &kept.symbols {
        let is_changed = read_whole(&symbols.0, MAXIMUM_FILE_SIZE).ok() != read_whole(&symbols.1, MAXIMUM_FILE_SIZE).ok();
        if is_changed {
            put_back(symbols);
        }
    }
}

/// Reads the file at `path`, which is a file itself and no link, when it has at most `maximum` bytes.
///
/// # Errors
///
/// Returns the error of the operating system, or one that says that the file is too large or none.
fn read_whole(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.len() > maximum {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "this is no file, or it is too large"));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(maximum).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Puts the file at `copy` in the place of the one at `path`, with its time, so that a build does not take it for a new one. Whoever reads it meanwhile finds
/// the old or the new one, and never a part.
///
/// # Errors
///
/// Returns the error of the operating system, after which the file is as it was.
fn replace_file(path: &Path, copy: &Path) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = path.with_file_name(format!("{name}.{}.put-back", process::id()));
    let written = write_copy(copy, &beside).and_then(|()| fs::rename(&beside, path));
    if written.is_err()
        && let Err(error) = fs::remove_file(&beside)
    {
        tracing::debug!(%error, "there is no copy to delete");
    }
    written
}

/// Writes the file at `copy` to `beside`, with its time.
///
/// # Errors
///
/// Returns the error of the operating system.
fn write_copy(copy: &Path, beside: &Path) -> io::Result<()> {
    fs::copy(copy, beside)?;
    let modified = fs::metadata(copy)?.modified()?;
    let written = File::options().write(true).open(beside)?;
    written.set_times(FileTimes::new().set_modified(modified))?;
    written.sync_all()
}

/// Returns whether the collector has changed the assembly `bytes`.
fn has_mark(bytes: &[u8]) -> bool {
    bytes.windows(MARK_OF_COLLECTOR.len()).any(|part| part == MARK_OF_COLLECTOR)
}

/// Returns whether `bytes` are a whole assembly, and not the beginning of one that was being written. An assembly begins with `MZ`, says at byte 60 where its
/// header is, and has a table in it that says where each section ends.
fn is_whole_assembly(bytes: &[u8]) -> bool {
    let number = |at: usize, length: usize| -> Option<usize> {
        let part = bytes.get(at..at.checked_add(length)?)?;
        Some(part.iter().rev().fold(0_usize, |value, byte| (value << 8) | usize::from(*byte)))
    };
    let end = || -> Option<usize> {
        let header = number(60, 4)?;
        if bytes.get(header..header.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let section_count = number(header.checked_add(6)?, 2)?;
        let table = header.checked_add(24)?.checked_add(number(header.checked_add(20)?, 2)?)?;
        let ends = (0..section_count).map(|section| {
            let row = table.checked_add(section.checked_mul(40)?)?;
            number(row.checked_add(16)?, 4)?.checked_add(number(row.checked_add(20)?, 4)?)
        });
        ends.collect::<Option<Vec<usize>>>()?.into_iter().max()
    };
    bytes.starts_with(b"MZ") && end().is_some_and(|last| last <= bytes.len())
}

#[cfg(test)]
#[path = "../tests/unit/kept_files.rs"]
mod tests;
