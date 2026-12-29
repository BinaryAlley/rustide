//! The [`ConventionFiles`] type.

use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read as _},
    path::Path,
};

use rustide_text::{CodingConventions, ConventionFile};

/// How large a convention file may be, in bytes (CONVENTION-070).
const LARGEST_FILE: u64 = 1024 * 1024;

/// The files called `.editorconfig`, in which a project says how its files are written (specs/editor/coding-conventions.md).
#[derive(Debug, Clone, Copy)]
pub struct ConventionFiles;

impl ConventionFiles {
    /// What they are called.
    pub const NAME: &str = ".editorconfig";

    /// Returns whether the file at `path` is one of them by its name, which has another case at times on systems that make no difference there.
    pub fn is_one(path: &Path) -> bool {
        path.file_name().and_then(OsStr::to_str).is_some_and(|name| name.eq_ignore_ascii_case(Self::NAME))
    }

    /// Returns what the convention files in the folder of the file at `path` and in those above it say about it (CONVENTION-010, CONVENTION-011). One that
    /// cannot be used is as if it were not there (CONVENTION-070).
    ///
    /// This reads files, so it runs on a background thread (CONVENTION-061).
    pub fn conventions_of(path: &Path) -> CodingConventions {
        let mut files = Vec::new();
        for folder in path.ancestors().skip(1) {
            let place = folder.join(Self::NAME);
            match read(&place) {
                Ok(bytes) => {
                    let file = ConventionFile::parse(&bytes);
                    let is_root = file.is_root();
                    files.push((folder, file));
                    if is_root {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => tracing::warn!(%error, path = %place.display(), "a file with coding conventions was left out"),
            }
        }
        let mut conventions = CodingConventions::default();
        for (folder, file) in files.iter().rev() {
            let Ok(rest) = path.strip_prefix(folder) else { continue };
            let names: Vec<_> = rest.components().map(|component| component.as_os_str().to_string_lossy()).collect();
            let left_out = file.apply_to(&names.join("/"), &mut conventions);
            if left_out > 0 {
                tracing::warn!(left_out, path = %folder.join(Self::NAME).display(), "the last sections with coding conventions take too much work and do not count");
            }
        }
        conventions
    }
}

/// Returns the bytes of the convention file at `path`.
///
/// # Errors
///
/// Returns why it cannot be used: it is not there, it cannot be read, it is no ordinary file, or it is too large.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("it is no ordinary file"));
    }
    let mut bytes = Vec::new();
    // It can grow while it is read, so its size says nothing.
    File::open(path)?.take(LARGEST_FILE.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length <= LARGEST_FILE) { Ok(bytes) } else { Err(io::Error::other("it is too large")) }
}

#[cfg(test)]
#[path = "../tests/unit/convention_files.rs"]
mod tests;
