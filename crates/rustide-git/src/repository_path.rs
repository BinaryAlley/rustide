//! The [`RepositoryPath`] type.

use std::{path::PathBuf, str};

use rustide_platform::{is_temporary_file, path_from_bytes, small_letter};

/// The bytes that are written as a backslash and a letter, with that letter.
const ESCAPE_LETTERS: [(u8, char); 9] =
    [(0x07, 'a'), (0x08, 'b'), (b'\t', 't'), (b'\n', 'n'), (0x0B, 'v'), (0x0C, 'f'), (b'\r', 'r'), (b'"', '"'), (b'\\', '\\')];

/// The path of a file or folder in a repository, relative to the top folder and with slashes between its names, as Git keeps it: bytes that need not be valid
/// text. Paths are ordered by their bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepositoryPath(Box<[u8]>);

impl RepositoryPath {
    /// Creates the path with these bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes.into_boxed_slice())
    }

    /// Returns the path that [`Self::to_text`] writes as `text`, or `None` when `text` is none, such as an argument of an agent can be.
    pub fn from_text(text: &str) -> Option<Self> {
        let bytes = match text.strip_prefix('"') {
            Some(quoted) => unquoted(quoted.strip_suffix('"')?.as_bytes())?,
            None => text.as_bytes().to_vec(),
        };
        (!bytes.is_empty() && !bytes.contains(&0)).then(|| Self::from_bytes(bytes))
    }

    /// Returns the bytes of the path.
    pub(crate) const fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Returns a text that names the path exactly: the path itself or, when it is not valid text, the quoted form Git prints (GITBASE-090). A path that begins
    /// with a quotation mark is quoted too.
    pub fn to_text(&self) -> String {
        match str::from_utf8(&self.0) {
            Ok(text) if !text.starts_with('"') => text.to_owned(),
            Ok(_) | Err(_) => self.to_quoted_text(),
        }
    }

    /// Returns the path as it is shown to the user, with a replacement character for what cannot be read (GITBASE-090).
    pub fn to_shown_text(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }

    /// Returns whether the path lies in `folder` or in one of its subfolders.
    pub fn is_inside(&self, folder: &Self) -> bool {
        self.0.strip_prefix(&*folder.0).is_some_and(|rest| rest.starts_with(b"/"))
    }

    /// Returns whether `other` is the same path when letters that differ only in their case count as the same.
    pub(crate) fn is_same_ignoring_case(&self, other: &Self) -> bool {
        is_same_name_ignoring_case(&self.0, &other.0)
    }

    /// Returns the path as this computer writes it, or `None` when no file here can have that name (see [`path_from_bytes`]).
    pub(crate) fn to_path(&self) -> Option<PathBuf> {
        path_from_bytes(&self.0)
    }

    /// Returns whether this is what a save that was cut off can leave (GITBASE-099). This goes by the path alone. A file that Git tracks is like any other,
    /// whatever its name.
    pub(crate) fn is_temporary_file(&self) -> bool {
        path_from_bytes(&self.0).is_some_and(|path| is_temporary_file(&path))
    }

    /// Returns the path in quotation marks, with everything but printable ASCII characters escaped.
    fn to_quoted_text(&self) -> String {
        let mut quoted = String::with_capacity(self.0.len().saturating_add(2));
        quoted.push('"');
        for byte in &self.0 {
            match escape_letter(*byte) {
                Some(letter) => quoted.extend(['\\', letter]),
                None if matches!(byte, b' '..=b'~') => quoted.push(char::from(*byte)),
                None => quoted.extend(['\\', octal_digit(byte >> 6), octal_digit(byte >> 3), octal_digit(*byte)]),
            }
        }
        quoted.push('"');
        quoted
    }
}

/// Returns the letter that stands for `byte` after a backslash, if there is one.
fn escape_letter(byte: u8) -> Option<char> {
    ESCAPE_LETTERS.iter().find(|(escaped, _)| *escaped == byte).map(|(_, letter)| *letter)
}

/// Returns the digit for the last three bits of `bits`.
fn octal_digit(bits: u8) -> char {
    char::from(b'0' | (bits & 7))
}

/// Returns the bytes that `quoted`, a text without its quotation marks, stands for, or `None` when it is not written as it should be.
fn unquoted(quoted: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(quoted.len());
    let mut rest = quoted.iter().copied();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'"' => return None,
            b'\\' => match rest.next()? {
                high @ b'0'..=b'3' => {
                    let digits = [high, rest.next()?, rest.next()?];
                    if !digits.iter().all(|digit| matches!(digit, b'0'..=b'7')) {
                        return None;
                    }
                    digits.iter().fold(0, |value, digit| (value << 3) | (digit & 7))
                }
                letter => ESCAPE_LETTERS.iter().find(|(_, escaping)| *escaping == char::from(letter)).map(|(escaped, _)| *escaped)?,
            },
            plain => plain,
        });
    }
    Some(bytes)
}

/// Returns whether two names or paths are the same when letters that differ only in their case count as the same, also those outside of ASCII. Of names that
/// are not text only the ASCII letters do.
pub(crate) fn is_same_name_ignoring_case(one: &[u8], other: &[u8]) -> bool {
    let is_same_text = |(text, other_text): (&str, &str)| text.chars().map(small_letter).eq(other_text.chars().map(small_letter));
    one.eq_ignore_ascii_case(other) || (!one.is_ascii() && str::from_utf8(one).ok().zip(str::from_utf8(other).ok()).is_some_and(is_same_text))
}
#[cfg(test)]
#[path = "../tests/unit/repository_path.rs"]
mod tests;
