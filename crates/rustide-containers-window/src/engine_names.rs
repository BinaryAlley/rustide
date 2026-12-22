//! Checking what Rustide hands to the client of a container engine (CONTAINERS-105): nothing that the engine printed can become an option of the client.

use crate::error::EngineError;

/// How many characters the identifier of a container has at least: the short form that the client shows.
const SHORTEST_ID: usize = 12;

/// How many characters the identifier of a container has at most: the whole one.
const LONGEST_ID: usize = 64;

/// How many characters the name of an image has at most.
const LONGEST_IMAGE_NAME: usize = 512;

/// Returns `id` when it can be the identifier of a container: 12 to 64 of the digits `0` to `9` and `a` to `f`.
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] for anything else.
pub(crate) fn checked_container_id(id: &str) -> Result<&str, EngineError> {
    let is_digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    if (SHORTEST_ID..=LONGEST_ID).contains(&id.len()) && id.bytes().all(is_digit) { Ok(id) } else { Err(EngineError::RefusedName) }
}

/// Returns `name` when it can be the name or the identifier of an image: at most 512 letters, digits and `. _ - / : @`, the first of which is a letter or a
/// digit.
///
/// # Errors
///
/// Returns [`EngineError::RefusedName`] for anything else.
pub(crate) fn checked_image_name(name: &str) -> Result<&str, EngineError> {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"._-/:@".contains(&byte);
    let begins_well = name.bytes().next().is_some_and(|byte| byte.is_ascii_alphanumeric());
    if begins_well && name.len() <= LONGEST_IMAGE_NAME && name.bytes().all(is_allowed) { Ok(name) } else { Err(EngineError::RefusedName) }
}

#[cfg(test)]
#[path = "../tests/unit/engine_names.rs"]
mod tests;
