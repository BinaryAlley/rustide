//! The [`SharedBreakpointsFile`] and [`SharedBreakpoints`] types.

use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read as _},
    path::{Component, Path, PathBuf},
};

use rustide_platform::{PathDestination, is_device_name, part_key, write_whole_file};
use serde_json::{Map, Value};

use crate::{
    Breakpoint, KeptBreakpoints, SharedBreakpointsFileError,
    breakpoint_entries::{EntryLimits, entries_in, have_code, put_entries},
};

/// The field that says what the file is.
const KIND: &str = "kind";
/// What it says there.
const KIND_NAME: &str = "rustide-breakpoints";
/// The field with the number of the format.
const FORMAT: &str = "format";
/// The format that this Rustide reads and writes.
const CURRENT_FORMAT: u64 = 1;

/// The most bytes that a file is read with.
const MOST_BYTES: u64 = 8 * 1024 * 1024;

/// How much of a file is taken.
const LIMITS: EntryLimits = EntryLimits { breakpoints: 10_000, groups: 1_000 };

/// The most bytes that the path of a file has.
const LONGEST_PATH: usize = 4_096;

/// What some editors write at the start of a UTF-8 file.
const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// A file with breakpoints that the user exports for others and imports from them (BREAKPOINT-071 to BREAKPOINT-073). Its paths go from the folder of the
/// solution, so that it means the same on another computer.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedBreakpointsFile {
    /// The file.
    path: PathBuf,
    /// The folder of the solution.
    solution_folder: PathBuf,
}

/// What a [`SharedBreakpointsFile`] holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedBreakpoints {
    /// What was taken of it.
    pub kept: KeptBreakpoints,
    /// How many entries were left out, because they make no sense, lead out of the folder of the solution or are too many.
    pub left_out: usize,
}

impl SharedBreakpointsFile {
    /// Names the file at `path`, which does not have to exist, for the solution in `solution_folder`.
    pub const fn new(path: PathBuf, solution_folder: PathBuf) -> Self {
        Self { path, solution_folder }
    }

    /// Writes `kept` into the file, as a whole or not at all, and returns how many breakpoints were left out because their files are not in the folder of the
    /// solution. A file that exists is replaced only when `can_replace` says so.
    ///
    /// # Errors
    ///
    /// Returns [`SharedBreakpointsFileError::Exists`] when there is one that may not be replaced, [`SharedBreakpointsFileError::Nothing`] when every breakpoint
    /// was left out, and [`SharedBreakpointsFileError::Unwritable`] when the operating system refuses. Everything is as it was then.
    pub fn write(&self, kept: &KeptBreakpoints, can_replace: bool) -> Result<usize, SharedBreakpointsFileError> {
        let mut fields = Map::new();
        fields.insert(KIND.to_owned(), KIND_NAME.into());
        fields.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
        let left_out = put_entries(&mut fields, kept, |breakpoint| self.file_of(breakpoint));
        if left_out == kept.breakpoints.len() {
            return Err(SharedBreakpointsFileError::Nothing);
        }
        let unwritable = |error: io::Error| SharedBreakpointsFileError::Unwritable { reason: error.to_string() };
        if !can_replace && self.path.symlink_metadata().is_ok() {
            return Err(SharedBreakpointsFileError::Exists);
        }
        let mut content = serde_json::to_vec_pretty(&Value::Object(fields)).map_err(|error| unwritable(error.into()))?;
        content.push(b'\n');
        write_whole_file(&self.path, &content).map_err(unwritable)?;
        Ok(left_out)
    }

    /// Reads the file, which can come from anybody, and takes what makes sense of it. It opens no file that is named in it.
    ///
    /// # Errors
    ///
    /// Returns [`SharedBreakpointsFileError::Unreadable`] when the operating system refuses, or it is no ordinary file;
    /// [`SharedBreakpointsFileError::TooLarge`]; [`SharedBreakpointsFileError::NotBreakpoints`] when it is another kind of file; and
    /// [`SharedBreakpointsFileError::UnknownFormat`].
    pub fn read(&self) -> Result<SharedBreakpoints, SharedBreakpointsFileError> {
        self.read_limited(true, |_, _| true)
    }

