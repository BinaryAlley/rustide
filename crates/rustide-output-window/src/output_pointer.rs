//! What the mouse does in the text of the Output window: placing the caret, selecting, opening places, the wheel and the context menu (OUTPUT-021, OUTPUT-022,
//! OUTPUT-030, OUTPUT-031, OUTPUT-050).

use gpui::{Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Window, px};
use rustide_commands::CommandArguments;
use rustide_user_interface::{CommandDispatcher, GO_TO_MESSAGE, OutputPlace};

use crate::{OutputWindow, output_scroll_bar::ScrollAxis};

/// What the pointer drags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointerDrag {
    /// The end of the selection.
    Text,
    /// The thumb of a scroll bar.
    Thumb {
        /// Which scroll bar it is.
        axis: ScrollAxis,
        /// How far from its start it was grabbed.
        grabbed_at: f32,
    },
}

impl OutputWindow {
    /// Handles a press of the left button on the text. The first click places the caret, or extends the selection with Shift; the second one opens the place
    /// that the line names, or selects the word; the third one selects the line.
    pub(crate) fn press_text(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(place) = self.place_at(event.position, context) else { return };
        self.click_count = self.click_count.saturating_add(1);
        let extends = event.modifiers.shift;
        self.drag = Some(PointerDrag::Text);
        self.change_reading(context, |reading, snapshot| reading.place_caret(place, extends, snapshot));
        if event.click_count < 2 || extends {
            return;
        }
        if CommandDispatcher::is_enabled(context, GO_TO_MESSAGE) {
            self.drag = None;
            if event.click_count == 2 {
                Self::open_place(context);
            }
            return;
        }
        let selects_line = event.click_count > 2;
        self.change_reading(
            context,
            |reading, snapshot| if selects_line { reading.select_line(place, snapshot) } else { reading.select_word(place, snapshot) },
        );
    }

    /// Handles a press of the right button on the text: opens the context menu, after the caret went to the place clicked unless that is selected (OUTPUT-031).
    pub(crate) fn press_text_for_menu(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(place) = self.place_at(event.position, context) {
            let (shown, shown_reading) = self.service.read(context).chosen_text();
            if !shown_reading.selection(&shown).is_some_and(|(start, end)| (start..end).contains(&place)) {
                self.change_reading(context, |reading, snapshot| reading.place_caret(place, false, snapshot));
            }
        }
        self.pending_context_menu = Some(event.position);
        context.notify();
    }

    /// Handles the pointer moving while it drags something, anywhere in the window.
    pub(crate) fn drag_to(&mut self, event: &MouseMoveEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        match self.drag.filter(|_| event.pressed_button.is_some()) {
            Some(PointerDrag::Text) => {
                let (rows, columns) = self.steps_towards(event.position);
                if rows != 0.0 || columns != 0 {
                    self.change_reading(context, |reading, snapshot| reading.scroll_by(rows, columns, snapshot));
                }
                if let Some(place) = self.place_at(event.position, context) {
                    self.change_reading(context, |reading, snapshot| reading.place_caret(place, true, snapshot));
                }
            }
            Some(PointerDrag::Thumb { axis, grabbed_at }) => self.drag_thumb(axis, grabbed_at, event.position, context),
            None => self.drag = None,
        }
    }

    /// Handles a release of a button: whatever is dragged stays where it is.
    pub(crate) fn stop_dragging(&mut self, _: &MouseUpEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            context.notify();
        }
    }

    /// Handles the wheel, which scrolls along the lines with Shift, as in the editor. With Ctrl, which zooms there, it does nothing.
    pub(crate) fn turn_wheel(&mut self, event: &ScrollEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry.filter(|_| !event.modifiers.control) else { return };
        let delta = event.delta.pixel_delta(px(geometry.row_height));
        let (across, down) = if event.modifiers.shift { (delta.x + delta.y, px(0.0)) } else { (delta.x, delta.y) };
        // Touchpads send parts of a column, which add up until they make a whole one.
        self.wheel_columns -= f32::from(across) / geometry.column_width;
        let whole = self.wheel_columns.trunc();
        self.wheel_columns -= whole;
        #[expect(clippy::cast_possible_truncation, reason = "a float cast to an integer saturates, and no wheel turns that far")]
        let columns = whole as isize;
        let rows = f64::from(-f32::from(down) / geometry.row_height);
        self.change_reading(context, |reading, snapshot| reading.scroll_by(rows, columns, snapshot));
    }

    /// Opens the place that the caret's line names, after this update, through the command that the toolbar and agents run (AGENTS.md rule 22).
    pub(crate) fn open_place(context: &mut Context<'_, Self>) {
        context.defer(|app| {
            let outcome = CommandDispatcher::run(GO_TO_MESSAGE, &CommandArguments::default(), app);
            tracing::debug!(?outcome, "a line of the output was opened");
        });
    }

    /// Returns the place in the text nearest to `position` in the window, or `None` when nothing was drawn yet or there is no text.
    fn place_at(&self, position: Point<Pixels>, context: &Context<'_, Self>) -> Option<OutputPlace> {
        let (snapshot, reading) = self.service.read(context).chosen_text();
        let geometry = self.geometry.filter(|_| snapshot.line_count() > 0)?;
        Some(geometry.place_at(position, reading.scroll(&snapshot), &snapshot))
    }

    /// Returns how many rows and columns to scroll for a drag whose pointer is at `position`: none while it is over the text, and one towards it otherwise.
    fn steps_towards(&self, position: Point<Pixels>) -> (f64, isize) {
        let Some(area) = self.geometry.map(|geometry| geometry.area) else { return (0.0, 0) };
        let rows = if position.y < area.top() { -1.0 } else { f64::from(u8::from(position.y >= area.bottom())) };
        let columns = if position.x < area.left() { -1 } else { isize::from(position.x >= area.right()) };
        (rows, columns)
    }
}
