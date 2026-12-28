//! The [`MarkBorder`] type.

/// The border of 1 px inside the edges of a mark, whose color is told by `Color`: as a token of the theme by a [`crate::TextMarkKind`], and as the color itself
/// by [`crate::ColoredMarks`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkBorder<Color> {
    /// A closed line.
    Solid(Color),
    /// A dashed line, such as that of a place in conflict (RENAME-016).
    Dashed(Color),
}

impl<Color> MarkBorder<Color> {
    /// Returns the color.
    pub fn color(self) -> Color {
        match self {
            Self::Solid(color) | Self::Dashed(color) => color,
        }
    }

    /// Returns the same border with the color that `convert` makes of this one.
    pub fn map<Converted>(self, convert: impl FnOnce(Color) -> Converted) -> MarkBorder<Converted> {
        match self {
            Self::Solid(color) => MarkBorder::Solid(convert(color)),
            Self::Dashed(color) => MarkBorder::Dashed(convert(color)),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/mark_border.rs"]
mod tests;
