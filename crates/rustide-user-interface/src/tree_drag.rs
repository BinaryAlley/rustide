//! The [`TreeDragEvent`] type, and how rows are dragged over a [`TreeView`] (FILEOP-150 to FILEOP-154).
//!
//! The tree view follows the pointer and says which row it is over. What is dragged, where it can be dropped and what a drop does only the owner knows: it
//! answers with [`TreeView::set_drop_look`].

use std::{path::PathBuf, time::Duration};

use gpui::{
    AnyElement, Context, CursorStyle, Div, DragMoveEvent, EventEmitter, ExternalPaths, InteractiveElement as _, IntoElement as _, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful, Styled as _, Task, Window, canvas, point,
};
use rustide_theme::Theme;

use crate::{
    DropEffect, FileDragKeys, TreeView, TreeViewEvent, copy_badge,
    copy_badge::link_badge,
    pointer_capture::{DRAG_THRESHOLD, cancellable_pointer_capture},
};

/// How long the pointer rests near an edge of the tree until the tree scrolls by another row (FILEOP-151).
const SCROLL_INTERVAL: Duration = Duration::from_millis(50);

/// What a tree view whose rows can be dragged tells its owner ([`TreeView::with_row_dragging`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeDragEvent {
    /// The button was pressed on the row at this index, from which a drag can begin. The owner notes what the row stands for, since it can have another index
    /// by then. This comes before the [`TreeViewEvent`] of the click.
    Pressed(usize),
    /// The pointer has moved far enough with the button down, so the row that was pressed last is dragged now.
    Began,
    /// Another program lets these files and folders be dragged over the tree now (FILEOP-153).
    FilesEntered(Vec<PathBuf>),
    /// The pointer is over another row, or other keys are held, or other rows are shown.
    Moved {
        /// The index of the row, or `None` over no row.
        row: Option<usize>,
        /// The keys.
        modifiers: Modifiers,
    },
    /// The button was released where [`Self::Moved`] said last.
    Dropped,
    /// The drag has ended without a drop.
    Cancelled,
}

impl EventEmitter<TreeDragEvent> for TreeView {}

/// Dragging in a tree view.
#[derive(Debug, Default)]
pub(crate) struct TreeDragging {
    /// Whether rows can be dragged.
    pub(crate) is_on: bool,
    /// The press or the drag, while there is one.
    drag: Option<TreeDrag>,
    /// What a drop would do now, as the owner says.
    look: DropLook,
}

/// What a drop would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct DropLook {
    /// The row of the target, if it has one.
    row: Option<usize>,
    /// What happens to what is dragged; nothing when it cannot be dropped.
    effect: Option<DropEffect>,
}

/// How far a drag is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeDragStep {
    /// The button was pressed here, and the pointer has hardly moved since.
    Pressed(Point<Pixels>),
    /// The row follows the pointer.
    Moving,
}

/// What is dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeDragSource {
    /// A row, for which the tree view follows the pointer and draws what a drop does.
    Row,
    /// Files from another program, for which the system does that.
    Files,
}

/// A row on which the button is down, or files from another program.
#[derive(Debug)]
struct TreeDrag {
    /// Which of the two.
    source: TreeDragSource,
    /// How far the drag is.
    step: TreeDragStep,
    /// What a click on the row means, when it is told only once the button is released without a drag, because it would change which rows are dragged.
    click: Option<TreeViewEvent>,
    /// Where the pointer is.
    pointer: Point<Pixels>,
    /// The keys that are held.
    modifiers: Modifiers,
    /// The row and the keys that the owner knows of.
    told: Option<(Option<usize>, Modifiers)>,
    /// Scrolls the tree while the pointer is near its upper or lower edge.
    scrolling: Option<Task<()>>,
}

/// The edge of the tree that the pointer is near.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeEdge {
    /// The upper one.
    Upper,
    /// The lower one.
    Lower,
}

