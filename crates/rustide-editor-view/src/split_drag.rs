//! Dragging the split buttons and the divider of a split editor (SPLIT-003, SPLIT-016, SPLIT-017, SPLIT-028, SPLIT-031, SPLIT-032). Each step of a drag runs a
//! command, as a toolbar button would, so that an agent can do the same.

use gpui::{AnyElement, App, Bounds, Context, MouseDownEvent, Pixels, Point, Window, px, size};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DRAG_THRESHOLD, pointer_capture, to_pixels};

use crate::{
    EditorView,
    split_direction::SplitDirection,
    split_editor::{EditorSplit, MOVE_SPLIT, REMOVE_SPLIT, SPLIT_EDITOR, arguments_for, share_of_part},
};

/// The height or width in pixels below which a pane has none left: less of it is never drawn.
const NO_ROOM: f32 = 0.5;

/// What the pointer is dragging of the split of an editor. Places are along the axis on which the divider moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SplitDrag {
    /// A split button. The editor is split once the pointer has moved far enough (SPLIT-003).
    Button {
        /// Which way the button splits.
        direction: SplitDirection,
        /// Where the button was pressed, from the top or the left edge of the window.
        pressed_at: Pixels,
    },
    /// The divider.
    Divider {
        /// How far below the top edge of the divider, or right of its left edge, the pointer holds it.
        grab: Pixels,
        /// Where the divider was pressed, from the top or the left edge of the window, until the pointer moves from there: nothing is dragged before that.
        /// `None` once it has moved, as it has when the split button made the split.
        still_at: Option<Pixels>,
    },
}

/// A command that a step of a drag runs, with its arguments.
type DragCommand = (CommandId, CommandArguments);

impl EditorView {
    /// Starts a drag of the button that splits in `direction`, pressed at `event` (SPLIT-003, SPLIT-028).
    pub(crate) fn press_split_button(&mut self, direction: SplitDirection, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        self.split_drag = Some(SplitDrag::Button { direction, pressed_at: direction.along(event.position) });
        context.notify();
    }

    /// Starts a drag of the divider, pressed at `event` (SPLIT-016).
    pub(crate) fn press_divider(&mut self, event: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let (Some((direction, share)), Some(area)) = (self.split().map(|split| (split.direction(), split.first_share())), self.panes_area(context)) else {
            return;
        };
        let ((start, length), pressed_at) = (direction.extent(area), direction.along(event.position));
        let room = f32::from(length) - ActiveTheme::of(context).metrics.splitter_width.get();
        self.split_drag = Some(SplitDrag::Divider { grab: pressed_at - start - px(share * room), still_at: Some(pressed_at) });
        context.notify();
    }

    /// Returns the room that the panes of a split have with their divider: what the editor shows under its navigation bar. `None` before that was drawn.
    pub(crate) fn panes_area(&self, app: &App) -> Option<Bounds<Pixels>> {
        if let Some(split) = self.split() {
            return split.area.get();
        }
        let (text, metrics) = (self.text_bounds.get()?, &ActiveTheme::of(app).metrics);
        let bars = size(to_pixels(metrics.editor_scroll_bar_width), px(self.scroll_bar_row_height()) + to_pixels(metrics.editor_bottom_bar_height));
        Some(Bounds::new(text.origin, text.size + bars))
    }

    /// Returns how high the row is that the horizontal scroll bar has of its own between the text and the bottom bar: nothing while it has none.
    pub(crate) fn scroll_bar_row_height(&self) -> f32 {
        if self.horizontal_scroll_bar.is_shown() { self.horizontal_scroll_bar.row_height().unwrap_or_default() } else { 0.0 }
    }

    /// Returns the element that follows the pointer anywhere in the window while a split button or the divider is dragged, and ends the drag when the button is
    /// released or Esc is pressed (DOCK-059).
    pub(crate) fn render_split_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.split_drag?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                let command = moved.update(app, |view, move_context| view.split_drag_moved(event.position, move_context));
                run_drag_command(command, app);
            },
            move |event, _, app| {
                let command = released.update(app, |view, release_context| view.split_drag_released(event.position, release_context));
                run_drag_command(command, app);
            },
        ))
    }

    /// Follows the pointer, which is at `position` in the window: returns the command that splits the editor once a split button was dragged far enough, or the
    /// one that moves the divider to where the pointer has it now.
    fn split_drag_moved(&mut self, position: Point<Pixels>, app: &App) -> Option<DragCommand> {
        let (area, splitter) = (self.panes_area(app)?, ActiveTheme::of(app).metrics.splitter_width.get());
        match self.split_drag? {
            SplitDrag::Button { direction, pressed_at } => {
                let pointer = direction.along(position);
                if f32::from(pointer - pressed_at).abs() < DRAG_THRESHOLD {
                    return None;
                }
                let grab = px(splitter / 2.0);
                let share = share_at(pointer - grab, direction.extent(area), splitter)?;
                self.split_drag = Some(SplitDrag::Divider { grab, still_at: None });
                Some((SPLIT_EDITOR, arguments_for(self).with("direction", direction.name()).with("share", share.to_string())))
            }
            SplitDrag::Divider { grab, still_at } => {
                let (direction, share_before) = self.split().map(|split| (split.direction(), split.first_share()))?;
                let pointer = direction.along(position);
                // The platform may report the pointer again where it was pressed.
                if still_at == Some(pointer) {
                    return None;
                }
                self.split_drag = Some(SplitDrag::Divider { grab, still_at: None });
                let share = share_at(pointer - grab, direction.extent(area), splitter)?;
                (share_before.to_bits() != share.to_bits()).then(|| (MOVE_SPLIT, arguments_for(self).with("share", share.to_string())))
            }
        }
    }

    /// Ends the drag with the pointer at `position` in the window: returns the command that removes the split when the divider was dragged to where a pane has
    /// no height or width left (SPLIT-003, SPLIT-017, SPLIT-032). The pane with the focus stays, which after a drag of a split button is the editor as it was.
    fn split_drag_released(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) -> Option<DragCommand> {
        let drag = self.split_drag.take()?;
        context.notify();
        let SplitDrag::Divider { grab, still_at: None } = drag else { return None };
        let direction = self.split().map(EditorSplit::direction)?;
        let (start, length) = direction.extent(self.panes_area(context)?);
        let first = f32::from(direction.along(position) - grab - start);
        let second = f32::from(length) - ActiveTheme::of(context).metrics.splitter_width.get() - first;
        (first.min(second) < NO_ROOM).then(|| (REMOVE_SPLIT, arguments_for(self)))
    }
}

/// Returns the share that the upper or the left pane has of the room of both when the divider begins `divider_start` below the top or right of the left edge of
/// the window. `area` is where what the panes have with the divider begins and how long it is along that axis, and `splitter` is how thick the divider is. The
/// divider stays inside them, and a pane at an edge has no height or width (SPLIT-016, SPLIT-031). `None` when there is no room at all.
pub(crate) fn share_at(divider_start: Pixels, (start, length): (Pixels, Pixels), splitter: f32) -> Option<f32> {
    share_of_part(f32::from(divider_start - start), f32::from(length) - splitter)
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
