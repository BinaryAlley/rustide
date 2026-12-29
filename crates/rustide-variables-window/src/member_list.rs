//! The [`MemberList`] type.

use std::collections::HashMap;

use crate::{node_numbers::NodeId, watch_lists::WatchPlace};

/// How many members are fetched at once (VARIABLES-061).
pub(crate) const PART: u32 = 100;

/// The variables of a frame or the members of a value, as far as they are fetched.
#[derive(Debug, Default)]
pub(crate) struct MemberList {
    /// Those that are fetched, in the order of the debugger.
    pub(crate) ids: Vec<NodeId>,
    /// How many of each name are among them.
    pub(crate) names: HashMap<String, u32>,
    /// How many parts of them the debugger has given. A part can be shorter than what was asked for (VARIABLES-061).
    pub(crate) parts: u32,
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

    /// Returns whether another part has to be fetched so that `parts` parts are there. After a failure nothing is, until the list is forgotten. A short part
    /// counts as one, because each request can run code of the program.
    pub(crate) fn needs_more(&self, parts: u32) -> bool {
        !self.is_asked && self.failure.is_none() && (!self.is_listed || (self.has_more && self.parts < parts))
    }
}

/// The value whose members the debugger is asked for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MemberOwner {
    /// The value.
    pub(crate) id: NodeId,
    /// The watch that it belongs to; `None` for a variable of the frame or what is inside of one.
    pub(crate) watch: Option<WatchPlace>,
}
