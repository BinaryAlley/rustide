//! What the mouse does in the sheet: placing the caret, selecting, the wheel and the context menu (IMMEDIATE-008, IMMEDIATE-009).

use gpui::{Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Window};
use rustide_user_interface::OutputPlace;

use crate::immediate_window::ImmediateWindow;

impl ImmediateWindow {
    /// Handles a press of the left button on the text. The first click places the caret, or extends the selection with Shift; the second one selects the word,
    /// and the third one the line.
    pub(crate) fn press_text(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(place) = self.place_at(event.position, context) else { return };
        let (extends, click_count) = (event.modifiers.shift, event.click_count);
        self.is_selecting = true;
        self.change_reading(context, |reading, sheet| match click_count {
            2 if !extends => reading.select_word(place, sheet),
            count if count > 2 && !extends => reading.select_line(place, sheet),
            _ => reading.place_caret(place, extends, sheet),
        });
    }

    /// Handles a press of the right button on the text: opens the context menu, after the caret went to the place clicked unless that is selected.
    pub(crate) fn press_text_for_menu(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(place) = self.place_at(event.position, context) {
            let service = self.service.read(context);
            if !service.reading().selection(service.sheet()).is_some_and(|(start, end)| (start..end).contains(&place)) {
                self.change_reading(context, |reading, sheet| reading.place_caret(place, false, sheet));
            }
        }
        self.pending_context_menu = Some(event.position);
        context.notify();
    }

    /// Handles the pointer moving while it selects, anywhere in the window.
    pub(crate) fn drag_to(&mut self, event: &MouseMoveEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        self.is_selecting &= event.pressed_button.is_some();
        let Some(geometry) = self.geometry.filter(|_| self.is_selecting) else { return };
        let (rows, columns) = geometry.steps_towards(event.position);
        if rows != 0.0 || columns != 0 {
            self.change_reading(context, |reading, sheet| reading.scroll_by(rows, columns, sheet));
        }
        if let Some(place) = self.place_at(event.position, context) {
            self.change_reading(context, |reading, sheet| reading.place_caret(place, true, sheet));
        }
    }

    /// Handles a release of a button: what is selected stays as it is.
    pub(crate) fn stop_dragging(&mut self, _: &MouseUpEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        self.is_selecting = false;
        context.notify();
    }

    /// Handles the wheel, which scrolls along the lines with Shift, as in the editor. With Ctrl, which zooms there, it does nothing.
    pub(crate) fn turn_wheel(&mut self, event: &ScrollEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry.filter(|_| !event.modifiers.control) else { return };
        let (rows, columns) = geometry.wheel_steps(event, &mut self.wheel_columns);
        self.change_reading(context, |reading, sheet| reading.scroll_by(rows, columns, sheet));
    }

    /// Returns the place in the text nearest to `position` in the window, or `None` when nothing was drawn yet.
    fn place_at(&self, position: Point<Pixels>, context: &Context<'_, Self>) -> Option<OutputPlace> {
        let service = self.service.read(context);
        Some(self.geometry?.place_at(position, service.reading().scroll(service.sheet()), service.sheet()))
    }
}
