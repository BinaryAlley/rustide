//! The [`ReferencesFoundNotification`] type.

use crate::{CompletionEntryKind, DescriptionPart, RequestId};

/// Tells a batch of what a [`crate::FindReferencesRequest`] has found, at most 200 places (FINDREF-025, FINDREF-026).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferencesFoundNotification {
    /// The request the batch belongs to.
    pub request_id: RequestId,
    /// The definitions that were not told before and that places from now on belong to.
    pub definitions: Vec<ReferenceDefinition>,
    /// The places, in the order in which they were found.
    pub places: Vec<ReferencePlace>,
}

/// A symbol whose uses are told.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferenceDefinition {
    /// What its places call it: the definitions of a request are counted from 0, in the order in which they are told.
    pub number: u32,
    /// Its label, such as `string Basket.Label { get; set; }`, as the parts it is colored by, in reading order.
    pub code: Vec<DescriptionPart>,
    /// The kind of symbol, for its icon.
    pub icon: CompletionEntryKind,
    /// The absolute path of the file that declares it, or `None` for a symbol of a library.
    pub path: Option<String>,
    /// The line where its name begins there, counted from 1.
    pub line: Option<u32>,
    /// The column where its name begins there, counted from 1 in UTF-16 code units.
    pub column: Option<u32>,
}

/// A place in a source file that uses a symbol.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferencePlace {
    /// The [`ReferenceDefinition::number`] of the symbol it uses.
    pub definition: u32,
    /// The name of the project it is in, with the target framework behind it where the project has several.
    pub project: String,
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
    /// How it uses the symbol.
    pub kind: ReferenceKind,
    /// The line of code without the white space at its beginning, or of a long line the part around the name, as the parts it is colored by, in reading order.
    pub code: Vec<DescriptionPart>,
    /// Where the name begins in the code, in UTF-16 code units.
    pub code_start: u32,
    /// Where the name ends in the code, in UTF-16 code units.
    pub code_end: u32,
}

/// How a place uses a symbol (FINDREF-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceKind {
    /// Its value is read, or it is called.
    Read,
    /// It is set.
    Write,
    /// It is read and set at once.
    ReadWrite,
    /// An object of it is created.
    Constructor,
    /// Only its name is used, as in a `nameof`.
    Name,
    /// Any other use, such as the type of a variable.
    Other,
}

#[cfg(test)]
#[path = "../tests/unit/references_found_notification.rs"]
mod tests;
