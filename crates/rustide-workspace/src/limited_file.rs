//! The [`read_limited`] function.

use std::{
    fs::File,
    io::{self, Read as _},
    path::Path,
};

use crate::error::LimitedReadError;

/// Returns the bytes of the file at `path`, or `None` when there is none. Never more than one byte beyond `most_bytes` is read, whatever the file is.
///
/// # Errors
///
/// Returns [`LimitedReadError::TooLarge`] when the file has more than `most_bytes`, and [`LimitedReadError::Unreadable`].
pub(crate) fn read_limited(path: &Path, most_bytes: usize) -> Result<Option<Vec<u8>>, LimitedReadError> {
    let unreadable = |error: &io::Error| LimitedReadError::Unreadable { reason: error.to_string() };
    let is_file = match path.metadata() {
        Ok(found) => found.is_file(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(&error)),
    };
    // A pipe or a device could answer never or without an end.
    if !is_file {
        return Err(LimitedReadError::Unreadable { reason: "it is not a file".to_owned() });
    }
    let mut content = Vec::new();
    let limit = u64::try_from(most_bytes).unwrap_or(u64::MAX).saturating_add(1);
    File::open(path).and_then(|file| file.take(limit).read_to_end(&mut content)).map_err(|error| unreadable(&error))?;
    if content.len() > most_bytes { Err(LimitedReadError::TooLarge) } else { Ok(Some(content)) }
}

#[cfg(test)]
#[path = "../tests/unit/limited_file.rs"]
mod tests;
