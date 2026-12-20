//! The [`MenuGeometry`] type: where the rows of a drop-down or context menu go (MENUBAR-009 to MENUBAR-013,
//! CTXMENU-002 to CTXMENU-008).

use rustide_theme::ThemeMetrics;

/// The menu border's width.
const BORDER: f32 = 1.0;

/// The space between the border and the first and last rows.
const VERTICAL_PADDING: f32 = 2.0;

/// The space between the icon column and the labels.
const LABEL_GAP: f32 = 4.0;

/// The kind of one row of a menu, as far as its height goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRowShape {
    /// A row with a label.
    Item,
    /// A separator.
    Separator,
}

/// The size of a menu and the place of its rows and columns, in logical pixels from the menu's top left corner,
/// border included.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuGeometry {
    /// The menu's width, border included.
    pub width: f32,
    /// The menu's height, border included.
    pub height: f32,
    /// Where the labels start.
    pub label_left: f32,
    /// Where the shortcut texts start.
    pub shortcut_left: f32,
    /// The top of each row.
    pub row_tops: Vec<f32>,
}

impl MenuGeometry {
    /// Lays out a menu with rows of `shapes`, whose longest label and longest shortcut text are `longest_label` and
    /// `longest_shortcut` wide.
    pub fn new(shapes: &[MenuRowShape], longest_label: f32, longest_shortcut: f32, metrics: &ThemeMetrics) -> Self {
        let padding = VERTICAL_PADDING * metrics.zoom_factor;
        let label_left = BORDER + metrics.menu_icon_column.get() + LABEL_GAP * metrics.zoom_factor;
        let shortcut_left = label_left + longest_label + metrics.menu_shortcut_gap.get();
        let width = shortcut_left + longest_shortcut + metrics.menu_trailing_space.get() + BORDER;
        let mut row_tops = Vec::with_capacity(shapes.len());
        let mut top = BORDER + padding;
        for shape in shapes {
            row_tops.push(top);
            top += match shape {
                MenuRowShape::Item => metrics.menu_row_height.get(),
                MenuRowShape::Separator => metrics.menu_separator_height.get(),
            };
        }
        Self { width, height: top + padding + BORDER, label_left, shortcut_left, row_tops }
    }
}

#[cfg(test)]
#[path = "../tests/unit/menu_geometry.rs"]
mod tests;
