//! The [`SymbolLocationRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host where the symbol at a position of an open document is declared, what it is based on, or what implements it
/// (GODEF-010).
///
/// The host answers with one [`crate::SymbolLocationResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SymbolLocationRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// A place in the name or directly behind it.
    pub position: Utf16Offset,
    /// Which places to find for the symbol there.
    pub relation: SymbolRelation,
}

/// Which places to find for the symbol at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SymbolRelation {
    /// Where it is declared (GODEF-002).
    Definition,
    /// The base type, base member or interface member it stands on (GODEF-003).
    Base,
    /// What implements, overrides or derives from it (GODEF-004).
    Implementation,
}

#[cfg(test)]
#[path = "../tests/unit/symbol_location_request.rs"]
mod tests;
