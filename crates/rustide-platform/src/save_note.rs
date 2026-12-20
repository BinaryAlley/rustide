//! The [`SaveNote`] type.

use std::path::{Component, Path, PathBuf};

use xxhash_rust::xxh3::xxh3_64;

/// What the name of every temporary file begins with. The dot hides the file on Linux and macOS.
const NAME_START: &str = ".rustide-save-";

/// What the name of every temporary file ends with, so that no tool takes it for a source file.
const NAME_END: &str = ".tmp";

/// What the name of a temporary file says until its text was checked. It is as long as [`COMPLETE`], so that a disk that takes one name takes the other.
const IN_PROGRESS: &str = "progress-";

/// What the name of a temporary file says once its text was checked.
const COMPLETE: &str = "complete-";

/// What stands in the place of the checksum of the old text when the save makes a new file.
const NO_OLD_FILE: &str = "new";

/// How the separator of a path stands in a name.
const WRITTEN_SEPARATOR: &str = "%2F";

/// How the sign `%` stands in a name.
const WRITTEN_PERCENT: &str = "%25";

/// How many digits a checksum has.
const CHECKSUM_DIGITS: usize = 16;

/// How many digits the number has that tells several saves apart.
const NUMBER_DIGITS: usize = 8;

/// How many digits there were in the names that Rustide gave its temporary files at first. Those tell nothing about the save.
const EARLIER_DIGITS: usize = 16;

/// What the name of a temporary file says about its save: what the file held before, what it is to hold, and a number, because the same text can be saved
/// twice.
///
/// Usually the place of the file that is saved stands in the name too. Where that would make it too long, the temporary file is in a folder that has the note
/// as its name, and has the place as its path there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaveNote {
    /// The checksum of what the file held when the save began, or `None` when there was no file.
    old_checksum: Option<u64>,
    /// The length of the new text in bytes.
    new_length: u64,
    /// The checksum of the new text.
    new_checksum: u64,
    /// Tells this save from others of the same text.
    number: u32,
}

/// What the name of something in a folder says, when it is of a save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotedName<'name> {
    /// It is the temporary file.
    File {
        /// What its name says about the save.
        note: SaveNote,
        /// Whether the text was checked.
        is_complete: bool,
        /// Where the file is that is saved, as [`written_place`] returns it. Somebody else can have written anything here.
        place: &'name str,
    },
    /// It is the folder that holds the temporary file.
    Folder(SaveNote),
}

impl SaveNote {
    /// Creates the note of the save `number` that gives a file with the text `old`, or a new one, the text `new`.
    pub(crate) fn new(old: Option<&[u8]>, new: &[u8], number: u32) -> Self {
        Self { old_checksum: old.map(xxh3_64), new_length: new.len() as u64, new_checksum: xxh3_64(new), number }
    }

    /// Returns the note with another number.
    pub(crate) const fn with_number(self, number: u32) -> Self {
        Self { number, ..self }
    }

