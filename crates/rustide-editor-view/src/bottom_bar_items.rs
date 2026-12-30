//! Which items the bottom bar has room for (SPLIT-037).

/// How much room each item of the bottom bar takes, with the gap beside it, in logical pixels: 0 for one that is not there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct BottomBarWidths {
    /// The zoom box.
    pub(crate) zoom_box: f32,
    /// The file health indicator.
    pub(crate) file_health: f32,
    /// The widest caret position that the bar makes room for before it moves the horizontal scroll bar (EDITOR-039).
    pub(crate) widest_caret_position: f32,
    /// The room that the caret position keeps while other items go: that of [`Self::widest_caret_position`], so that the text does not decide which items are
    /// there, or more in a document so long that its own takes more.
    pub(crate) caret_position: f32,
    /// The kind of indentation.
    pub(crate) indentation: f32,
    /// The line endings.
    pub(crate) line_ending: f32,
    /// The button that splits the editor side by side.
    pub(crate) split_button: f32,
}

impl BottomBarWidths {
    /// Returns how much of a bar `width` wide is left for the horizontal scroll bar beside the items; less than 0 when they are too much.
    pub(crate) fn room_in(&self, width: f32) -> f32 {
        width - self.zoom_box - self.file_health - self.widest_caret_position - self.indentation - self.line_ending - self.split_button
    }
}

/// An item of the bottom bar that gives way in a narrow one, in the order in which they go. How much is selected, that typing overwrites and the file health go
/// before them, by the room that is left ([`BottomBarWidths::room_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BottomBarItem {
    /// The line endings.
    LineEnding,
    /// The kind of indentation.
    Indentation,
    /// The zoom box.
    ZoomBox,
    /// The end of the caret position, which stays itself and is only cut off.
    WholeCaretPosition,
}

/// The items for which the bottom bar has room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct BottomBarItems {
    /// The last item that is left out, with all before it, or `None` when all are there.
    last_left_out: Option<BottomBarItem>,
}

impl BottomBarItems {
    /// Returns the items that fit in a bar `width` wide, in which they take what `widths` says. They are left out one by one.
    pub(crate) fn fitting(width: f32, widths: &BottomBarWidths) -> Self {
        let mut room = widths.room_in(width);
        let mut last_left_out = None;
        if room < 0.0 {
            // The file health indicator is gone by now.
            room += widths.file_health + widths.widest_caret_position - widths.caret_position;
        }
        let in_order = [
            (BottomBarItem::LineEnding, widths.line_ending),
            (BottomBarItem::Indentation, widths.indentation),
            (BottomBarItem::ZoomBox, widths.zoom_box),
            (BottomBarItem::WholeCaretPosition, 0.0),
        ];
        for (item, item_width) in in_order {
            if room >= 0.0 {
                break;
            }
            last_left_out = Some(item);
            room += item_width;
        }
        Self { last_left_out }
    }

    /// Returns whether `item` is in the bar, as far as the room decides that.
    pub(crate) fn contains(self, item: BottomBarItem) -> bool {
        self.last_left_out.is_none_or(|last| item > last)
    }
}

#[cfg(test)]
#[path = "../tests/unit/bottom_bar_items.rs"]
mod tests;
