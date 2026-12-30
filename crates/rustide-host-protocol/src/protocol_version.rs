//! The [`PROTOCOL_VERSION`] constant.

/// The version of the protocol this crate defines. It changes whenever a message changes in a way an older peer would
/// misread, and the frontend refuses a host that reports another version.
pub const PROTOCOL_VERSION: u32 = 39;

#[cfg(test)]
#[path = "../tests/unit/protocol_version.rs"]
mod tests;
