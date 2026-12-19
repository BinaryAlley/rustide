//! The [`DefaultPlace`] type.

use crate::{DockSide, GroupPlace};

/// Where a tool window is docked the first time it is shown, and after Reset Window Layout (DOCK-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultPlace {
    /// A pane of its own along an edge of the main window.
    Edge(DockSide),
    /// The pane below the documents, which the panes at the sides do not give way to (BUILDBASE-002). The windows there are the tabs of one group, whose
    /// order is that of their [`GroupPlace`]s, whichever feature registers first, and the first of them is selected.
    BelowDocuments(GroupPlace),
}

impl From<DockSide> for DefaultPlace {
    fn from(side: DockSide) -> Self {
        Self::Edge(side)
    }
}
