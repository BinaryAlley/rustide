//! Dragging the split button and the divider of a split editor (SPLIT-003, SPLIT-016, SPLIT-017). Each step of a drag runs a command, as a toolbar button
//! would, so that an agent can do the same.

use gpui::{AnyElement, App, Context, MouseDownEvent, Pixels, Window, px};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DRAG_THRESHOLD, pointer_capture, to_pixels};

use crate::{
    EditorView,
    split_editor::{EditorSplit, MOVE_SPLIT, REMOVE_SPLIT, SPLIT_EDITOR, SplitPane, arguments_for},
};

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
        /// Whether the drag began at the split button, so that it made the split.
        is_from_button: bool,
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
        self.split_drag = Some(SplitDrag::Divider { grab: event.position.y - top - px(share * room), is_from_button: false });
        context.notify();
    }

    /// Returns the top and the height of the room that the panes of a split have with their divider: what the editor shows under its navigation bar. `None`
    /// before that was drawn.
    pub(crate) fn panes_area(&self, app: &App) -> Option<(Pixels, Pixels)> {
        if let Some(split) = self.split() {
            return split.area.get();
        }
        let text = self.text_bounds.get()?;
        let scroll_bar_row = if self.horizontal_scroll_bar.is_shown() { self.horizontal_scroll_bar.row_height().unwrap_or_default() } else { 0.0 };
        Some((text.top(), text.size.height + px(scroll_bar_row) + to_pixels(ActiveTheme::of(app).metrics.editor_bottom_bar_height)))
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
        let (area, splitter, least) = (self.panes_area(app)?, metrics.splitter_width.get(), metrics.editor_split_pane_min_height.get());
        match self.split_drag? {
            SplitDrag::Button { pressed_at } => {
                if f32::from(pointer - pressed_at).abs() < DRAG_THRESHOLD {
                    return None;
                }
                let grab = px(splitter / 2.0);
                let share = share_at(pointer - grab, area, splitter, least)?;
                self.split_drag = Some(SplitDrag::Divider { grab, is_from_button: true });
                Some((SPLIT_EDITOR, arguments_for(self).with("share", share.to_string())))
            }
            SplitDrag::Divider { grab, .. } => {
                let share = share_at(pointer - grab, area, splitter, least)?;
                let is_there = self.split().is_some_and(|split| split.upper_share().to_bits() == share.to_bits());
                (!is_there).then(|| (MOVE_SPLIT, arguments_for(self).with("share", share.to_string())))
            }
        }
    }

    /// Ends the drag with the pointer `pointer` below the top of the window: returns the command that removes the split when the divider was let go where
    /// a pane would be lower than the least height (SPLIT-003, SPLIT-017).
    fn split_drag_released(&mut self, pointer: Pixels, context: &mut Context<'_, Self>) -> Option<DragCommand> {
        let drag = self.split_drag.take()?;
        context.notify();
        let SplitDrag::Divider { grab, is_from_button } = drag else { return None };
        self.split()?;
        let metrics = &ActiveTheme::of(context).metrics;
        let (top, height) = self.panes_area(context)?;
        let upper_height = f32::from(pointer - grab - top);
        let lower_height = f32::from(height) - metrics.splitter_width.get() - upper_height;
        let least = metrics.editor_split_pane_min_height.get();
        // The pane that was the editor before the split button made the split is the lower one, and stays when that drag ends at either edge.
        let kept = match (upper_height < least, lower_height < least) {
            (true, _) => SplitPane::Lower,
            (false, true) if is_from_button => SplitPane::Lower,
            (false, true) => SplitPane::Upper,
            (false, false) => return None,
        };
        Some((REMOVE_SPLIT, arguments_for(self).with("keep", kept.name())))
    }
}

/// Returns the upper pane's share of the room of both panes when the top edge of the divider is `divider_top` below the top of the window. `area` is the top
/// and the height of what the panes have with the divider, which is `splitter` high. No pane gets lower than `least` (SPLIT-016); where there is no room for
/// two panes of that height, each gets half. `None` when there is no room at all.
pub(crate) fn share_at(divider_top: Pixels, (top, height): (Pixels, Pixels), splitter: f32, least: f32) -> Option<f32> {
    let room = f32::from(height) - splitter;
    if room <= 0.0 {
        return None;
    }
    let least_share = least / room;
    if least_share >= 0.5 {
        return Some(0.5);
    }
    Some((f32::from(divider_top - top) / room).clamp(least_share, 1.0 - least_share))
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
