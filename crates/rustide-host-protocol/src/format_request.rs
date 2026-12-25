//! The [`FormatRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for the edits that format code of an open document (FORMAT-019).
///
/// The host answers with one [`crate::FormatResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormatRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text to format.
    pub version: u64,
    /// Which code is formatted.
    pub scope: FormatScope,
    /// What the editor uses for this document.
    pub style: FormatStyle,
}

/// Which code a [`FormatRequest`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FormatScope {
    /// The whole text.
    Document,
    /// The selection.
    Range {
        /// Where it starts.
        start: Utf16Offset,
        /// Where it ends.
        end: Utf16Offset,
    },
    /// The text that was pasted.
    Pasted {
        /// Where it starts.
        start: Utf16Offset,
        /// Where it ends.
        end: Utf16Offset,
    },
    /// What belongs to the character typed last, which the host decides (FORMAT-010).
    Typed {
        /// The character: `;`, `}`, `{`, or a line feed for Enter. The host answers another one as failed.
        character: char,
        /// The offset directly behind it; for Enter the caret's place, behind the indentation of the new line.
        end: Utf16Offset,
    },
}

/// How the editor writes the white space of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormatStyle {
    /// The columns of one level of indentation, from 1 to 64.
    pub indent_size: u32,
    /// The columns from one tab stop to the next, from 1 to 64.
    pub tab_size: u32,
    /// Whether indentation is written with tabs as far as possible.
    pub uses_tabs: bool,
    /// How new lines end.
    pub line_ending: FormatLineEnding,
}

/// How a line that formatting makes ends. On the wire it is the characters themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FormatLineEnding {
    /// A line feed.
    #[serde(rename = "\n")]
    LineFeed,
    /// A carriage return and a line feed.
    #[serde(rename = "\r\n")]
    CarriageReturnLineFeed,
    /// A carriage return.
    #[serde(rename = "\r")]
    CarriageReturn,
}

#[cfg(test)]
#[path = "../tests/unit/format_request.rs"]
mod tests;
