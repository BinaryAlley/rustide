//! The [`DetailsSelection`] type: what is selected of the text of the details (TESTEXP-050).

use gpui::{Pixels, Point, ScrollHandle, SharedString, TextLayout, point, px};
use rustide_user_interface::{LinePlace, LineSelection};

use crate::detail_line::DetailLine;

/// The texts that the details show of one row. What is selected belongs to them: it is gone when the details show anything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownTexts {
    /// The key of the row, or `None` when the details are empty.
    row: Option<u64>,
    /// Each text, and whether it begins a line.
    texts: Vec<(SharedString, bool)>,
}

impl ShownTexts {
    /// Returns the texts of `lines`, which the details show of the row with the key `row`.
    pub(crate) fn new(row: Option<u64>, lines: &[DetailLine]) -> Self {
        let texts = lines.iter().flat_map(|line| line.texts.iter().enumerate().map(|(index, shown)| (shown.text.clone(), index == 0)));
        Self { row, texts: texts.collect() }
    }

    /// Returns what `selection` selects of the texts, or `None` when that is nothing. A space stands between two texts of a line, as they are drawn apart.
    fn selected(&self, selection: LineSelection) -> Option<String> {
        let mut selected = String::new();
        let mut is_first = true;
        for (index, (text, begins_line)) in self.texts.iter().enumerate() {
            let Some((range, _)) = selection.range_in(index, text.len()) else { continue };
            if !is_first {
                selected.push(if *begins_line { '\n' } else { ' ' });
            }
            is_first = false;
            selected.push_str(text.get(range).unwrap_or_default());
        }
        (!selected.is_empty()).then_some(selected)
    }

    /// Returns the selection of all texts, or `None` when there are none.
    fn all(&self) -> Option<LineSelection> {
        let last = self.texts.len().checked_sub(1)?;
        Some(LineSelection { anchor: (0, 0), head: (last, self.texts.last().map_or(0, |(text, _)| text.len())) })
    }
}

/// What is selected of the text of the details, and what the mouse needs to select more.
#[derive(Default)]
pub(crate) struct DetailsSelection {
    /// What is selected, and of which texts.
    selection: Option<(ShownTexts, LineSelection)>,
    /// Whether the mouse is selecting.
    is_dragging: bool,
    /// Where each text was drawn last, and whether it begins a line.
    drawn: Vec<(TextLayout, bool)>,
    /// How far the details are scrolled.
    pub(crate) scroll: ScrollHandle,
}

impl DetailsSelection {
    /// Returns what is selected of `shown`, if these are still the texts it was selected in.
    pub(crate) fn of(&self, shown: &ShownTexts) -> Option<LineSelection> {
        self.selection.as_ref().filter(|(texts, _)| texts == shown).map(|(_, selection)| *selection)
    }

    /// Returns the selected text of `shown`, or `None` when nothing is selected.
    pub(crate) fn text(&self, shown: &ShownTexts) -> Option<String> {
        shown.selected(self.of(shown)?)
    }

    /// Returns whether the mouse is selecting.
    pub(crate) const fn is_dragging(&self) -> bool {
        self.is_dragging
    }

    /// Returns whether there is a selection that other details than those it was made in would end.
    pub(crate) const fn is_empty(&self) -> bool {
        self.selection.is_none()
    }

    /// Selects nothing any more when the details show something else than `shown`.
    pub(crate) fn keep_only_for(&mut self, shown: &ShownTexts) {
        if self.of(shown).is_none() {
            self.selection = None;
            self.is_dragging = false;
        }
    }

    /// Selects all of `shown`. Returns whether there is any text.
    pub(crate) fn select_all(&mut self, shown: ShownTexts) -> bool {
        self.is_dragging = false;
        self.selection = shown.all().map(|all| (shown, all));
        self.selection.is_some()
    }

    /// Takes note of where the texts of `shown` are drawn.
    pub(crate) fn set_drawn(&mut self, layouts: Vec<TextLayout>, shown: &ShownTexts) {
        self.drawn = layouts.into_iter().zip(&shown.texts).map(|(layout, (_, begins_line))| (layout, *begins_line)).collect();
    }

    /// Begins to select `shown` at `position`, where the mouse was pressed.
    pub(crate) fn begin(&mut self, shown: ShownTexts, position: Point<Pixels>) {
        self.selection = self.place_at(position).map(|place| (shown, LineSelection { anchor: place, head: place }));
        self.is_dragging = self.selection.is_some();
    }

    /// Selects up to `position`, where the mouse is now. Above and below the details they scroll by `step`.
    pub(crate) fn drag_to(&mut self, position: Point<Pixels>, step: Pixels) {
        let (bounds, offset) = (self.scroll.bounds(), self.scroll.offset());
        if position.y < bounds.top() {
            self.scroll.set_offset(point(offset.x, (offset.y + step).min(px(0.0))));
        } else if position.y > bounds.bottom() {
            self.scroll.set_offset(point(offset.x, (offset.y - step).max(-self.scroll.max_offset().y)));
        }
        let place = self.place_at(position);
        if let Some(((_, selection), head)) = self.selection.as_mut().zip(place) {
            selection.head = head;
        }
    }

    /// Ends selecting with the mouse. What is selected stays.
    pub(crate) const fn end_drag(&mut self) {
        self.is_dragging = false;
    }

    /// Returns the place in the texts that is drawn at `position`, or is nearest to it, or `None` when no text is drawn.
    fn place_at(&self, position: Point<Pixels>) -> Option<LinePlace> {
        // The line at the position is the last one that begins above it.
        let mut line_start = 0;
        let mut found = None;
        for (index, (layout, begins_line)) in self.drawn.iter().enumerate() {
            if *begins_line {
                line_start = index;
            }
            if layout.bounds().top() <= position.y {
                found = Some(line_start);
            }
        }
        let Some(start) = found else { return (!self.drawn.is_empty()).then_some((0, 0)) };
        let is_in_line = |(index, (_, begins_line)): &(usize, &(TextLayout, bool))| *index == start || !*begins_line;
        let line: Vec<(usize, &TextLayout)> =
            self.drawn.iter().enumerate().skip(start).take_while(is_in_line).map(|(index, (layout, _))| (index, layout)).collect();
        let is_below_all = self.drawn.len() == start.saturating_add(line.len()) && line.iter().all(|(_, layout)| layout.bounds().bottom() < position.y);
        if is_below_all {
            return line.last().map(|(index, layout)| (*index, layout.len()));
        }
        let (index, layout) = line.iter().rev().find(|(_, layout)| layout.bounds().left() <= position.x).or_else(|| line.first())?;
        let across = (position.x - layout.bounds().left()).max(px(0.0));
        Some((*index, layout.line_layout_for_index(0).map_or(0, |letters| letters.unwrapped_layout.closest_index_for_x(across))))
    }
}

#[cfg(test)]
#[path = "../tests/unit/details_selection.rs"]
mod tests;
