//! The [`DialogKey`] type, and going around the controls of a dialog.

use gpui::{App, FocusHandle, KeyDownEvent, Window};

/// What a key press means in every dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKey {
    /// Enter: presses the focused button, or the default one.
    Confirm,
    /// Space: presses the focused button.
    Press,
    /// Esc: closes the dialog without doing anything.
    GiveUp,
    /// Tab: the focus goes on to the next control.
    NextControl,
    /// Shift+Tab: the focus goes back to the previous control.
    PreviousControl,
}

impl DialogKey {
    /// Returns what `event` means, or `None` when it is a key of the focused control or no key of the dialog at all. A key that is held down closes no
    /// dialog: it may have been down when the dialog opened, and nobody has read that yet (QUESTION-026).
    pub fn of(event: &KeyDownEvent) -> Option<Self> {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return None;
        }
        match (event.keystroke.key.as_str(), modifiers.shift) {
            ("tab", false) => Some(Self::NextControl),
            ("tab", true) => Some(Self::PreviousControl),
            ("enter", false) if !event.is_held => Some(Self::Confirm),
            ("space", false) if !event.is_held => Some(Self::Press),
            ("escape", false) if !event.is_held => Some(Self::GiveUp),
            _ => None,
        }
    }
}

/// Moves the focus from the one of `controls` that has it to the next, or to the previous one unless `is_forward`, and from either end to the other. When none
/// of them has it, it goes to the first or the last.
pub fn move_focus(controls: &[FocusHandle], is_forward: bool, window: &mut Window, app: &mut App) {
    let focused = controls.iter().position(|control| control.is_focused(window));
    let target = match (focused, is_forward) {
        (Some(index), true) => controls.get(index + 1).or_else(|| controls.first()),
        (Some(index), false) => index.checked_sub(1).and_then(|previous| controls.get(previous)).or_else(|| controls.last()),
        (None, true) => controls.first(),
        (None, false) => controls.last(),
    };
    if let Some(target) = target {
        window.focus(target, app);
    }
}

#[cfg(test)]
#[path = "../tests/unit/dialog_key.rs"]
mod tests;
