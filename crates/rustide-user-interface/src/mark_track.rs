//! The [`MarkTrack`] type.

/// The part of a vertical scroll bar that the marks of features are in, from that of the first row to that of the last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkTrack {
    /// How far below the top of the bar it begins.
    pub top: f32,
    /// Its height.
    pub height: f32,
    /// The height of a mark.
    pub mark_height: f32,
    /// The height of the mark of a line in the column for [`crate::LineBar::scroll_bar`].
    pub line_mark_height: f32,
    /// How high a hint between the rows is, in heights of a row.
    pub hint_height: f32,
}
