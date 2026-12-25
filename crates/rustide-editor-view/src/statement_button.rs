//! The button left of the statement of the line under the pointer: what a feature has registered as [`StatementButton`] (DEBUGRUN-122).

use std::{cell::Cell, mem, path::Path, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, CursorStyle, InteractiveElement as _, IntoElement as _, MouseButton, MouseMoveEvent, ParentElement as _,
    Pixels, Point, StatefulInteractiveElement as _, Styled as _, Task, Window, div, point, px, size,
};
use rustide_editor::{EditorModel, visual_column};
use rustide_text::{ByteOffset, LineIndex, TextVersion};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{StatementButton, TooltipView, icon_of_size};

use crate::{EditorView, editor_geometry::to_float, editor_painter::EditorPaint};

/// What an editor knows for the button beside a statement.
#[derive(Debug, Default)]
pub(crate) struct StatementButtonState {
    /// Where the pointer is in the window, while it is over the text or the button and no mouse button is held.
    pointer: Option<Point<Pixels>>,
    /// The line that the pointer was on when it moved last.
    line: Option<LineIndex>,
    /// Where the button was drawn last.
    drawn: Cell<Option<Bounds<Pixels>>>,
    /// Where the statements begin in the text of a version, in order.
    starts: Option<(TextVersion, Vec<ByteOffset>)>,
    /// What finds that out for the text of a version. Dropping it gives that up.
    finding: Option<(TextVersion, Task<()>)>,
}

/// Returns what is registered, while it is to be there.
fn button_now(app: &App) -> Option<Rc<StatementButton>> {
    StatementButton::of(app).filter(|button| (button.is_shown)(app))
}

impl EditorView {
    /// Follows the pointer for the button. `is_on_text` says whether the text is under it. This reads no text.
    pub(crate) fn follow_pointer_for_button(&mut self, event: &MouseMoveEvent, is_on_text: bool, context: &mut Context<'_, Self>) {
        let is_on_button = self.statement_button.drawn.get().is_some_and(|drawn| drawn.contains(&event.position));
        let is_there = event.pressed_button.is_none() && (is_on_text || is_on_button);
        self.point_for_button(is_there.then_some(event.position), context);
    }

    /// Takes that the pointer is at `pointer`, or nowhere where it could have a button, and draws the editor again when that changes the line.
    pub(crate) fn point_for_button(&mut self, pointer: Option<Point<Pixels>>, context: &mut Context<'_, Self>) {
        let line = pointer.and_then(|position| self.line_at(position));
        self.statement_button.pointer = pointer;
        let before = mem::replace(&mut self.statement_button.line, line);
        if before != line && button_now(context).is_some() {
            context.notify();
        }
    }

    /// Finds out in the background where the statements of the text begin, once for each version of the text, and only while the button is to be there and the
    /// pointer is over the text.
    pub(crate) fn find_statements_for_button(&mut self, context: &mut Context<'_, Self>) {
        if self.statement_button.pointer.is_none() || button_now(context).is_none() {
            return;
        }
        let provider = self.structure_provider.as_ref().filter(|provider| provider.knows_pause_places()).cloned();
        let Some((provider, snapshot)) = provider.zip(self.model().map(EditorModel::snapshot)) else { return };
        let version = snapshot.version();
        let state = &self.statement_button;
        let is_known = state.starts.as_ref().is_some_and(|(known, _)| *known == version);
        let is_sought = state.finding.as_ref().is_some_and(|(sought, _)| *sought == version);
        if is_known || is_sought {
            return;
        }
        let finding = context.background_spawn(async move {
            let mut starts: Vec<ByteOffset> = provider.pause_places(&snapshot).unwrap_or_default().into_iter().map(|place| place.start).collect();
            starts.sort_unstable();
            starts
        });
        let task = context.spawn(async move |view, task_context| {
            let starts = finding.await;
            let taking = view.update(task_context, |this, view_context| {
                this.statement_button.starts = Some((version, starts));
                this.statement_button.finding = None;
                view_context.notify();
            });
            if taking.is_err() {
                tracing::debug!("an editor closed before its statements were found");
            }
        });
        self.statement_button.finding = Some((version, task));
    }

    /// Returns the button left of the first statement that begins on the line under the pointer, or `None` when it is not to be there, no statement begins
    /// there or the statements of this text are not known yet.
    pub(crate) fn render_statement_button(
        &self,
        model: &EditorModel,
        paint: &EditorPaint,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        // The pointer is followed over the pane with the focus only.
        if !paint.is_pane_with_focus {
            return None;
        }
        self.statement_button.drawn.set(None);
        let button = button_now(context)?;
        let origin = self.text_bounds.get()?.origin;
        let (number, row_top, column) = self.pointed_statement(model, paint, origin)?;
        let geometry = &paint.geometry;
        let side = theme.metrics.icon_size.get() * geometry.scale;
        // Beside a statement that begins left of what is in view, it stays beside the text.
        let left = (geometry.x_of_column(column, self.scroll_left).max(geometry.text_left) - side).max(0.0);
        let top = row_top + (geometry.line_height - side) / 2.0;
        self.statement_button.drawn.set(Some(Bounds::new(point(origin.x + px(left), origin.y + px(top)), size(px(side), px(side)))));
        let path: Rc<Path> = Rc::from(self.file_path());
        let pressed = Rc::clone(&button);
        let placed = div()
            .id("editor-statement-button")
            .debug_selector(|| "editor-statement-button".to_owned())
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(side))
            .cursor(CursorStyle::Arrow)
            .tooltip(TooltipView::builder(button.tooltip))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, _, press_window, press_context| {
                    press_context.stop_propagation();
                    press_window.focus(&view.focus_handle, press_context);
                    view.take_keyboard(press_context);
                    let (acting, acted_in) = (Rc::clone(&pressed), Rc::clone(&path));
                    press_context.defer(move |app| (acting.press)(&acted_in, number, app));
                }),
            );
        Some(placed.child(icon_of_size(button.icon, LogicalPixels::new(side), window)).into_any_element())
    }

    /// Returns the number of the line under the pointer in `paint`, whose upper left corner is at `origin`, the top of its row, and the column of the first
    /// statement that begins on it.
    fn pointed_statement(&self, model: &EditorModel, paint: &EditorPaint, origin: Point<Pixels>) -> Option<(u32, f32, f32)> {
        let state = &self.statement_button;
        let local_y = f32::from(state.pointer?.y - origin.y);
        let row = paint.frame.rows.iter().find(|row| row.top <= local_y && local_y < row.top + paint.geometry.line_height)?;
        let snapshot = model.snapshot();
        let (_, starts) = state.starts.as_ref().filter(|(version, _)| *version == snapshot.version())?;
        let line = LineIndex::new(row.number.checked_sub(1)?);
        let (line_start, line_end) = (snapshot.line_start(line)?, snapshot.line_end(line)?);
        let first = starts.partition_point(|start| *start < line_start);
        let start = starts.get(first).copied().filter(|start| *start <= line_end)?;
        let column = to_float(visual_column(&snapshot, start, model.settings().column_layout()));
        Some((u32::try_from(row.number).ok()?, row.top, column))
    }
}