    /// Reads the note in `name`, or returns `None` when there is none.
    pub(crate) fn read(name: &str) -> Option<NotedName<'_>> {
        let rest = between_start_and_end(name)?;
        for (state, is_complete) in [(IN_PROGRESS, false), (COMPLETE, true)] {
            if let Some((note, place)) = rest.strip_prefix(state).and_then(Self::read_text) {
                return place.map(|place| NotedName::File { note, is_complete, place });
            }
        }
        Self::read_text(rest).filter(|(_, place)| place.is_none()).map(|(note, _)| NotedName::Folder(note))
    }

    /// Returns whether there was no file when the save began.
    pub(crate) const fn is_for_new_file(&self) -> bool {
        self.old_checksum.is_none()
    }

    /// Returns whether the file held `text` when the save began.
    pub(crate) fn is_made_for(&self, text: &[u8]) -> bool {
        self.old_checksum == Some(xxh3_64(text))
    }

    /// Returns whether `text` is the whole new text.
    pub(crate) fn is_whole(&self, text: &[u8]) -> bool {
        self.new_length == text.len() as u64 && self.new_checksum == xxh3_64(text)
    }

    /// Returns the name of the temporary file for the file at the [`written_place`] `place`, which says that its text was checked if `is_complete`.
    pub(crate) fn file_name(&self, place: &str, is_complete: bool) -> String {
        let state = if is_complete { COMPLETE } else { IN_PROGRESS };
        format!("{NAME_START}{state}{}-{place}{NAME_END}", self.text())
    }

    /// Returns the name of the folder for the temporary file, when its own name cannot have the note.
    pub(crate) fn folder_name(&self) -> String {
        format!("{NAME_START}{}{NAME_END}", self.text())
    }

    /// Returns the note as it stands in a name.
    fn text(&self) -> String {
        let old = self.old_checksum.map_or_else(|| NO_OLD_FILE.to_owned(), |checksum| format!("{checksum:0CHECKSUM_DIGITS$x}"));
        format!("{old}-{:x}-{:0CHECKSUM_DIGITS$x}-{:0NUMBER_DIGITS$x}", self.new_length, self.new_checksum, self.number)
    }

    /// Reads the note that `text` begins with, and returns it with what follows it after a hyphen.
    fn read_text(text: &str) -> Option<(Self, Option<&str>)> {
        let mut parts = text.splitn(5, '-');
        let old_checksum = match parts.next()? {
            NO_OLD_FILE => None,
            digits => Some(number_in(digits, CHECKSUM_DIGITS)?),
        };
        let length_digits = parts.next()?;
        let new_length = number_in(length_digits, length_digits.len())?;
        let new_checksum = number_in(parts.next()?, CHECKSUM_DIGITS)?;
        let number = u32::try_from(number_in(parts.next()?, NUMBER_DIGITS)?).ok()?;
        Some((Self { old_checksum, new_length, new_checksum, number }, parts.next()))
    }
}

/// Returns the relative path `place` in one piece that can stand in a name, or `None` when it is no text. Its separators and the sign `%` are written as in an
/// address on the web.
pub(crate) fn written_place(place: &Path) -> Option<String> {
    let parts: Option<Vec<String>> = place.iter().map(|part| part.to_str().map(|text| text.replace('%', WRITTEN_PERCENT))).collect();
    parts.map(|written| written.join(WRITTEN_SEPARATOR))
}

/// Returns the relative path that [`written_place`] has written as `written`, or `None` when that is none: it would be absolute or lead out of its folder.
pub(crate) fn read_place(written: &str) -> Option<PathBuf> {
    let names = written.split(WRITTEN_SEPARATOR).map(|part| {
        let name = part.replace(WRITTEN_PERCENT, "%");
        let is_written_so = name.replace('%', WRITTEN_PERCENT) == part;
        (is_written_so && is_one_name(&name)).then_some(name)
    });
    names.collect()
}

/// Returns whether `text` is the name of one entry in a folder on this operating system.
fn is_one_name(text: &str) -> bool {
    let mut parts = Path::new(text).components();
    let is_name = matches!(parts.next(), Some(Component::Normal(name)) if name == text) && parts.next().is_none();
    // On Windows the name of a stream in the file follows a colon.
    is_name && !(cfg!(windows) && text.contains(':'))
}

/// Returns the name of a temporary file that belongs to no save any more, with `number` in it. It is like those that Rustide gave at first.
pub(crate) fn kept_name(number: u64) -> String {
    format!("{NAME_START}{number:0EARLIER_DIGITS$x}{NAME_END}")
}

/// Returns whether `name` is one that Rustide gives, or gave at first, to temporary files and the folders for them.
pub(crate) fn is_temporary_name(name: &str) -> bool {
    let is_earlier = || between_start_and_end(name).is_some_and(|digits| digits.len() == EARLIER_DIGITS && are_digits(digits));
    SaveNote::read(name).is_some() || is_earlier()
}

/// Returns what stands between the start and the end that the names of all temporary files have, or `None` when `name` does not have them.
fn between_start_and_end(name: &str) -> Option<&str> {
    name.strip_prefix(NAME_START)?.strip_suffix(NAME_END)
}

/// Returns the number that `digits` is, when it has `count` digits as the names of temporary files have them.
fn number_in(digits: &str, count: usize) -> Option<u64> {
    if digits.len() == count && are_digits(digits) { u64::from_str_radix(digits, 16).ok() } else { None }
}

/// Returns whether `text` is nothing but digits as the names of temporary files have them.
fn are_digits(text: &str) -> bool {
    text.bytes().all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
#[path = "../tests/unit/save_note.rs"]
mod tests;
