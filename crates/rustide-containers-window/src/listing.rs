//! The [`Listing`] type.

use serde_json::{Map, Value};

use crate::{engine_json::parse_objects, error::EngineError};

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

/// Returns the listing that the client printed as `output`, each of whose objects `read_entry` turns into an entry or leaves out (CONTAINERS-112).
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them gives an entry.
pub(crate) fn read_listing<Entry>(output: &[u8], read_entry: fn(&Map<String, Value>) -> Option<Entry>) -> Result<Listing<Entry>, EngineError> {
    let objects = parse_objects(output)?;
    let mut entries: Vec<Entry> = objects.iter().filter_map(read_entry).collect();
    if entries.is_empty() && !objects.is_empty() {
        return Err(EngineError::NotUnderstood);
    }
    let has_more = entries.len() > ROW_LIMIT;
    entries.truncate(ROW_LIMIT);
    Ok(Listing { entries, has_more })
}
