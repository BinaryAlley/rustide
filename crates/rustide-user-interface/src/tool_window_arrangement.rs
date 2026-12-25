//! The [`ToolWindowArrangement`] type.

use crate::ToolWindowId;

/// An arrangement of tool windows that a feature has for a time of its own, such as a debugging session (DOCK-064). A feature has a `static` for each of its
/// arrangements, as it has for its settings.
///
/// An arrangement is where all tool windows are: which are open, docked, floating, tabs of one group or hidden at an edge, their sizes, and the selected tab of
/// each group. Documents and toolbars are no part of it.
///
/// The feature says when its time begins, with [`crate::DockingService::use_arrangement`], and when it is over, with
/// [`crate::DockingService::leave_arrangement`]. It can rely on this:
///
/// - The first time, the arrangement is a copy of the one that is there, with the windows of [`Self::opens`] open. After that it is what the user left in it,
///   also after a restart. What the user changes in it changes no other arrangement, and Reset Window Layout puts back only the one in force.
/// - One arrangement is in force at a time. Using the one that is in force and leaving one that is not do nothing, so a feature need not remember what it has
///   said. When another feature uses its own meanwhile, that one takes its place, and leaving it goes back to the usual one.
/// - The user goes on working where they are if that is open in both arrangements, and in the active document otherwise.
/// - No window is closed by the user when an arrangement goes, so [`crate::DockingEvent::Closed`] is not emitted, as for Reset Window Layout.
/// - Rustide starts with the usual arrangement. Nothing is read from the disk or written to it by the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolWindowArrangement {
    /// Its name, which no other one has, such as `debugging`. The arrangement is kept under it from one run to the next, so it never changes.
    pub name: &'static str,
    /// The tool windows that are open in it at first and after Reset Window Layout, whatever the user has closed before, each at its place and behind the tab
    /// in view there. Those that nobody has registered are left out, because the feature that they belong to may not be there.
    pub opens: &'static [ToolWindowId],
}
