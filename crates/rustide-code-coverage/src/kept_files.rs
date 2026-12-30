//! Putting back what a collector changed in the build output, when the language host did not come to it (COVERAGE-011).
//!
//! The host keeps the originals of a test project in a folder with the list `kept.json` ([`rustide_host_protocol::TestCollector::kept_folder`]). A folder that
//! is still there when the host has ended says what is to be put back. The list is read as what somebody else could have written (COVERAGE-015): a file that is
//! not known to be the changed one of an original is left alone and named, since a wrong file in its place would be worse than a changed one.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{self, File, FileTimes},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    process,
};

use serde::Deserialize;

use crate::assembly_image::AssemblyImage;

/// The name of the list.
const LIST_NAME: &str = "kept.json";

/// The name that the list has while the host writes it.
const UNFINISHED_LIST_NAME: &str = "kept.json.new";

/// The most bytes of a list that is read (COVERAGE-015).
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
    /// Sentences about files that were left as they are for good, since no collector has changed them as they are now.
    pub(crate) left_alone: Vec<String>,
    /// Sentences that say what could not be put back, and why. It is tried again the next time.
    pub(crate) failures: Vec<String>,
    /// Whether one of the failures is about a file that is known to be changed still, so that nothing may be measured on top of it.
    pub(crate) has_changed_files: bool,
}

/// What is to be done about an assembly.
enum Judgment {
    /// It is as it was.
    Nothing,
    /// The collector has changed it, and its original is good.
    PutBack,
    /// No collector has changed it as it is now, for this reason.
    LeaveAlone(&'static str),
    /// It is changed or may be, and cannot be put back for this reason.
    Fail(String),
}

impl PutBack {
    /// Adds what came of putting back other files.
    pub(crate) fn add(&mut self, other: Self) {
        self.restored.extend(other.restored);
        self.left_alone.extend(other.left_alone);
        self.failures.extend(other.failures);
        self.has_changed_files |= other.has_changed_files;
    }

    /// Notes that the file at `path`, which is changed or may be, could not be put back because of `reason`.
    fn fail(&mut self, path: &Path, reason: &str) {
        self.failures.push(format!("{} stays as a run of tests has left it: {reason} Build it again.", path.display()));
        self.has_changed_files = true;
    }
}

/// Puts back what the folders in `kept_folder` say, and deletes what the host wrote into each folder that is done. A folder of which something fails stays for
/// the next time. An assembly that was built again since is left alone. This reads and writes the disk, so it belongs on a background thread, and no build may
/// run.
pub(crate) fn put_back_kept_files(kept_folder: &Path) -> PutBack {
    let mut outcome = PutBack::default();
    if is_link(kept_folder) {
        outcome.left_alone.push(format!("{} is a link, so nothing that it leads to is put back.", kept_folder.display()));
        return outcome;
    }
    let folders = match kept_folders(kept_folder) {
        Ok(folders) => folders,
        Err(error) => {
            outcome.failures.push(format!("What was kept cannot be read: {error}"));
            return outcome;
        }
    };
    for folder in folders {
        let failure_count = outcome.failures.len();
        match kept_assemblies(&folder) {
            Ok(assemblies) => {
                let output = common_folder(&assemblies);
                for kept in &assemblies {
                    put_back_assembly(kept, &output, &mut outcome);
                }
            }
            Err(reason) => outcome.failures.push(reason),
        }
        if outcome.failures.len() == failure_count
            && let Err(error) = delete_kept(&folder)
        {
            tracing::warn!(%error, "a folder with originals that are not needed any more cannot be deleted");
        }
    }
    outcome
}

/// Returns the folders in `kept_folder` that the host made, which have numbers for names. Links are none.
///
/// # Errors
///
/// Returns the error of the operating system, but not that there is no such folder.
pub(crate) fn kept_folders(kept_folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(kept_folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let is_own = |entry: &fs::DirEntry| is_number(&entry.file_name()) && entry.file_type().is_ok_and(|kind| kind.is_dir());
    Ok(entries.filter_map(Result::ok).filter(is_own).map(|entry| entry.path()).collect())
}

/// Returns whether `folder` has a list of originals.
pub(crate) fn has_list(folder: &Path) -> bool {
    folder.join(LIST_NAME).is_file()
}

/// Returns whether `name` is a number, as the host calls what it makes.
pub(crate) fn is_number(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)
}

/// Returns whether there is a link at `path`.
pub(crate) fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink())
}

