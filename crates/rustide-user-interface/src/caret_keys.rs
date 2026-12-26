//! What the keys of the editor for moving do in a text that is read, such as that of the Output window (OUTPUT-030).

use gpui::Keystroke;
use rustide_editor::{DisplayRow, Movement};

/// What a key does with the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    /// It moves the caret.
    Move {
        /// Where the caret goes.
        movement: Movement,
        /// Whether what it passes is selected.
        extends: bool,
    },
    /// It scrolls by this many rows down and leaves the caret where it is.
    Scroll(i8),
    /// It is Enter, which opens the place that the caret's line of an output names (OUTPUT-050).
    Open,
}

/// The rows that can be seen whole, which the keys for pages go by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleRows {
    /// The first one.
    pub first: usize,
    /// How many there are.
    pub count: usize,
}

/// Returns what `keystroke` does while `visible` are the rows on the screen, or `None` when the text has no use for it, as for every key that would change a
/// text.
pub fn text_key(keystroke: &Keystroke, visible: VisibleRows) -> Option<TextKey> {
    let modifiers = keystroke.modifiers;
    if modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    let page = visible.count.saturating_sub(1).max(1);
    let last = visible.first.saturating_add(visible.count).saturating_sub(1);
    let extends = modifiers.shift;
    let movement = match (keystroke.key.as_str(), modifiers.control) {
        ("up", true) if !extends => return Some(TextKey::Scroll(-1)),
        ("down", true) if !extends => return Some(TextKey::Scroll(1)),
        ("enter", false) if !extends => return Some(TextKey::Open),
        ("left", false) => Movement::Left,
        ("left", true) => Movement::WordLeft,
        ("right", false) => Movement::Right,
        ("right", true) => Movement::WordRight,
        ("up", false) => Movement::Up,
        ("down", false) => Movement::Down,
        ("pageup", false) => Movement::PageUp(page),
        ("pageup", true) => Movement::Row(DisplayRow::new(visible.first)),
        ("pagedown", false) => Movement::PageDown(page),
        ("pagedown", true) => Movement::Row(DisplayRow::new(last)),
        ("home", false) => Movement::LineStart,
        ("home", true) => Movement::DocumentStart,
        ("end", false) => Movement::LineEnd,
        ("end", true) => Movement::DocumentEnd,
        _ => return None,
    };
    Some(TextKey::Move { movement, extends })
}

#[cfg(test)]
#[path = "../tests/unit/caret_keys.rs"]
mod tests;
