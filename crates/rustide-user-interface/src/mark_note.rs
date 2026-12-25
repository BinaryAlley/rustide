//! The [`MarkNote`] and [`NoteWindow`] types.

use gpui::{AnyView, SharedString};
use rustide_commands::CommandId;

/// A small icon behind the line in which a mark ends, with a window that can point at it: the extension point for a feature that has something to tell of a
/// marked statement, such as the exception that was thrown there (DEBUGRUN-060).
///
/// # What a feature provides
///
/// - The note, which it gives to the marks of its kind with [`crate::TextSurface::set_mark_note`], or to the pause of the debugged program with
///   [`crate::DebugService::set_pause_note`]: then whoever marks the statement of the pause puts it there.
/// - A command for a click on the icon (AGENTS.md rule 22).
/// - While the window is open, the view that draws it with its border and its size. Without it the icon stands alone.
///
/// # What it gets
///
/// - The icon behind the end of the line, before the words of [`crate::MarkWords`]. It moves with the text, and a collapsed line shows none.
/// - The window below the line, or above it without room below, over the pane that has the focus, with a tip that leads to the icon. It goes out of view with
///   the line, unless it is pinned. It takes the pointer from the text beneath it.
/// - A key context in the text while the window is open, for the key that closes it. It is the outermost: what else is open in the text takes its keys first.
///
/// # What it may rely on
///
/// The keyboard focus stays in the text. Taking the marks away takes the note away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkNote {
    /// The name of the icon.
    pub icon: &'static str,
    /// The tooltip of the icon.
    pub tooltip: SharedString,
    /// The command that a click on the icon runs.
    pub command: CommandId,
    /// The window, while it is open.
    pub popup: Option<NoteWindow>,
}

/// The open window of a [`MarkNote`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteWindow {
    /// What draws the window. It redraws itself when what it shows changes.
    pub view: AnyView,
    /// Whether the window stays in view when its line is scrolled out of it.
    pub is_pinned: bool,
    /// The key context that the text has while the window is open.
    pub key_context: &'static str,
}
