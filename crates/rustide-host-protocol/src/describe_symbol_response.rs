//! The [`DescribeSymbolResponse`] type.

use crate::{CompletionEntryKind, DescriptionPart, EntryAccessibility, RequestId, Utf16Offset};

/// Answers a [`crate::DescribeSymbolRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribeSymbolResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: DescribeSymbolOutcome,
}

/// How a [`crate::DescribeSymbolRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DescribeSymbolOutcome {
    /// The host looked at the position.
    Described {
        /// What is known, or `None` where there is nothing to describe.
        description: Option<SymbolDescription>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The description could not be made.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// What is known about a name (SYMINFO-041).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SymbolDescription {
    /// Where the name begins.
    pub start: Utf16Offset,
    /// Where it ends.
    pub end: Utf16Offset,
    /// What the symbol is, or `None` when that is not known.
    pub entry_kind: Option<CompletionEntryKind>,
    /// Who may use it; `None` for what has no accessibility, such as a local.
    pub accessibility: Option<EntryAccessibility>,
    /// The parts of the description, in the order in which they are shown.
    pub sections: Vec<DescriptionSection>,
}

/// A part of a [`SymbolDescription`], which begins on a line of its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescriptionSection {
    /// What it tells.
    pub kind: DescriptionSectionKind,
    /// The text, in order, with no line breaks at its beginning or end.
    pub parts: Vec<DescriptionPart>,
}

/// What a [`DescriptionSection`] tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DescriptionSectionKind {
    /// What the symbol is and how it is declared.
    Signature,
    /// The summary of its documentation, or a parameter's own text.
    Documentation,
    /// The remarks of its documentation.
    Remarks,
    /// Anything else, such as what it returns or whether it may be null.
    More,
}

#[cfg(test)]
#[path = "../tests/unit/describe_symbol_response.rs"]
mod tests;
