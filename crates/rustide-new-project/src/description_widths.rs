//! The [`DescriptionWidths`] type.

use gpui::{Pixels, px};

use crate::kind_rows::KindRows;

/// How wide the descriptions of the kinds are. Each is measured once, however often the list is drawn or something else is searched for.
#[derive(Debug, Default)]
pub(crate) struct DescriptionWidths {
    /// The rows that were asked about last.
    rows: KindRows,
    /// The font that they were measured in, with its size.
    font: Option<(&'static str, Pixels)>,
    /// The width of the description of each kind, by its key, once it was measured.
    widths: Vec<Option<Pixels>>,
    /// The widest one of those rows.
    widest: Pixels,
}

impl DescriptionWidths {
    /// Returns the width of the widest description among the rows that `rows` shows, in `font`. `measure` returns how wide a text is.
    pub(crate) fn widest(&mut self, rows: &KindRows, font: (&'static str, Pixels), mut measure: impl FnMut(&str) -> Pixels) -> Pixels {
        let is_same_font = self.font == Some(font);
        if is_same_font && self.rows.is_clone_of(rows) {
            return self.widest;
        }
        if !is_same_font || !self.rows.has_kinds_of(rows) {
            self.widths.clear();
        }
        let mut widest = px(0.0);
        for key in rows.shown_keys().iter().copied() {
            let Some(row) = rows.row(key) else { continue };
            if self.widths.len() <= key {
                self.widths.resize(key + 1, None);
            }
            let Some(known) = self.widths.get_mut(key) else { continue };
            widest = widest.max(*known.get_or_insert_with(|| measure(&row.description)));
        }
        self.rows = rows.clone();
        self.font = Some(font);
        self.widest = widest;
        widest
    }
}

#[cfg(test)]
#[path = "../tests/unit/description_widths.rs"]
mod tests;