/// Deletes the originals and the list in `folder`, the list last, and then the folder unless something else is in it.
///
/// # Errors
///
/// Returns the error of the operating system.
fn delete_kept(folder: &Path) -> io::Result<()> {
    let is_original = |path: &Path| {
        path.file_stem().is_some_and(is_number)
            && path.extension().and_then(OsStr::to_str).is_some_and(|extension| is_program(extension) || is_symbols(extension))
    };
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        #[expect(clippy::filetype_is_file, reason = "whatever is no ordinary file, such as a link, is none of ours and stays")]
        let is_ordinary = entry.file_type()?.is_file();
        if is_ordinary && is_original(Path::new(&entry.file_name())) {
            fs::remove_file(entry.path())?;
        }
    }
    for name in [UNFINISHED_LIST_NAME, LIST_NAME] {
        let path = folder.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
            fs::remove_file(path)?;
        }
    }
    match fs::remove_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// Returns whether a file with `extension` can be an assembly.
fn is_program(extension: &str) -> bool {
    ["dll", "exe"].iter().any(|known| extension.eq_ignore_ascii_case(known))
}

/// Returns whether a file with `extension` can have the symbols of an assembly.
const fn is_symbols(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("pdb")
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
        Err(error) => return Err(format!("The list of what is to be put back cannot be read: {error}. It is {}.", list_path.display())),
    };
    let list: KeptList =
        serde_json::from_slice(&text).map_err(|error| format!("The list of what is to be put back is damaged: {error}. It is {}.", list_path.display()))?;
    let mut assemblies: BTreeMap<PathBuf, KeptAssembly> = BTreeMap::new();
    for KeptFile { path, copy } in list.files {
        let is_name = Path::new(&copy).file_name() == Some(OsStr::new(&copy)) && !copy.contains(['/', '\\', ':']);
        let goes_up = path.components().any(|part| matches!(part, Component::ParentDir));
        if !path.is_absolute() || goes_up || !is_name {
            return Err(format!("The list of what is to be put back names a place that it cannot name. It is {}.", list_path.display()));
        }
        let extension = path.extension().and_then(OsStr::to_str).unwrap_or_default().to_owned();
        let kept = Some((path.clone(), folder.join(&copy)));
        if is_program(&extension) {
            // A program can have the name of its assembly, so each has its own entry.
            let key = if assemblies.get(&path.with_extension("")).is_some_and(|known| known.assembly.is_some()) { path } else { path.with_extension("") };
            assemblies.entry(key).or_default().assembly = kept;
        } else if is_symbols(&extension) {
            assemblies.entry(path.with_extension("")).or_default().symbols = kept;
        } else {
            return Err(format!("The list of what is to be put back names a file that is no assembly. It is {}.", list_path.display()));
        }
    }
    Ok(assemblies.into_values().collect())
}

/// Returns the innermost folder that has all files of `assemblies` in it: that of the build output, since the host keeps what lies beside one built file.
fn common_folder(assemblies: &[KeptAssembly]) -> PathBuf {
    let files = assemblies.iter().flat_map(|kept| [&kept.assembly, &kept.symbols]).flatten();
    let mut folders = files.filter_map(|(path, _)| path.parent());
    let first = folders.next().map_or_default(Path::to_path_buf);
    folders.fold(first, |common, folder| {
        let shared = common.components().zip(folder.components()).take_while(|(one, other)| one == other);
        shared.map(|(part, _)| part).collect()
    })
}

/// Returns whether the file at `path`, a folder on the way to it from `output`, or `output` itself is a link.
fn is_behind_link(path: &Path, output: &Path) -> bool {
    is_link(output) || path.ancestors().take_while(|part| *part != output).any(is_link)
}

/// Puts `kept`, which belongs into the folder `output`, back when the collector has changed it, and notes in `outcome` what came of it.
fn put_back_assembly(kept: &KeptAssembly, output: &Path, outcome: &mut PutBack) {
    let Some((path, copy)) = &kept.assembly else {
        if let Some((symbols, _)) = &kept.symbols {
            outcome.left_alone.push(format!("{} stays as it is, because its assembly was not kept with it.", symbols.display()));
        }
        return;
    };
    match judge(path, copy, output) {
        Judgment::Nothing => {
            // The symbols go back before their assembly, so only somebody else can have changed them alone.
            if let Some((symbols, _)) = kept.symbols.as_ref().filter(|(symbols, original)| is_another_file(symbols, original)) {
                outcome.left_alone.push(format!("{} stays as it is, because its assembly is not changed.", symbols.display()));
            }
        }
        Judgment::LeaveAlone(reason) => outcome.left_alone.push(format!("{} stays as it is, because {reason}.", path.display())),
        Judgment::Fail(reason) => outcome.fail(path, &reason),
        Judgment::PutBack => {
            let symbols = kept.symbols.as_ref().filter(|(symbols, original)| is_another_file(symbols, original));
            // While the assembly is changed, the next try does both again.
            if let Some((symbols_path, original)) = symbols
                && let Err(reason) = replace_file(symbols_path, original, output)
            {
                outcome.fail(symbols_path, &reason);
                return;
            }
            match replace_file(path, copy, output) {
                Ok(()) => outcome.restored.extend([path].into_iter().chain(symbols.map(|(symbols_path, _)| symbols_path)).cloned()),
                Err(reason) => outcome.fail(path, &reason),
            }
        }
    }
}

