//! The [`SourceComparison`] type: whether a source file is still the one that the debugged program was built from (OPTDEBUG-025).

use std::{
    cmp::Reverse,
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
};

use rustide_platform::{is_same_path, plain_path};
use sha2::{Digest as _, Sha256};

use crate::symbol_checksums::{Checksum, checksum_of};

/// The largest symbol file and the largest source file that are read: 256 MiB.
const LARGEST_FILE: u64 = 256 * 1024 * 1024;

/// A source file to compare with what the compiler wrote about it into the symbol files of the loaded modules.
#[derive(Debug)]
pub(crate) struct SourceComparison {
    /// The source file, as the debugger tells it.
    source: PathBuf,
    /// The files of the loaded modules that have symbols.
    modules: Vec<PathBuf>,
}

impl SourceComparison {
    /// Creates the comparison of the file at `source` with the symbols of `modules`. The module that is called like a folder of the source file comes first,
    /// because a project and its folder usually have the same name, so that seldom more than one symbol file is read.
    pub(crate) fn new(source: PathBuf, mut modules: Vec<PathBuf>) -> Self {
        let is_likely = |module: &PathBuf| source.ancestors().skip(1).any(|folder| folder.file_name().is_some_and(|name| Some(name) == module.file_stem()));
        modules.sort_by_cached_key(|module| Reverse(is_likely(module)));
        Self { source, modules }
    }

    /// Returns whether the source file differs from the one that the program was built from. It does not when any module was built from the file as it is, and
    /// neither when nothing can be compared: no symbol file names the source file with a checksum that is known, or the source file cannot be read.
    ///
    /// This reads files, so it belongs on a background thread.
    pub(crate) fn is_changed(&self) -> bool {
        let mut own_checksum = None;
        for module in &self.modules {
            let Some(built_from) = self.checksum_in(module) else { continue };
            if own_checksum.is_none() {
                own_checksum = read_file(&self.source).map(|text| Checksum::from(Sha256::digest(text)));
            }
            if own_checksum.is_none_or(|own| own == built_from) {
                return false;
            }
        }
        own_checksum.is_some()
    }

    /// Returns the checksum that the symbol file beside `module` has for the source file, if it has one.
    fn checksum_in(&self, module: &Path) -> Option<Checksum> {
        let source = plain_path(&self.source)?;
        let is_source = |listed: &Path| listed == self.source || plain_path(listed).is_some_and(|plain| is_same_path(&plain, &source));
        checksum_of(&read_file(&module.with_extension("pdb"))?, is_source)
    }
}

/// Returns the bytes of the file at `path`; `None` when it is no file, is larger than [`LARGEST_FILE`] or cannot be read.
fn read_file(path: &Path) -> Option<Vec<u8>> {
    // Nothing but a file is opened, because opening a pipe can wait without end.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(LARGEST_FILE.saturating_add(1)).read_to_end(&mut bytes));
    let length = u64::try_from(read.ok()?).ok()?;
    (length <= LARGEST_FILE).then_some(bytes)
}

#[cfg(test)]
#[path = "../tests/unit/source_comparison.rs"]
mod tests;
