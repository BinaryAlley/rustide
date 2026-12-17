//! Labels drawn a quarter turn round, for the auto-hide tabs along the left and right edges (DOCK-012, DOCK-039).
//! gpui draws text only upright, so the label is an SVG whose text is turned, drawn with the system fonts.

use std::fmt::Write as _;

/// Which way a vertical label is turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelTurn {
    /// A quarter turn clockwise: it reads top to bottom, the letter tops facing right.
    Clockwise,
    /// A quarter turn counterclockwise: it reads bottom to top, the letter tops facing left.
    Counterclockwise,
}

/// A label turned a quarter turn, in a box `thickness` wide and `length` tall.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VerticalLabel<'text> {
    /// The text.
    pub text: &'text str,
    /// The box's height: the length of the text.
    pub length: f32,
    /// The box's width, across the text.
    pub thickness: f32,
    /// How far the baseline is from the box's side the letters stand on: the left side when turned clockwise, the
    /// right side when turned counterclockwise.
    pub baseline: f32,
    /// The font family.
    pub family: &'text str,
    /// The font size.
    pub size: f32,
    /// Which way it is turned.
    pub turn: LabelTurn,
}

impl VerticalLabel<'_> {
    /// Returns the SVG document of the label, black on transparent: the caller colors it.
    pub(crate) fn to_svg(&self) -> String {
        let transform = match self.turn {
            LabelTurn::Clockwise => format!("translate({} 0) rotate(90)", self.baseline),
            LabelTurn::Counterclockwise => format!("translate({} {}) rotate(-90)", self.thickness - self.baseline, self.length),
        };
        let mut text = String::with_capacity(self.text.len());
        for character in self.text.chars() {
            match character {
                '&' => text.push_str("&amp;"),
                '<' => text.push_str("&lt;"),
                '>' => text.push_str("&gt;"),
                '"' => text.push_str("&quot;"),
                other => text.push(other),
            }
        }
        let mut svg = String::new();
        let written = write!(
            svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{thickness}" height="{length}" viewBox="0 0 {thickness} {length}"><text transform="{transform}" font-family="{family}, sans-serif" font-size="{size}" fill="black">{text}</text></svg>"#,
            thickness = self.thickness,
            length = self.length,
            family = self.family,
            size = self.size,
        );
        debug_assert!(written.is_ok(), "writing to a string cannot fail");
        svg
    }
}

#[cfg(test)]
#[path = "../tests/unit/vertical_label.rs"]
mod tests;
