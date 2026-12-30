//! The [`HeldTrack`] type: paging with the track of the editor's scroll bars (EDITOR-137, SCROLLBAR-011, SCROLLBAR-012).

use gpui::{Along as _, Axis, Context, Pixels, Point};
use rustide_user_interface::{DocumentVisibility, ScrollDirection};

use crate::{
    EditorView,
    editor_geometry::{horizontal_thumb, to_float, vertical_thumb},
    editor_view::PointerDrag,
};

/// The track of a scroll bar while the button that pressed it beside the thumb is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldTrack {
    /// The direction in which the bar scrolls.
    pub(crate) axis: Axis,
    /// Which side of the thumb was pressed.
    pub(crate) direction: ScrollDirection,
    /// Where the track begins in the window.
    pub(crate) start: f32,
    /// How long it is.
    pub(crate) length: f32,
    /// How far from its start the pointer is.
    pub(crate) pointer: f32,
}

impl EditorView {
    /// Pages toward the press that holds `held`, and goes on while the button is held.
    pub(crate) fn press_scroll_track(&mut self, held: HeldTrack, context: &mut Context<'_, Self>) {
        self.scroll_by_page(held);
        self.drag = Some(PointerDrag::Track(held));
        self.arrow_repeat.start(Self::repeat_scroll_track, context);
        context.notify();
    }

    /// Takes note of the pointer, which is at `position` in the window while it holds `held`. The paging stops where it is.
    pub(crate) fn follow_held_track(&mut self, position: Point<Pixels>, held: HeldTrack) {
        self.drag = Some(PointerDrag::Track(HeldTrack { pointer: f32::from(position.along(held.axis)) - held.start, ..held }));
    }

    /// Pages once more while the track is held, unless the thumb has come to the pointer. Returns whether it goes on: the track is held, the text is on the
    /// screen, and the view could scroll.
    fn repeat_scroll_track(&mut self, context: &mut Context<'_, Self>) -> bool {
        let Some(PointerDrag::Track(held)) = self.drag else { return false };
        if self.visibility() != DocumentVisibility::Shown {
            self.drag = None;
            return false;
        }
        let (start, length) = self.thumb_on(held);
        let is_reached = match held.direction {
            ScrollDirection::Back => held.pointer >= start,
            ScrollDirection::Onward => held.pointer <= start + length,
        };
        if is_reached {
            return true;
        }
        let has_scrolled = self.scroll_by_page(held);
        context.notify();
        has_scrolled
    }

    /// Returns where the thumb on the track `held` begins, from the start of that, and how long it is.
    fn thumb_on(&self, held: HeldTrack) -> (f32, f32) {
        match held.axis {
            Axis::Vertical => vertical_thumb(self.scroll_top, self.scrolled_height(), self.page_rows().saturating_add(1), held.length),
            Axis::Horizontal => {
                let (columns, shown) = self.model().map_or((1.0, 1.0), |model| self.scrolled_columns(model));
                horizontal_thumb(self.scroll_left, columns, shown, held.length)
            }
        }
    }

    /// Scrolls by a page to the side of the thumb where `held` was pressed. Returns whether the view moved.
    fn scroll_by_page(&mut self, held: HeldTrack) -> bool {
        let before = (self.scroll_top, self.scroll_left);
        let (top, left) = match held.axis {
            Axis::Vertical => (held.direction.sign().mul_add(to_float(self.page_rows()), before.0), before.1),
            Axis::Horizontal => {
                let (columns, shown) = self.model().map_or((1.0, 1.0), |model| self.scrolled_columns(model));
                let left = match held.direction {
                    ScrollDirection::Back => before.1 - shown,
                    ScrollDirection::Onward => (before.1 + shown).min(columns - shown),
                };
                (before.0, left)
            }
        };
        self.scroll_to(top, left);
        before != (self.scroll_top, self.scroll_left)
    }
}