impl TreeDragging {
    /// Returns the row that something would be dropped on.
    pub(crate) const fn target_row(&self) -> Option<usize> {
        self.look.row
    }
}

impl TreeView {
    /// Returns the view whose rows can be dragged, which tells its owner with [`TreeDragEvent`].
    ///
    /// A click on one of several selected rows, or with Ctrl or Shift on a selected row, is told only once the button is released without a drag then, so that
    /// all of them can be dragged (FILEOP-150).
    #[must_use]
    pub const fn with_row_dragging(mut self) -> Self {
        self.dragging.is_on = true;
        self
    }

    /// Shows what a drop would do now: `effect` to what is dragged, or nothing, at the row `row`, which gets the fill of a target (THEMEDARK-281). It holds
    /// until the drag ends or this is called again.
    pub fn set_drop_look(&mut self, row: Option<usize>, effect: Option<DropEffect>, context: &mut Context<'_, Self>) {
        let look = DropLook { row, effect };
        if self.is_dragging() && self.dragging.look != look {
            self.dragging.look = look;
            context.notify();
        }
    }

    /// Takes note that the keys `modifiers` are held now. Whoever has the focus calls this, since the tree view does not hear of keys by itself (FILEOP-152).
    pub fn change_drag_keys(&mut self, modifiers: Modifiers, context: &mut Context<'_, Self>) {
        if self.is_dragging() {
            if let Some(drag) = &mut self.dragging.drag {
                drag.modifiers = modifiers;
            }
            self.tell_drag(context);
        }
    }

    /// Returns whether something is dragged over the tree.
    fn is_dragging(&self) -> bool {
        self.dragging.drag.as_ref().is_some_and(|drag| drag.step == TreeDragStep::Moving)
    }

    /// Tells the click `event` on the row at `index`, and begins to watch whether it becomes a drag.
    pub(crate) fn press_row(&mut self, index: usize, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let click = self.event_of_click(index, event, context);
        if !self.dragging.is_on || self.is_name_edited_at(index) || matches!(click, TreeViewEvent::Activated(_)) {
            context.emit(click);
            return;
        }
        context.emit(TreeDragEvent::Pressed(index));
        let changes_the_selection = matches!(click, TreeViewEvent::SelectionChanged { .. });
        let waits = self.is_one_of_several(index, context) || (changes_the_selection && self.selected_index() == Some(index));
        if !waits {
            context.emit(click);
        }
        self.dragging.drag = Some(TreeDrag {
            source: TreeDragSource::Row,
            step: TreeDragStep::Pressed(event.position),
            click: waits.then_some(click),
            pointer: event.position,
            modifiers: event.modifiers,
            told: None,
            scrolling: None,
        });
        context.notify();
    }

