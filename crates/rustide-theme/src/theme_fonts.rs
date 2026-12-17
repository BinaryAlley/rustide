//! The [`ThemeFonts`] type.

use crate::LogicalPixels;

/// The fonts of a theme.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeFonts {
    /// The font family of menus, tool windows and the status bar.
    pub user_interface_family: &'static str,
    /// The size of user interface text.
    pub user_interface_size: LogicalPixels,
}
