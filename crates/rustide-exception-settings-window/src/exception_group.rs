//! The [`ExceptionGroup`] type and the groups that the window shows.

use crate::runtime_exceptions::RUNTIME_EXCEPTION_TYPES;

/// The exceptions of the .NET runtime, the only group that the debugger knows (DEBUGRUN-064).
pub(crate) const RUNTIME_GROUP: &ExceptionGroup = &ExceptionGroup { id: "dotnet", name: ".NET Runtime Exceptions", types: RUNTIME_EXCEPTION_TYPES };

/// The groups of the window, top down.
pub(crate) const GROUPS: [&ExceptionGroup; 1] = [RUNTIME_GROUP];

/// The exceptions of one platform, which are together under one row.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExceptionGroup {
    /// What commands, states and the settings call the group.
    pub(crate) id: &'static str,
    /// What its row says.
    pub(crate) name: &'static str,
    /// The full names of the types that are listed until the user changes the list, in the order of their characters.
    pub(crate) types: &'static [&'static str],
}

impl ExceptionGroup {
    /// Returns whether the type `name` is one of those listed until the user changes the list.
    pub(crate) fn has_by_default(&self, name: &str) -> bool {
        self.types.binary_search(&name).is_ok()
    }
}
