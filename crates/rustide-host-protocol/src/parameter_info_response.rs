//! The [`ParameterInfoResponse`] type.

use crate::{DescriptionPart, RequestId, Utf16Offset};

/// Answers a [`crate::ParameterInfoRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterInfoResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ParameterInfoOutcome,
}

/// How a [`crate::ParameterInfoRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ParameterInfoOutcome {
    /// The host looked at the position.
    Described {
        /// The call, or `None` where there is none, or none that is known.
        call: Option<DescribedCall>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    Cancelled,
    /// The call could not be described.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A call and everything that it could mean (PARAMINFO-014).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribedCall {
    /// Where the called expression begins.
    pub start: Utf16Offset,
    /// Where the opening bracket is.
    pub open: Utf16Offset,
    /// Whether it is an attribute, in which `Name = value` is no argument of the constructor.
    pub is_attribute: bool,
    /// The index of the overload that a finished call calls, or `None` when that is not known.
    pub called: Option<u32>,
    /// The overloads in the order in which they are shown, at least one.
    pub overloads: Vec<DescribedOverload>,
}

/// One overload of a [`DescribedCall`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribedOverload {
    /// The signature up to its first parameter, with the opening bracket.
    pub before_parameters: Vec<DescriptionPart>,
    /// The parameters.
    pub parameters: Vec<DescribedParameter>,
    /// The signature behind its last parameter, with the closing bracket.
    pub after_parameters: Vec<DescriptionPart>,
    /// The summary of its documentation, empty when it has none.
    pub documentation: Vec<DescriptionPart>,
}

/// One parameter of a [`DescribedOverload`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribedParameter {
    /// Its name, as a named argument writes it.
    pub name: String,
    /// How the signature shows it, with its type, and in square brackets with its default when it may be left out.
    pub parts: Vec<DescriptionPart>,
    /// Whether it takes all arguments from its place on (`params`).
    pub takes_rest: bool,
    /// What the documentation says about it, empty when that says nothing.
    pub documentation: Vec<DescriptionPart>,
}

#[cfg(test)]
#[path = "../tests/unit/parameter_info_response.rs"]
mod tests;
