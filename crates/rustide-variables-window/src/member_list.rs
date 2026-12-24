//! The [`MemberList`] type.

use std::collections::HashMap;

use crate::node_numbers::NodeId;

/// How many members are fetched at once (VARIABLES-061).
pub(crate) const PART: u32 = 100;

/// The variables of a frame or the members of a value, as far as they are fetched.
#[derive(Debug, Default)]
pub(crate) struct MemberList {
    /// Those that are fetched, in the order of the debugger.
    pub(crate) ids: Vec<NodeId>,
    /// How many of each name are among them.
    pub(crate) names: HashMap<String, u32>,
    /// Whether the debugger has more of them.
    pub(crate) has_more: bool,
    /// Whether the debugger has answered at all.
    pub(crate) is_listed: bool,
    /// Whether it is asked for some of them now.
    pub(crate) is_asked: bool,
    /// Why it did not list them, or not the last part that it was asked for.
    pub(crate) failure: Option<String>,
}

impl MemberList {
    /// Returns how many members are fetched, as the debugger counts.
    pub(crate) fn fetched(&self) -> u32 {
        u32::try_from(self.ids.len()).unwrap_or(u32::MAX)
    }

    /// Returns whether another part has to be fetched so that `parts` parts are there. After a failure nothing is, until the list is forgotten.
    pub(crate) fn needs_more(&self, parts: u32) -> bool {
        !self.is_asked && self.failure.is_none() && (!self.is_listed || (self.has_more && self.fetched() < parts.saturating_mul(PART)))
    }
}
