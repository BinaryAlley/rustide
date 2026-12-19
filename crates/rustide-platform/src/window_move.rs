//! The [`WindowMove`] type: what a [`WindowMoveWatch`](crate::WindowMoveWatch) tells.

/// Something that happened while the user moves a window by its title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMove {
    /// The window has moved, or Ctrl was pressed or let go.
    Moved(PointerState),
    /// The user let the window go.
    Ended(PointerState),
    /// The user gave up the move, and the system puts the window back.
    Cancelled,
}

/// The pointer and the key that matter during a move, as they were when it was told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerState {
    /// Where the pointer is from the left of the screen, in physical pixels.
    pub x: i32,
    /// Where the pointer is from the top of the screen, in physical pixels.
    pub y: i32,
    /// Whether Ctrl is held.
    pub is_control_held: bool,
}
