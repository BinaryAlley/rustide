//! The [`ImageDescription`] type and the layers of an image.

use serde_json::Value;

use crate::{
    clean_text::{LINE_LIMIT, clean_line},
    container_description::{described_object, labels_table},
    detail_table::DetailTable,
    engine_json::{parse_objects, text_of},
    error::EngineError,
};

/// What the client says about one image, as the tables of the detail tabs (CONTAINERS-013). Every text is cleaned (CONTAINERS-113).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ImageDescription {
    /// The labels, sorted by name: name and value (CONTAINERS-041).
    pub(crate) labels: DetailTable,
    /// The lines of the description as the client printed it, indented by two spaces (CONTAINERS-044).
    pub(crate) details: DetailTable,
}

impl ImageDescription {
    /// Returns the description that the client printed as `output`: a list with one object, or the object alone.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotUnderstood`] when the output is no such JSON.
    pub(crate) fn parse(output: &[u8]) -> Result<Self, EngineError> {
        let (object, details) = described_object(output)?;
        Ok(Self { labels: labels_table(object.get("Config").and_then(Value::as_object)), details })
    }
}

/// Returns the layers that the client printed as `output`, the history of an image with the newest step first: a row for each step with its number, counted
/// from 0 for the oldest, the command that made it on one line, and its size (CONTAINERS-045).
///
/// # Errors
///
/// Returns [`EngineError::NotUnderstood`] when the output has lines and none of them is an object.
pub(crate) fn parse_layers(output: &[u8]) -> Result<DetailTable, EngineError> {
    let steps = parse_objects(output)?;
    let rows = steps
        .iter()
        .rev()
        .enumerate()
        .map(|(number, step)| {
            let cell = |name: &str| text_of(step, &[name]).map(|text| clean_line(text, LINE_LIMIT)).unwrap_or_default();
            vec![number.to_string(), cell("CreatedBy"), cell("Size")]
        })
        .collect();
    Ok(DetailTable::of_first(rows))
}

#[cfg(test)]
#[path = "../tests/unit/image_description.rs"]
mod tests;
