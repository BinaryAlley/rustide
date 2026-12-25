//! The [`CopyContent`] type, and how a copy of a document's unsaved changes stands in its file.
//!
//! The file begins with [`PREFIX_LENGTH`] bytes: a mark, the number of the format, the length of the header, the length of the text, the checksum of the text,
//! and the checksum of everything before the text, itself left out. All numbers are little-endian. The header follows, a JSON object, and then the text as
//! UTF-8. A file is as long as these say and not a byte longer. So a file full of zeros, one that was cut off and one with a single wrong bit are all found
//! (RECOVER-030), and the document is known as long as the part before the text is right.

use std::{
    io::{self, Read},
    time::{Duration, SystemTime},
};

use serde_json::{Map, Value};
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

use crate::CopiedDocument;

/// What every copy begins with.
const MARK: &[u8; 16] = b"rustide-recovery";

/// The format that this Rustide reads and writes. It goes up only when an older Rustide would misread a copy.
pub(crate) const CURRENT_FORMAT: u32 = 1;

/// How many bytes come before the header.
pub(crate) const PREFIX_LENGTH: usize = 48;

/// How many of them the checksum of the part before the text covers.
const CHECKED_LENGTH: usize = 40;

/// The longest header, in bytes. The names and paths in one take far less.
pub(crate) const LONGEST_HEADER: u32 = 1 << 20;

/// The longest text that is read, in bytes. It is far more than Rustide writes, and keeps a made-up file from filling the memory.
const LONGEST_TEXT: u64 = 1 << 30;

/// The name of the time in the header.
const WRITTEN_AT: &str = "writtenAt";

/// What the file of a copy holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CopyContent {
    /// Everything is as it was written.
    Whole {
        /// Everything but the text.
        header: CopyHeader,
        /// The text.
        text: String,
    },
    /// Something is not as it was written.
    Damaged {
        /// Everything but the text, when that part is as it was written.
        header: Option<CopyHeader>,
        /// What is wrong.
        reason: &'static str,
    },
    /// A newer Rustide wrote it.
    Newer,
}

impl CopyContent {
    /// Reads a file that is `length` bytes long from `reader`, and checks all of it.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the file cannot be read.
    pub(crate) fn read(mut reader: impl Read, length: u64) -> io::Result<Self> {
        let damaged = |reason| Ok(Self::Damaged { header: None, reason });
        let prefix_bytes = read_up_to(&mut reader, PREFIX_LENGTH as u64)?;
        let Some(prefix) = Prefix::read(&prefix_bytes) else { return damaged("it does not begin like a copy") };
        if prefix.format > CURRENT_FORMAT {
            return Ok(Self::Newer);
        }
        if prefix.format != CURRENT_FORMAT || prefix.header_length > LONGEST_HEADER {
            return damaged("its first part is damaged");
        }
        let header_bytes = read_up_to(&mut reader, prefix.header_length.into())?;
        if checksum_before_text(&prefix_bytes, &header_bytes) != prefix.header_checksum {
            return damaged("its first part is damaged");
        }
        let Some(header) = CopyHeader::read(&header_bytes) else { return damaged("its first part makes no sense") };
        let damaged_text = |header, reason| Ok(Self::Damaged { header: Some(header), reason });
        let expected_length = (PREFIX_LENGTH as u64).saturating_add(prefix.header_length.into()).saturating_add(prefix.text_length);
        if length != expected_length || prefix.text_length > LONGEST_TEXT {
            return damaged_text(header, "it is not as long as it was");
        }
        // One byte more than there should be shows that the file has grown meanwhile.
        let text = read_up_to(&mut reader, prefix.text_length.saturating_add(1))?;
        if text.len() as u64 != prefix.text_length || xxh3_64(&text) != prefix.text_checksum {
            return damaged_text(header, "its text is damaged");
        }
        match String::from_utf8(text) {
            Ok(text) => Ok(Self::Whole { header, text }),
            Err(_) => damaged_text(header, "its text is no text"),
        }
    }
}

