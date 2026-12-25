//! The [`ExceptionFilterOption`] type.

use crate::ExceptionSelection;

/// An occasion at which the debugger pauses the program for an exception, with the types that it pauses at, as the protocol writes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExceptionFilterOption {
    /// The debugger's name of the occasion.
    pub filter_id: String,
    /// The names of the types, with a space between two of them, and an exclamation mark before the first one when every other type is meant. Without it every
    /// type is meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

impl ExceptionFilterOption {
    /// Returns the option that makes the debugger pause on the occasion `filter_id` at the types of `selection`, or `None` when these are none.
    pub(crate) fn of(filter_id: &str, selection: &ExceptionSelection) -> Option<Self> {
        let condition = match selection {
            ExceptionSelection::None => return None,
            ExceptionSelection::All => None,
            ExceptionSelection::Only(names) if names.is_empty() => return None,
            ExceptionSelection::Only(names) => Some(names.join(" ")),
            ExceptionSelection::AllBut(names) => (!names.is_empty()).then(|| format!("!{}", names.join(" "))),
        };
        Some(Self { filter_id: filter_id.to_owned(), condition })
    }
}
