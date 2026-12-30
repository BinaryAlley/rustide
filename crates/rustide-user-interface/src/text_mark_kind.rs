//! The [`TextMarkKind`] type.

use rustide_theme::{ThemeColor, ThemeColors};

use crate::MarkBorder;

/// Reads a color of the theme.
type ColorToken = fn(&ThemeColors) -> ThemeColor;

/// A kind of marks in a text, with its look. A feature has a `static` for each of its kinds, as it has for its settings.
#[derive(Debug, Clone, Copy)]
pub struct TextMarkKind {
    /// Its name, which no other kind has, such as `quick-find.match`.
    pub id: &'static str,
    /// Its place among the kinds: where marks cover each other, those with the higher number are drawn over the others, behind the text and in the scroll bar
    /// alike. So the selected match, which is one of the matches too, needs a kind of its own with a higher number. Behind the text all marks lie over the
    /// fill of the selection. Those below 10 are for the marks that the editor itself makes, which lie under those of features.
    pub order: u32,
    /// The theme token of the fill behind the text, such as [`ThemeColors::find_match`]. An empty mark is a line as thin as the caret.
    pub fill: ColorToken,
    /// The theme token of a border of 1 px inside the edges of the fill, such as [`ThemeColors::symbol_reference_border`], or `None` when it has none.
    pub border: Option<MarkBorder<ColorToken>>,
    /// The theme token of its marks in the vertical scroll bar, such as [`ThemeColors::find_match_scroll_bar`], or `None` when it has none there.
    pub scroll_bar: Option<ColorToken>,
    /// The theme token of the text over the fill, such as [`ThemeColors::next_statement_text`], for a fill on which the colors of code cannot be read; `None`
    /// when the text keeps its own colors. Where kinds with such a color cover each other, the text has that of the one drawn last.
    pub text: Option<ColorToken>,
    /// The name of the icon that stands in the margin beside the line in which a mark begins, such as the arrow of the next statement; `None` when it has
    /// none. Icons of several kinds in one line lie over each other in the order of the kinds. A view without such a margin shows none.
    pub margin_icon: Option<&'static str>,
    /// The bar beside each line in which a mark begins, for kinds that say something about whole lines, such as whether they ran; `None` when it has none.
    pub line_bar: Option<LineBar>,
}

/// The bar that a [`TextMarkKind`] has beside each line in which one of its marks begins (COVERAGE-020, COVERAGE-021). A kind with one is not drawn behind the
/// text, so its fill is transparent. A line has one bar: that of the kind with the highest order.
#[derive(Debug, Clone, Copy)]
pub struct LineBar {
    /// The theme token of the bar in the middle of the margin left of the line numbers, under the icons there and as high as the line, such as
    /// [`ThemeColors::coverage_covered`], or `None` when it has none there. A view without such a margin shows none.
    pub margin: Option<ColorToken>,
    /// The theme token of its small marks in the vertical scroll bar, in a column of their own right of the change marks, or `None` when it has none there.
    pub scroll_bar: Option<ColorToken>,
}
