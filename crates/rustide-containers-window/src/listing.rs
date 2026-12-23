//! The [`Listing`] type and the [`ListedEntry`] trait.

use std::collections::{BTreeMap, HashMap};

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
    /// For the position of each entry whose identifier another one has too, its number among the entries with that identifier, from 1 on.
    row_numbers: BTreeMap<usize, usize>,
}

impl<Entry> Default for Listing<Entry> {
    fn default() -> Self {
        Self { entries: Vec::new(), has_more: false, row_numbers: BTreeMap::new() }
    }
}

impl<Entry: ListedEntry> Listing<Entry> {
    /// Returns the identifier of the row of the entry at `position`, which no other row of the list has: the identifier of the entry, `#`, and its number
    /// among the entries with that identifier (CONTAINERS-104).
    pub(crate) fn row_id(&self, position: usize) -> Option<String> {
        self.entries.get(position).map(|entry| format!("{}#{}", entry.id(), self.row_number(position)))
    }

    /// Returns the identifier of the row of the entry at `position` when another entry has the same identifier, and otherwise `None`: the identifier of the
    /// entry is enough then (CONTAINERS-121).
    pub(crate) fn needed_row_id(&self, position: usize) -> Option<String> {
        self.row_numbers.get(&position).and_then(|_| self.row_id(position))
    }

    /// Returns the position of the entry whose row has the identifier `row_id`.
    pub(crate) fn position_of_row(&self, row_id: &str) -> Option<usize> {
        let (id, number) = row_id.rsplit_once('#')?;
        self.entries.iter().enumerate().position(|(position, entry)| entry.id() == id && self.row_number(position).to_string() == number)
    }

    /// Returns the number of the entry at `position` among the entries with its identifier.
    fn row_number(&self, position: usize) -> usize {
        self.row_numbers.get(&position).copied().unwrap_or(1)
    }
}

/// A container or an image of a [`Listing`].
pub(crate) trait ListedEntry {
    /// Returns the identifier of the container or the image, which more than one entry can have.
    fn id(&self) -> &str;
}

/// Returns the listing that the client printed as `output`, each of whose objects `read_entry` turns into an entry or leaves out (CONTAINERS-112). A line
/// that holds more than its object is left out.
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them gives an entry.
pub(crate) fn read_listing<Entry: ListedEntry>(output: &[u8], read_entry: fn(&Map<String, Value>) -> Option<Entry>) -> Result<Listing<Entry>, EngineError> {
    let objects = parse_objects(output)?;
    listing_of(objects.iter().filter_map(read_entry).collect(), !objects.is_empty())
}

/// Returns the listing that the client printed as `output` with a second value behind the object of each line: `read_entry` turns an object and what
/// stands behind it on its line into an entry, or leaves the line out (CONTAINERS-112).
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them gives an entry.
pub(crate) fn read_listing_with_second_values<Entry: ListedEntry>(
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
fn listing_of<Entry: ListedEntry>(mut entries: Vec<Entry>, has_lines: bool) -> Result<Listing<Entry>, EngineError> {
    if entries.is_empty() && has_lines {
        return Err(EngineError::NotUnderstood);
    }
    let has_more = entries.len() > ROW_LIMIT;
    entries.truncate(ROW_LIMIT);
    let row_numbers = numbers_of_shared(&entries);
    Ok(Listing { entries, has_more, row_numbers })
}

/// Returns, for the position of each of `entries` whose identifier another one has too, its number among those, from 1 on.
fn numbers_of_shared<Entry: ListedEntry>(entries: &[Entry]) -> BTreeMap<usize, usize> {
    let mut positions: HashMap<&str, Vec<usize>> = HashMap::with_capacity(entries.len());
    for (position, entry) in entries.iter().enumerate() {
        positions.entry(entry.id()).or_default().push(position);
    }
    positions.into_values().filter(|shared| shared.len() > 1).flat_map(|shared| shared.into_iter().zip(1..)).collect()
}
