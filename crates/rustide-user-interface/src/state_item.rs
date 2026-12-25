//! How much an item of a long state takes as text, and what is left of one that takes too much (LONGSTATE-012).

use std::io;

use serde_json::{Value, json};

/// The most bytes that the texts of a cut item take together as JSON: 1 MiB.
const MAXIMUM_CUT_SIZE: usize = 1024 * 1024;

/// The field that says that the texts of an item are cut off.
const CUT_OFF_FIELD: &str = "isCutOff";

/// Counts the bytes written to it, and refuses those that are more than it may take.
struct ByteCounter {
    /// How many bytes were written.
    count: usize,
    /// The most bytes that may be written.
    limit: usize,
}

impl io::Write for ByteCounter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.count = self.count.saturating_add(bytes.len());
        if self.count > self.limit { Err(io::ErrorKind::WriteZero.into()) } else { Ok(bytes.len()) }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Returns how many bytes `value` takes as JSON, or `None` when that is more than `limit`. The work for it ends at the limit, and nothing is kept.
pub(crate) fn json_size_within(value: &Value, limit: usize) -> Option<usize> {
    let mut counter = ByteCounter { count: 0, limit };
    serde_json::to_writer(&mut counter, value).ok().map(|()| counter.count)
}

/// Returns `item` with its longest texts cut off, so that all of them together take at most 1 MiB as JSON, and with `isCutOff`. Texts that are shorter than an
/// equal share of that stay whole.
pub(crate) fn cut_off(mut item: Value) -> Value {
    let mut sizes = Vec::new();
    collect_text_sizes(&item, &mut sizes);
    if let Some(share) = share_of_each(sizes) {
        cut_texts(&mut item, share);
        if let Some(fields) = item.as_object_mut() {
            fields.insert(CUT_OFF_FIELD.to_owned(), json!(true));
        }
    }
    item
}

/// Adds how many bytes each text in `value` takes as JSON to `sizes`.
fn collect_text_sizes(value: &Value, sizes: &mut Vec<usize>) {
    match value {
        Value::String(text) => sizes.push(text.chars().map(json_size_of).sum()),
        Value::Array(items) => items.iter().for_each(|item| collect_text_sizes(item, sizes)),
        Value::Object(fields) => fields.values().for_each(|field| collect_text_sizes(field, sizes)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Returns the most bytes that each text may take so that texts of `sizes` take at most [`MAXIMUM_CUT_SIZE`] together, or `None` when they do as they are.
fn share_of_each(mut sizes: Vec<usize>) -> Option<usize> {
    sizes.sort_unstable();
    let mut room = MAXIMUM_CUT_SIZE;
    for (index, size) in sizes.iter().enumerate() {
        let share = room.checked_div(sizes.len().saturating_sub(index))?;
        if *size > share {
            return Some(share);
        }
        room = room.saturating_sub(*size);
    }
    None
}

/// Cuts every text in `value` off where it takes more than `share` bytes as JSON.
fn cut_texts(value: &mut Value, share: usize) {
    match value {
        Value::String(text) => {
            let mut size = 0_usize;
            let end = text.char_indices().find_map(|(position, character)| {
                size = size.saturating_add(json_size_of(character));
                (size > share).then_some(position)
            });
            if let Some(end) = end {
                text.truncate(end);
                text.shrink_to_fit();
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| cut_texts(item, share)),
        Value::Object(fields) => fields.values_mut().for_each(|field| cut_texts(field, share)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Returns how many bytes `character` takes inside of a text as JSON.
const fn json_size_of(character: char) -> usize {
    match character {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' => 6,
        _ => character.len_utf8(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/state_item.rs"]
mod tests;
