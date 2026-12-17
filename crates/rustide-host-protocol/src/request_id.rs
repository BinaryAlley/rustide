//! The [`RequestId`] type.

use std::fmt;

/// Identifies a request, so that its response, its notifications and its cancellation can refer to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct RequestId(u64);

impl RequestId {
    /// Creates the identifier `value`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the number that identifies the request.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/request_id.rs"]
mod tests;
