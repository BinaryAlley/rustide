//! The [`ThemeFonts`] type.

use crate::LogicalPixels;

/// The fonts of a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeFonts {
    /// The font family of menus, tool windows and the status bar.
    pub user_interface_family: &'static str,
    /// The size of user interface text.
    pub user_interface_size: LogicalPixels,
    /// The weight of the active document tab's title, on the scale where 400 is regular and 700 is bold (operator).
    pub active_document_tab_weight: f32,
    /// The font family of the text editor.
    pub editor_family: &'static str,
    /// The families to try, in order, when the editor family is not installed.
    pub editor_fallback_families: &'static [&'static str],
    /// The size of editor text at 100% zoom.
    pub editor_size: LogicalPixels,
    /// The size of the user interface font in the heading of a dialog that is as large as a window of its own (NEWPROJ-001).
    pub dialog_heading_size: LogicalPixels,
    /// The size of the user interface font in the line below that heading which says what the page is about (NEWPROJ-020).
    pub dialog_subheading_size: LogicalPixels,
    /// The size of the user interface font in reference hints at 100% zoom, about three quarters of the editor's size (REFHINT-003).
    pub reference_hint_size: LogicalPixels,
    /// The size of the user interface font in what stands behind a line of code, at 100% zoom (THEMEDARK-620).
    pub line_note_size: LogicalPixels,
}
