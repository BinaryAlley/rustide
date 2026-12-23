//! The [`Listing`] type.

use serde_json::{Map, Value};

use crate::{
    engine_json::{parse_lines, parse_objects},
    error::EngineError,
};

/// How many rows a list or a table shows at most (CONTAINERS-114).
pub(crate) const ROW_LIMIT: usize = 10_000;

/// What the client listed: the containers or the images of the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing<Entry> {
    /// The entries, in the client's order, at most [`ROW_LIMIT`] of them.
    pub(crate) entries: Vec<Entry>,
    /// Whether the client listed more than that.
    pub(crate) has_more: bool,
}

impl<Entry> Default for Listing<Entry> {
    fn default() -> Self {
        Self { entries: Vec::new(), has_more: false }
    }
}

/// Returns the listing that the client printed as `output`, each of whose objects `read_entry` turns into an entry or leaves out (CONTAINERS-112). A line
/// that holds more than its object is left out.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them gives an entry.
pub(crate) fn read_listing<Entry>(output: &[u8], read_entry: fn(&Map<String, Value>) -> Option<Entry>) -> Result<Listing<Entry>, EngineError> {
    let objects = parse_objects(output)?;
    listing_of(objects.iter().filter_map(read_entry).collect(), !objects.is_empty())
}

/// Returns the listing that the client printed as `output` with a second value behind the object of each line: `read_entry` turns an object and what
/// stands behind it on its line into an entry, or leaves the line out (CONTAINERS-112).
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them gives an entry.
pub(crate) fn read_listing_with_second_values<Entry>(
    output: &[u8],
    read_entry: fn(&Map<String, Value>, &str) -> Option<Entry>,
) -> Result<Listing<Entry>, EngineError> {
    let lines = parse_lines(output)?;
    listing_of(lines.iter().filter_map(|(object, behind)| read_entry(object, behind)).collect(), !lines.is_empty())
}

/// Returns the listing of `entries`, cut to [`ROW_LIMIT`]. `has_lines` says whether the client printed lines that could be read.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when there were lines and none of them gave an entry.
fn listing_of<Entry>(mut entries: Vec<Entry>, has_lines: bool) -> Result<Listing<Entry>, EngineError> {
    if entries.is_empty() && has_lines {
        return Err(EngineError::NotUnderstood);
    }
    let has_more = entries.len() > ROW_LIMIT;
    entries.truncate(ROW_LIMIT);
    Ok(Listing { entries, has_more })
}
