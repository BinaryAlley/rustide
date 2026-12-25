//! The [`DefaultPlace`] type.

use crate::{DockSide, GroupPlace, ToolWindowId};

/// Where a tool window is the first time it is shown, and after Reset Window Layout (DOCK-036).
///
/// A feature chooses one when it registers its window ([`crate::register_tool_window`]), and the user can move the window anywhere afterwards. The place says
/// three things:
///
/// - Whether the window is open at the start and after Reset Window Layout: a docked one is, unless it is registered
///   [`crate::RegisteredToolWindow::closed_at_first`], and a floating one is not.
/// - Where it goes when it is shown while the layout does not have it.
/// - Where Dock puts it when it floats and no docked place is known that it left (DOCK-023).
///
/// The order in which features register changes nothing, and a feature may name the window of another one that is not there. Only the order of several windows
/// that name the same one is left open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultPlace {
    /// A pane of its own along an edge of the main window.
    Edge(DockSide),
    /// A pane of its own between the documents, with what is below them, and the panes along an edge of the main window (DIAGTOOLS-010).
    BesideDocuments(DockSide),
    /// The pane below the documents, which the panes at the sides do not give way to (BUILDBASE-002). The windows there are the tabs of one group, whose
    /// order is that of their [`GroupPlace`]s, whichever feature registers first, and the first of them is selected.
    BelowDocuments(GroupPlace),
    /// The last tab of the group of another tool window, which stays in front (DOCK-046). When that one is docked nowhere, because it floats, is auto-hidden or
    /// is not registered, the window gets a pane of its own at the right of the main window. It goes to the other one when that is registered later.
    TabAfter(ToolWindowId),
    /// A window of its own. It is closed until it is shown for the first time, and Reset Window Layout closes it again (DOCK-023). Once the user has moved or
    /// resized it, it comes back there when it is shown again.
    Floating {
        /// The width of the window, in logical pixels.
        width: u32,
        /// The height of the window, in logical pixels.
        height: u32,
        /// The tool window that it goes to when it is docked without having been docked before, by the same rule as [`Self::TabAfter`], but in front, because
        /// the user just docked it.
        dock_beside: ToolWindowId,
    },
}

impl From<DockSide> for DefaultPlace {
    fn from(side: DockSide) -> Self {
        Self::Edge(side)
    }
}
