//! Dragging the split button and the divider of a split editor (SPLIT-003, SPLIT-016, SPLIT-017). Each step of a drag runs a command, as a toolbar button
//! would, so that an agent can do the same.

use gpui::{AnyElement, App, Context, MouseDownEvent, Pixels, Window, px};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DRAG_THRESHOLD, pointer_capture, to_pixels};

use crate::{
    EditorView,
    split_editor::{EditorSplit, MOVE_SPLIT, REMOVE_SPLIT, SPLIT_EDITOR, arguments_for, share_of_part},
};

/// The height in pixels below which a pane has none left: less of it is never drawn.
const NO_HEIGHT: f32 = 0.5;

/// What the pointer is dragging of the split of an editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SplitDrag {
    /// The split button, pressed at this height in the window. The editor is split once the pointer has moved far enough (SPLIT-003).
    Button {
        /// Where the button was pressed, from the top of the window.
        pressed_at: Pixels,
    },
    /// The divider.
    Divider {
        /// How far below the top edge of the divider the pointer holds it.
        grab: Pixels,
        /// Where the divider was pressed, from the top of the window, until the pointer moves from there: nothing is dragged before that. `None` once it
        /// has moved, as it has when the split button made the split.
        still_at: Option<Pixels>,
    },
}

/// A command that a step of a drag runs, with its arguments.
type DragCommand = (CommandId, CommandArguments);

impl EditorView {
    /// Starts a drag of the split button, pressed at `event` (SPLIT-003).
    pub(crate) fn press_split_button(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        self.split_drag = Some(SplitDrag::Button { pressed_at: event.position.y });
        context.notify();
    }

    /// Starts a drag of the divider, pressed at `event` (SPLIT-016).
    pub(crate) fn press_divider(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let (Some(share), Some((top, height))) = (self.split().map(EditorSplit::upper_share), self.panes_area(context)) else { return };
        let room = f32::from(height) - ActiveTheme::of(context).metrics.splitter_width.get();
        self.split_drag = Some(SplitDrag::Divider { grab: event.position.y - top - px(share * room), still_at: Some(event.position.y) });
        context.notify();
    }

    /// Returns the top and the height of the room that the panes of a split have with their divider: what the editor shows under its navigation bar. `None`
    /// before that was drawn.
    pub(crate) fn panes_area(&self, app: &App) -> Option<(Pixels, Pixels)> {
        if let Some(split) = self.split() {
            return split.area.get();
        }
        let text = self.text_bounds.get()?;
        Some((text.top(), text.size.height + px(self.scroll_bar_row_height()) + to_pixels(ActiveTheme::of(app).metrics.editor_bottom_bar_height)))
    }

    /// Returns how high the row is that the horizontal scroll bar has of its own between the text and the bottom bar: nothing while it has none.
    pub(crate) fn scroll_bar_row_height(&self) -> f32 {
        if self.horizontal_scroll_bar.is_shown() { self.horizontal_scroll_bar.row_height().unwrap_or_default() } else { 0.0 }
    }

    /// Returns the element that follows the pointer anywhere in the window while the split button or the divider is dragged, and ends the drag when the
    /// button is released or Esc is pressed (DOCK-059).
    pub(crate) fn render_split_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.split_drag?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                let command = moved.update(app, |view, move_context| view.split_drag_moved(event.position.y, move_context));
                run_drag_command(command, app);
            },
            move |event, _, app| {
                let command = released.update(app, |view, release_context| view.split_drag_released(event.position.y, release_context));
                run_drag_command(command, app);
            },
        ))
    }

    /// Follows the pointer, which is `pointer` below the top of the window: returns the command that splits the editor once the split button was dragged far
    /// enough, or the one that moves the divider to where the pointer has it now.
    fn split_drag_moved(&mut self, pointer: Pixels, app: &App) -> Option<DragCommand> {
        let metrics = &ActiveTheme::of(app).metrics;
        let (area, splitter) = (self.panes_area(app)?, metrics.splitter_width.get());
        match self.split_drag? {
            SplitDrag::Button { pressed_at } => {
                if f32::from(pointer - pressed_at).abs() < DRAG_THRESHOLD {
                    return None;
                }
                let grab = px(splitter / 2.0);
                let share = share_at(pointer - grab, area, splitter)?;
                self.split_drag = Some(SplitDrag::Divider { grab, still_at: None });
                Some((SPLIT_EDITOR, arguments_for(self).with("share", share.to_string())))
            }
            // The platform may report the pointer again where it was pressed.
            SplitDrag::Divider { still_at, .. } if still_at == Some(pointer) => None,
            SplitDrag::Divider { grab, .. } => {
                self.split_drag = Some(SplitDrag::Divider { grab, still_at: None });
                let share = share_at(pointer - grab, area, splitter)?;
                let is_there = self.split().is_some_and(|split| split.upper_share().to_bits() == share.to_bits());
                (!is_there).then(|| (MOVE_SPLIT, arguments_for(self).with("share", share.to_string())))
            }
        }
    }

    /// Ends the drag with the pointer `pointer` below the top of the window: returns the command that removes the split when the divider was dragged to
    /// where a pane has no height left (SPLIT-003, SPLIT-017). The pane with the focus stays, which after a drag of the split button is the editor as it was.
    fn split_drag_released(&mut self, pointer: Pixels, context: &mut Context<'_, Self>) -> Option<DragCommand> {
        let drag = self.split_drag.take()?;
        context.notify();
        let SplitDrag::Divider { grab, still_at: None } = drag else { return None };
        self.split()?;
        let metrics = &ActiveTheme::of(context).metrics;
        let (top, height) = self.panes_area(context)?;
        let upper_height = f32::from(pointer - grab - top);
        let lower_height = f32::from(height) - metrics.splitter_width.get() - upper_height;
        (upper_height.min(lower_height) < NO_HEIGHT).then(|| (REMOVE_SPLIT, arguments_for(self)))
    }
}

/// Returns the upper pane's share of the room of both panes when the top edge of the divider is `divider_top` below the top of the window. `area` is the top
/// and the height of what the panes have with the divider, which is `splitter` high. The divider stays inside them, and a pane at an edge has no height
/// (SPLIT-016). `None` when there is no room at all.
pub(crate) fn share_at(divider_top: Pixels, (top, height): (Pixels, Pixels), splitter: f32) -> Option<f32> {
    share_of_part(f32::from(divider_top - top), f32::from(height) - splitter)
}

/// Runs the command of a step of a drag, if the step has one.
fn run_drag_command(command: Option<DragCommand>, app: &mut App) {
    let Some((id, arguments)) = command else { return };
    let outcome = CommandDispatcher::run(id, &arguments, app);
    tracing::trace!(command = %id, ?outcome, "a step of a drag of the split of an editor");
}

#[cfg(test)]
#[path = "../tests/unit/split_drag.rs"]
mod tests;