/// Everything that a copy holds but the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopyHeader {
    /// The document.
    pub(crate) document: CopiedDocument,
    /// When the copy was written.
    pub(crate) written_at: SystemTime,
}

impl CopyHeader {
    /// Reads the JSON object `bytes`, or returns `None` when it is not one that Rustide writes.
    fn read(bytes: &[u8]) -> Option<Self> {
        let values: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
        let written_at = SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(values.get(WRITTEN_AT)?.as_u64()?))?;
        Some(Self { document: CopiedDocument::from_values(&values)?, written_at })
    }
}

/// The numbers at the beginning of a copy.
#[derive(Debug, Clone, Copy)]
struct Prefix {
    /// The number of the format.
    format: u32,
    /// The length of the header in bytes.
    header_length: u32,
    /// The length of the text in bytes.
    text_length: u64,
    /// The checksum of the text.
    text_checksum: u64,
    /// The checksum of everything before the text.
    header_checksum: u64,
}

impl Prefix {
    /// Reads the numbers from `bytes`, or returns `None` when these do not begin with the mark or are too few.
    fn read(bytes: &[u8]) -> Option<Self> {
        let (format, rest) = bytes.strip_prefix(MARK)?.split_first_chunk()?;
        let (header_length, rest) = rest.split_first_chunk()?;
        let (text_length, rest) = rest.split_first_chunk()?;
        let (text_checksum, rest) = rest.split_first_chunk()?;
        Some(Self {
            format: u32::from_le_bytes(*format),
            header_length: u32::from_le_bytes(*header_length),
            text_length: u64::from_le_bytes(*text_length),
            text_checksum: u64::from_le_bytes(*text_checksum),
            header_checksum: u64::from_le_bytes(*rest.first_chunk()?),
        })
    }
}

/// Returns what the file of a copy of `document` holds, whose text is `text` and which is written at `written_at`.
pub(crate) fn bytes_of(document: &CopiedDocument, text: &str, written_at: SystemTime) -> Vec<u8> {
    let since_epoch = written_at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let mut values = document.to_values();
    values.insert(WRITTEN_AT.to_owned(), u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX).into());
    bytes_with(CURRENT_FORMAT, Value::Object(values).to_string().as_bytes(), text.as_bytes())
}

/// Returns a file in the format `format` with the header `header` and the text `text`, and with the lengths and checksums of these.
pub(crate) fn bytes_with(format: u32, header: &[u8], text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(PREFIX_LENGTH.saturating_add(header.len()).saturating_add(text.len()));
    bytes.extend_from_slice(MARK);
    bytes.extend_from_slice(&format.to_le_bytes());
    // A header that is too long for the number is refused when it is read, as every other one over the limit.
    bytes.extend_from_slice(&u32::try_from(header.len()).unwrap_or(u32::MAX).to_le_bytes());
    bytes.extend_from_slice(&(text.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&xxh3_64(text).to_le_bytes());
    let checksum = checksum_before_text(&bytes, header);
    bytes.extend_from_slice(&checksum.to_le_bytes());
    bytes.extend_from_slice(header);
    bytes.extend_from_slice(text);
    bytes
}

/// Returns the checksum of the first [`CHECKED_LENGTH`] bytes of `prefix` and of `header`.
fn checksum_before_text(prefix: &[u8], header: &[u8]) -> u64 {
    let mut checksum = Xxh3::new();
    checksum.update(prefix.get(..CHECKED_LENGTH).unwrap_or(prefix));
    checksum.update(header);
    checksum.digest()
}

/// Reads up to `count` bytes from `reader`, and fewer when it ends before that.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be read.
fn read_up_to(reader: &mut impl Read, count: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(count).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
#[path = "../tests/unit/copy_content.rs"]
mod tests;
