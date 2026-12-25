//! The keys that open a context menu.

use gpui::Keystroke;

/// Returns whether `keystroke` asks for the context menu of what is selected: Shift+F10 or the menu key.
pub fn is_context_menu_key(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    let is_plain = !modifiers.control && !modifiers.alt && !modifiers.platform;
    is_plain && (keystroke.key == "menu" || (keystroke.key == "f10" && modifiers.shift))
}

#[cfg(test)]
#[path = "../tests/unit/context_menu_key.rs"]
mod tests;
