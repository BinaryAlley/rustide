//! The errors of this crate.

/// Why a docking layout change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DockingError {
    /// No tool window with this identifier is in the layout or registered.
    #[error("no tool window is called {id}")]
    UnknownToolWindow {
        /// The identifier.
        id: String,
    },
    /// No tab group has this number.
    #[error("no tab group has the number {group}")]
    UnknownGroup {
        /// The group's number.
        group: u32,
    },
    /// The tool window floats, so it cannot be auto-hidden (DOCK-010: a floating window has no pin).
    #[error("the tool window {id} is floating and cannot be auto-hidden")]
    NotDocked {
        /// The tool window's identifier.
        id: String,
    },
    /// A dock target written as text cannot be read.
    #[error("{text} is not a dock target; write edge:<side>, group:<number>:center, group:<number>:inside:<side> or group:<number>:outside:<side>")]
    InvalidTarget {
        /// The text.
        text: String,
    },
    /// A split path does not lead to a split with a child after the given index.
    #[error("there is no splitter {index} in the split at {path}")]
    UnknownSplitter {
        /// The split's path, child indexes from the root separated by `/`.
        path: String,
        /// The index of the child before the splitter.
        index: usize,
    },
}

/// Why a document well change cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    /// No document with this path is open.
    #[error("no open document has the path {path}")]
    NotOpen {
        /// The path.
        path: String,
    },
    /// The command acts on the active document, and no document is open.
    #[error("no document is open")]
    NoDocument,
    /// No registered document editor can open the file.
    #[error("no editor in Rustide can open {path} yet")]
    NoEditor {
        /// The file's path.
        path: String,
    },
    /// A tab cannot move to this index: there are not that many tabs.
    #[error("tab index {index} is past the last tab; {count} documents are open")]
    TabIndexOutOfRange {
        /// The rejected index.
        index: usize,
        /// How many documents are open.
        count: usize,
    },
}
