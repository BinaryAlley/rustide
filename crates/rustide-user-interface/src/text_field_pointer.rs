//! What the mouse does in a text field: placing the caret and selecting (TEXTFIELD-002, TEXTFIELD-003, TEXTFIELD-010, TEXTFIELD-023).

use gpui::{Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Window, point};
use rustide_editor::word_lengths_around;

use crate::{TextField, text_field::FieldLines, text_field_caret::CaretPlace};

impl TextField {
    /// Handles a press of any button on the field before it gets the focus from it: a disabled field keeps the focus where it is, also from the views around.
    pub(crate) fn keep_focus_while_disabled(&mut self, _: &MouseDownEvent, window: &mut Window, _: &mut Context<'_, Self>) {
        if !self.is_enabled {
            window.prevent_default();
        }
    }

    /// Handles a press of the left button on the text: takes the focus and places the caret, extending the selection with Shift. A double click selects a word.
    /// In a field with one line the press that gives it the focus selects all its text instead. The views around the field see the press too, with its default
    /// prevented, so that none of them takes the focus.
    pub(crate) fn pointer_down(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        window.prevent_default();
        if !self.is_enabled {
            return;
        }
        if !self.focus_handle.is_focused(window) {
            self.previous_focus = window.focused(context);
            window.focus(&self.focus_handle, context);
            if self.lines == FieldLines::One {
                self.select_all(context);
                return;
            }
        }
        let Some(place) = self.place_at(event.position, window) else { return };
        if event.click_count > 1 {
            let (before, after) = self.text.split_at_checked(place.offset).unwrap_or_default();
            let (length_before, length_after) = word_lengths_around(before.chars().rev(), after.chars());
            let end = CaretPlace::before(place.offset.saturating_add(length_after));
            self.select(place.offset.saturating_sub(length_before), end, context);
            return;
        }
        self.is_dragging = true;
        self.select(if event.modifiers.shift { self.anchor } else { place.offset }, place, context);
    }

    /// Handles the pointer moving while it selects, anywhere in the window. Outside the field it selects on to the next row or character there, which then
    /// comes into view.
    pub(crate) fn drag_to(&mut self, event: &MouseMoveEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if event.pressed_button.is_none() {
            self.stop_dragging(context);
            return;
        }
        let Some(step) = self.drawn.as_ref().map(|drawn| drawn.line_height) else { return };
        let near = self.scrolling.handle.bounds().dilate(step);
        let nearest = point(event.position.x.clamp(near.left(), near.right()), event.position.y.clamp(near.top(), near.bottom()));
        if let Some(place) = self.place_at(nearest, window) {
            self.select(self.anchor, place, context);
        }
    }

    /// Handles a release of a button: what is selected stays so.
    pub(crate) fn pointer_up(&mut self, _: &MouseUpEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        self.stop_dragging(context);
    }

    /// Ends the selecting with the mouse.
    fn stop_dragging(&mut self, context: &mut Context<'_, Self>) {
        self.is_dragging = false;
        context.notify();
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_field_pointer.rs"]
mod tests;
