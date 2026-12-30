//! The [`FloatingTabRows`] type: the rows of tabs of floating tool windows, whose tabs the user reorders by dragging (DOCK-077).

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{AnyElement, App, Bounds, Context, Entity, MouseDownEvent, Pixels, Point, Subscription, WeakEntity, Window};

use crate::{
    ActiveTheme, DockingService, GroupId, ToolWindowId,
    pointer_capture::cancellable_pointer_capture,
    tool_window_frame::{DragHandle, FrameHooks, HandlePress, TabsDrawn},
    tool_window_tab_drag::ToolWindowTabDrag,
};

/// A row of tabs as the last frame drew it, in window coordinates.
#[derive(Debug)]
struct DrawnRow {
    /// The tabs in the order that they show in.
    tabs: Vec<(ToolWindowId, Bounds<Pixels>)>,
    /// The whole row, with the free space behind the tabs.
    bounds: Bounds<Pixels>,
}

/// The rows of tabs of the floating groups that one window draws: of the one group in a window of its own, or of the panels in the main window.
///
/// Whoever draws the groups gives each of them the [`hooks`](Self::hooks), draws the [`listener`](Self::listener), and draws again when this changes. The dock
/// area has the same for the docked groups, where a tab can be pulled out, too.
#[derive(Debug)]
pub(crate) struct FloatingTabRows {
    /// The layout and the registered tool windows.
    docking: Entity<DockingService>,
    /// Where the row of each group is.
    drawn: Rc<RefCell<HashMap<GroupId, DrawnRow>>>,
    /// The tab that is pressed or dragged.
    drag: Option<ToolWindowTabDrag>,
    /// Ends the drag when the tabs are others.
    _subscription: Subscription,
}

impl FloatingTabRows {
    /// Creates the rows for groups of `docking`.
    pub(crate) fn new(docking: Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(&docking, |this, docking, context| {
            if this.drag.as_ref().is_some_and(|drag| drag.is_over(docking.read(context))) {
                this.end(context);
            }
        });
        Self { docking, drawn: Rc::default(), drag: None, _subscription: subscription }
    }

    /// Returns what the frame of `group` tells `rows`. A press on the title bar does what `on_title_press` says.
    pub(crate) fn hooks(
        rows: &Entity<Self>,
        group: GroupId,
        on_title_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
        app: &App,
    ) -> FrameHooks {
        let pressed_rows = rows.downgrade();
        let on_press: HandlePress = Rc::new(move |id, handle, event, window, press_app| match handle {
            DragHandle::TitleBar => on_title_press(event, window, press_app),
            DragHandle::Tab => update(&pressed_rows, press_app, |this, context| this.press(id, event.position, context)),
        });
        let drawn = Rc::clone(&rows.read(app).drawn);
        let on_tabs_drawn: TabsDrawn = Rc::new(move |tabs, bounds| {
            drawn.borrow_mut().insert(group, DrawnRow { tabs, bounds });
        });
        let dragged_tab = rows.read(app).drag.as_ref().and_then(|drag| drag.within(group));
        FrameHooks { on_press, on_tabs_drawn, dragged_tab }
    }

    /// Returns an element that follows the pointer anywhere in the window while a tab of `rows` is pressed or dragged.
    pub(crate) fn listener(rows: &Entity<Self>, app: &App) -> Option<AnyElement> {
        rows.read(app).drag.as_ref()?;
        let [moved_rows, released_rows, cancelled_rows] = [rows.downgrade(), rows.downgrade(), rows.downgrade()];
        Some(cancellable_pointer_capture(
            move |event, _, moved_app| update(&moved_rows, moved_app, |this, context| this.drag_moved(event.position, context)),
            move |_, _, released_app| update(&released_rows, released_app, Self::drag_ended),
            move |_, cancelled_app| update(&cancelled_rows, cancelled_app, Self::end),
        ))
    }

    /// Takes note of a press at `position` on the tab of `id`.
    fn press(&mut self, id: ToolWindowId, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        self.drag = ToolWindowTabDrag::new(id, position, self.docking.read(context));
        context.notify();
    }

    /// Follows the pointer to `position`: along the row, or away from it, where the tab is back at its place because it cannot be taken out of a floating group
    /// yet.
    fn drag_moved(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let pull_distance = ActiveTheme::of(context).metrics.tab_pull_distance.get();
        let Some(drag) = &mut self.drag else { return };
        let is_changed = {
            let mut drawn = self.drawn.borrow_mut();
            let Some(row) = drawn.get_mut(&drag.group()) else { return };
            if drag.is_along(row.bounds, position, pull_distance) { drag.follow(position, &mut row.tabs) } else { drag.pull_away(&mut row.tabs) }
        };
        if is_changed {
            let shown = drag.shown();
            drag.bring_into_view(&self.docking, context);
            self.docking.update(context, |service, _| service.set_drag(shown));
            context.notify();
        }
    }

    /// Lets the tab go where it shows.
    fn drag_ended(&mut self, context: &mut Context<'_, Self>) {
        let drag = self.drag.clone();
        self.end(context);
        if let Some(drag) = drag {
            drag.land(context);
        }
    }

    /// Ends the drag, if there is one, with the tab where it was.
    fn end(&mut self, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            self.docking.update(context, |service, _| service.set_drag(None));
            context.notify();
        }
    }
}

/// Runs `change` on `rows`, unless the window that draws them is gone.
fn update(rows: &WeakEntity<FloatingTabRows>, app: &mut App, change: impl FnOnce(&mut FloatingTabRows, &mut Context<'_, FloatingTabRows>)) {
    if rows.update(app, change).is_err() {
        tracing::debug!("the rows of tabs of the floating tool windows are gone");
    }
}
