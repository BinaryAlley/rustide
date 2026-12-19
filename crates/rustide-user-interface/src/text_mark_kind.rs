//! The [`TextMarkKind`] type.

use rustide_theme::{ThemeColor, ThemeColors};

/// A kind of marks in a text, with its look. A feature has a `static` for each of its kinds, as it has for its settings.
#[derive(Debug, Clone, Copy)]
pub struct TextMarkKind {
    /// Its name, which no other kind has, such as `quick-find.match`.
    pub id: &'static str,
    /// Its place among the kinds: where marks cover each other, those with the higher number are drawn over the others, behind the text and in the scroll bar
    /// alike. So the selected match, which is one of the matches too, needs a kind of its own with a higher number. Behind the text all marks lie over the
    /// fill of the selection.
    pub order: u32,
    /// The theme token of the fill behind the text, such as [`ThemeColors::find_match`]. An empty mark is a line as thin as the caret.
    pub fill: fn(&ThemeColors) -> ThemeColor,
    /// The theme token of its marks in the vertical scroll bar, such as [`ThemeColors::find_match_scroll_bar`], or `None` when it has none there.
    pub scroll_bar: Option<fn(&ThemeColors) -> ThemeColor>,
}
