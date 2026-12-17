//! The [`SelectionMode`] type.

/// Whether moving the caret moves the selection with it or extends the selection, as Shift does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    /// The selection collapses to the caret, which moves.
    Move,
    /// The anchor stays and the selection grows or shrinks to the caret.
    Extend,
}