/// Returns what is to be done about the assembly at `path` in `output`, whose original is at `copy` (COVERAGE-015).
fn judge(path: &Path, copy: &Path, output: &Path) -> Judgment {
    let now = match read_whole(path, MAXIMUM_FILE_SIZE) {
        Ok(now) => now,
        // Somebody has cleaned the build output: the next build makes the file again.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Judgment::LeaveAlone("it is not there any more"),
        Err(error) => return Judgment::Fail(format!("it cannot be looked at: {error}.")),
    };
    let original = read_whole(copy, MAXIMUM_FILE_SIZE);
    if original.as_ref().is_ok_and(|bytes| *bytes == now) {
        return if has_mark(&now) { Judgment::Fail("what was kept is changed too.".to_owned()) } else { Judgment::Nothing };
    }
    let name = match AssemblyImage::read(&now) {
        AssemblyImage::Other => return Judgment::LeaveAlone("it is no assembly"),
        AssemblyImage::Whole(_) | AssemblyImage::Nameless if !has_mark(&now) => return Judgment::LeaveAlone("it was built again since"),
        AssemblyImage::Nameless => return Judgment::Fail("nobody can tell which assembly it is.".to_owned()),
        AssemblyImage::Whole(name) => Some(name),
        AssemblyImage::Partial => None,
    };
    if is_behind_link(path, output) {
        return Judgment::Fail("a link leads to it.".to_owned());
    }
    let original = match original {
        Ok(bytes) => bytes,
        Err(error) => return Judgment::Fail(format!("its original cannot be read: {error}.")),
    };
    match AssemblyImage::read(&original) {
        AssemblyImage::Whole(_) if has_mark(&original) => Judgment::Fail("what was kept is changed too.".to_owned()),
        AssemblyImage::Whole(kept_name) if name.is_none_or(|known| known == kept_name) => Judgment::PutBack,
        AssemblyImage::Whole(_) => Judgment::Fail("what was kept is another assembly.".to_owned()),
        AssemblyImage::Nameless | AssemblyImage::Partial | AssemblyImage::Other => Judgment::Fail("what was kept is no assembly.".to_owned()),
    }
}

/// Returns whether there is something at `path` that is not the same as the file at `original`, or that cannot be compared with it.
fn is_another_file(path: &Path, original: &Path) -> bool {
    match read_whole(path, MAXIMUM_FILE_SIZE) {
        Ok(now) => read_whole(original, MAXIMUM_FILE_SIZE).map_or(true, |kept| kept != now),
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

/// Reads the file at `path`, which is a file itself and no link, when it has at most `maximum` bytes.
///
/// # Errors
///
/// Returns the error of the operating system, or one that says that the file is too large or none.
fn read_whole(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "this is no file, or it is a link"));
    }
    if metadata.len() > maximum {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("the file is larger than {} MiB", maximum / (1024 * 1024))));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(maximum).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Puts the file at `copy` in the place of the one at `path` in `output`, with its time, so that a build does not take it for a new one. Whoever reads it
/// meanwhile finds the old or the new one, and never a part.
///
/// # Errors
///
/// Returns a sentence that says why the file is as it was.
fn replace_file(path: &Path, copy: &Path, output: &Path) -> Result<(), String> {
    if is_behind_link(path, output) || is_link(copy) {
        return Err("a link leads to it.".to_owned());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = path.with_file_name(format!("{name}.{}.put-back", process::id()));
    let written = write_copy(copy, &beside).and_then(|()| fs::rename(&beside, path));
    if written.is_err()
        && let Err(error) = fs::remove_file(&beside)
    {
        tracing::debug!(%error, "there is no copy to delete");
    }
    written.map_err(|error| format!("{error}."))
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

#[cfg(test)]
#[path = "../tests/unit/kept_files.rs"]
mod tests;