    /// Does what [`SharedBreakpointsFile::read`] does for somebody who may not do everything (BREAKPOINT-078). An entry is left out when `may_use` says no to
    /// its file, which it gets with the place where that leads. Unless `may_run_code`, a file in which any entry has an expression or a message is refused as a
    /// whole, also when that entry would be left out or its text makes no sense.
    ///
    /// # Errors
    ///
    /// Returns what [`SharedBreakpointsFile::read`] does, and [`SharedBreakpointsFileError::RunsCode`].
    pub fn read_limited(&self, may_run_code: bool, may_use: impl Fn(&Path, &PathDestination) -> bool) -> Result<SharedBreakpoints, SharedBreakpointsFileError> {
        let content = self.content()?;
        let text = content.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&content);
        let fields: Value = serde_json::from_slice(text).map_err(|_| SharedBreakpointsFileError::NotBreakpoints)?;
        if fields.get(KIND).and_then(Value::as_str) != Some(KIND_NAME) {
            return Err(SharedBreakpointsFileError::NotBreakpoints);
        }
        if fields.get(FORMAT).and_then(Value::as_u64) != Some(CURRENT_FORMAT) {
            return Err(SharedBreakpointsFileError::UnknownFormat);
        }
        if !may_run_code && have_code(&fields) {
            return Err(SharedBreakpointsFileError::RunsCode);
        }
        let folder = PathDestination::of(&self.solution_folder);
        let is_open = |path: &PathBuf| {
            let destination = PathDestination::of(path);
            folder.path().is_some_and(|inside| destination.lies_in(inside)) && may_use(path, &destination)
        };
        let mut paths: HashMap<String, Option<PathBuf>> = HashMap::new();
        let (kept, left_out) = entries_in(&fields, LIMITS, |file| {
            if let Some(known) = paths.get(file) {
                return known.clone();
            }
            let path = self.path_of(file).filter(is_open);
            paths.insert(file.to_owned(), path.clone());
            path
        });
        Ok(SharedBreakpoints { kept, left_out })
    }

    /// Returns the bytes of the file.
    ///
    /// # Errors
    ///
    /// Returns [`SharedBreakpointsFileError::Unreadable`] and [`SharedBreakpointsFileError::TooLarge`].
    fn content(&self) -> Result<Vec<u8>, SharedBreakpointsFileError> {
        let unreadable = |error: io::Error| SharedBreakpointsFileError::Unreadable { reason: error.to_string() };
        // A pipe or a device could answer never or without an end.
        if !self.path.metadata().map_err(unreadable)?.is_file() {
            return Err(SharedBreakpointsFileError::Unreadable { reason: "it is not a file".to_owned() });
        }
        let mut content = Vec::new();
        let limit = MOST_BYTES.saturating_add(1);
        let count = File::open(&self.path).and_then(|file| file.take(limit).read_to_end(&mut content)).map_err(unreadable)?;
        if u64::try_from(count).unwrap_or(u64::MAX) > MOST_BYTES { Err(SharedBreakpointsFileError::TooLarge) } else { Ok(content) }
    }

    /// Returns the path of the file of `breakpoint` from the folder of the solution, or `None` when it is not in there.
    fn file_of(&self, breakpoint: &Breakpoint) -> Option<String> {
        let mut parts = breakpoint.path.components();
        for folder in self.solution_folder.components() {
            if part_key(parts.next()?) != part_key(folder) {
                return None;
            }
        }
        let names: Option<Vec<&str>> = parts.map(|part| if let Component::Normal(name) = part { name.to_str() } else { None }).collect();
        let file = names?.join("/");
        self.path_of(&file).map(|_| file)
    }

    /// Returns the path that `file`, which an exported file names, has in the folder of the solution, or `None` when it could lead anywhere else.
    fn path_of(&self, file: &str) -> Option<PathBuf> {
        let is_name = |name: &str| {
            let is_plain = !name.is_empty() && !name.ends_with(['.', ' ']) && !is_device_name(name);
            is_plain && !name.chars().any(|character| character.is_control() || matches!(character, '\\' | ':'))
        };
        (file.len() <= LONGEST_PATH && file.split('/').all(is_name)).then(|| file.split('/').fold(self.solution_folder.clone(), |path, name| path.join(name)))
    }
}

/// Returns the name that an exported file has at first for the solution at `solution_path`.
pub fn shared_breakpoints_file_name(solution_path: &Path) -> String {
    format!("{}.breakpoints.json", solution_path.file_stem().unwrap_or_default().to_string_lossy())
}