    /// Follows the pointer to where `event` says.
    fn drag_row(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        let Some(drag) = &mut self.dragging.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was released where nobody heard it.
            self.end_drag(context);
            return;
        }
        if let TreeDragStep::Pressed(start) = drag.step {
            let way = event.position - start;
            if f32::from(way.x).hypot(f32::from(way.y)) < DRAG_THRESHOLD {
                return;
            }
            drag.step = TreeDragStep::Moving;
            drag.click = None;
            context.emit(TreeDragEvent::Began);
        }
        self.follow_drag(event.position, event.modifiers, context);
    }

    /// Notes that the pointer is at `pointer` with the keys `modifiers` held.
    fn follow_drag(&mut self, pointer: Point<Pixels>, modifiers: Modifiers, context: &mut Context<'_, Self>) {
        let Some(drag) = &mut self.dragging.drag else { return };
        drag.pointer = pointer;
        drag.modifiers = modifiers;
        self.tell_drag(context);
        self.scroll_at_edge(context);
        context.notify();
    }

    /// Tells the owner which row the pointer is over and which keys are held, unless it knows.
    fn tell_drag(&mut self, context: &mut Context<'_, Self>) {
        let Some(pointer) = self.dragging.drag.as_ref().map(|drag| drag.pointer) else { return };
        let row = self.row_at(pointer, context);
        if let Some(drag) = &mut self.dragging.drag
            && drag.told != Some((row, drag.modifiers))
        {
            drag.told = Some((row, drag.modifiers));
            context.emit(TreeDragEvent::Moved { row, modifiers: drag.modifiers });
        }
    }

    /// Tells the owner again what is under the pointer, because other rows are shown.
    pub(crate) fn follow_rows_while_dragging(&mut self, context: &mut Context<'_, Self>) {
        if self.is_dragging() {
            if let Some(drag) = &mut self.dragging.drag {
                drag.told = None;
            }
            // The owner says anew which row is the target.
            self.dragging.look = DropLook::default();
            self.tell_drag(context);
        }
    }

    /// Ends the drag at `event` with a drop, or the press with a click.
    fn release_row(&mut self, event: &MouseUpEvent, context: &mut Context<'_, Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        if self.is_dragging() {
            self.follow_drag(event.position, event.modifiers, context);
            self.finish_drag(TreeDragEvent::Dropped, context);
        } else {
            self.end_drag(context);
        }
    }

    /// Ends the drag without a drop, or the press with a click.
    fn end_drag(&mut self, context: &mut Context<'_, Self>) {
        if self.is_dragging() {
            self.finish_drag(TreeDragEvent::Cancelled, context);
        } else if let Some(press) = self.dragging.drag.take() {
            if let Some(click) = press.click {
                context.emit(click);
            }
            context.notify();
        }
    }

    /// Ends the drag, or the press, so that nothing happens (FILEOP-154).
    fn cancel_drag(&mut self, context: &mut Context<'_, Self>) {
        if let Some(drag) = &mut self.dragging.drag {
            drag.click = None;
        }
        self.end_drag(context);
    }

    /// Forgets the drag and tells the owner `event`.
    fn finish_drag(&mut self, event: TreeDragEvent, context: &mut Context<'_, Self>) {
        self.dragging.drag = None;
        self.dragging.look = DropLook::default();
        context.emit(event);
        context.notify();
    }

    /// Lets the tree scroll as long as the pointer is near its upper or lower edge (FILEOP-151).
    fn scroll_at_edge(&mut self, context: &mut Context<'_, Self>) {
        let is_near = self.edge_near_pointer(context).is_some();
        let Some(drag) = &mut self.dragging.drag else { return };
        if !is_near {
            drag.scrolling = None;
        } else if drag.scrolling.is_none() {
            drag.scrolling = Some(context.spawn(async move |tree_view, app| {
                loop {
                    app.background_executor().timer(SCROLL_INTERVAL).await;
                    if tree_view.update(app, Self::scroll_one_row).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// Returns the edge that the pointer is near, or beyond, within the width of the tree.
    fn edge_near_pointer(&self, context: &Context<'_, Self>) -> Option<TreeEdge> {
        let pointer = self.dragging.drag.as_ref()?.pointer;
        let (bounds, row_height) = (self.drawn_bounds()?, self.height_of_rows(context));
        if pointer.x < bounds.left() || pointer.x >= bounds.right() {
            None
        } else if pointer.y < bounds.top() + row_height {
            Some(TreeEdge::Upper)
        } else {
            (pointer.y >= bounds.bottom() - row_height).then_some(TreeEdge::Lower)
        }
    }

    /// Scrolls by one row towards the edge that the pointer is near, as far as there are rows.
    fn scroll_one_row(&mut self, context: &mut Context<'_, Self>) {
        let (Some(edge), Some(bounds)) = (self.edge_near_pointer(context), self.drawn_bounds()) else { return };
        let (row_height, offset) = (self.height_of_rows(context), self.scroll_offset());
        let lowest = (bounds.size.height - self.height_of_all_rows(context)).min(Pixels::ZERO);
        let top = match edge {
            TreeEdge::Upper => (offset.y + row_height).min(Pixels::ZERO),
            TreeEdge::Lower => (offset.y - row_height).max(lowest),
        };
        if top != offset.y {
            self.set_scroll_offset(point(offset.x, top));
            self.tell_drag(context);
            context.notify();
        }
    }

    /// Returns whether files from another program are over the tree.
    fn has_files_over(&self) -> bool {
        self.dragging.drag.as_ref().is_some_and(|drag| drag.source == TreeDragSource::Files)
    }

    /// Follows files that another program lets be dragged over the window.
    fn drag_files(&mut self, event: &DragMoveEvent<ExternalPaths>, _window: &mut Window, context: &mut Context<'_, Self>) {
        // This is told wherever in the window they are.
        if !event.bounds.contains(&event.event.position) {
            self.leave_with_files(context);
            return;
        }
        if !self.has_files_over() {
            self.dragging.drag = Some(TreeDrag {
                source: TreeDragSource::Files,
                step: TreeDragStep::Moving,
                click: None,
                pointer: event.event.position,
                modifiers: event.event.modifiers,
                told: None,
                scrolling: None,
            });
            context.emit(TreeDragEvent::FilesEntered(event.drag(context).paths().to_vec()));
        }
        self.follow_drag(event.event.position, FileDragKeys::held(context, event.event.modifiers), context);
    }

    /// Drops the files from another program where the pointer is in `window`.
    fn drop_files(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        if self.has_files_over() {
            self.follow_drag(window.mouse_position(), FileDragKeys::held(context, window.modifiers()), context);
            self.finish_drag(TreeDragEvent::Dropped, context);
        }
    }

    /// Ends the drag of files from another program, which have left the tree.
    fn leave_with_files(&mut self, context: &mut Context<'_, Self>) {
        if self.has_files_over() {
            self.finish_drag(TreeDragEvent::Cancelled, context);
        }
    }

    /// Returns `element`, which holds the tree, taking files from other programs if rows can be dragged.
    pub(crate) fn with_files_from_outside(&self, element: Stateful<Div>, context: &Context<'_, Self>) -> Stateful<Div> {
        if !self.dragging.is_on {
            return element;
        }
        element
            .on_drag_move::<ExternalPaths>(context.listener(Self::drag_files))
            .on_drop::<ExternalPaths>(context.listener(|tree_view, _, window, drop_context| tree_view.drop_files(window, drop_context)))
            .on_file_drop_exit(context.listener(|tree_view, _, _, exit_context| tree_view.leave_with_files(exit_context)))
    }

    /// Returns what follows the pointer while the button is down on a row, with the look of the pointer, for the tree view drawn in `window`.
    pub(crate) fn render_drag(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Vec<AnyElement> {
        let Some(drag) = self.dragging.drag.as_ref().filter(|drag| drag.source == TreeDragSource::Row) else { return Vec::new() };
        let (moved, released, cancelled) = (context.entity(), context.entity(), context.entity());
        let mut parts = vec![cancellable_pointer_capture(
            move |event, _, app| moved.update(app, |tree_view, move_context| tree_view.drag_row(event, move_context)),
            move |event, _, app| released.update(app, |tree_view, release_context| tree_view.release_row(event, release_context)),
            move |_, app| cancelled.update(app, Self::cancel_drag),
        )];
        if drag.step == TreeDragStep::Moving {
            let style = if self.dragging.look.effect.is_some() { CursorStyle::Arrow } else { CursorStyle::OperationNotAllowed };
            let look = canvas(|_, _, _| (), move |_, (), paint_window, _| paint_window.set_window_cursor_style(style));
            parts.push(look.absolute().size_0().into_any_element());
            parts.extend(match self.dragging.look.effect {
                Some(DropEffect::Copy) => Some(copy_badge("tree-drag-copy-badge", drag.pointer, theme, window)),
                Some(DropEffect::Link) => Some(link_badge("tree-drag-link-badge", drag.pointer, theme, window)),
                Some(DropEffect::Move) | None => None,
            });
        }
        parts
    }
}
