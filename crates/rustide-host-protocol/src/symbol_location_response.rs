//! The [`SymbolLocationResponse`] type.

use crate::{DescriptionPart, RequestId};

/// Answers a [`crate::SymbolLocationRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SymbolLocationResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: SymbolLocationOutcome,
}

/// How a [`crate::SymbolLocationRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SymbolLocationOutcome {
    /// The places were found.
    Completed {
        /// The short name of the symbol at the position, empty when there is none.
        symbol: String,
        /// The places, in order; none where there is no symbol at the position or it has no such place in source.
        locations: Vec<SymbolLocation>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The places could not be found.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A place in a source file that a symbol is at.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SymbolLocation {
    /// The absolute path of the file.
    pub path: String,
    /// The line where the name begins, counted from 1.
    pub start_line: u32,
    /// The column where the name begins, counted from 1 in UTF-16 code units.
    pub start_column: u32,
    /// The line behind the last character of the name, counted from 1.
    pub end_line: u32,
    /// The column behind the last character of the name, counted from 1 in UTF-16 code units.
    pub end_column: u32,
    /// The declaration's label shown in the results list, such as `class EntityId<TId>`, as the parts it is colored by, in reading order.
    pub code: Vec<DescriptionPart>,
}

#[cfg(test)]
#[path = "../tests/unit/symbol_location_response.rs"]
mod tests;
