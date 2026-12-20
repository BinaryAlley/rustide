//! The [`FloatingToolWindow`] type: a tool window group in its own window (DOCK-009 to DOCK-011, DOCK-028, DOCK-031).

use std::fmt;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window,
    WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};

use crate::{
    ActiveTheme, DockingEvent, DockingService, FloatingBounds, FloatingGroup, GroupId, MenuPopup, MenuPopupEvent, Monitor, ToolWindowId, WindowActivation,
    focus_holder::FocusHolder,
    key_bindings::run_shortcut,
    modal_dialog::modal_blocker,
    to_color,
    tool_window_frame::{FramePlace, position_menu_items, render_group_frame},
    tool_window_in_use::ToolWindowFocusWatch,
};

/// A floating tool window group, drawn in its own window. The window moves by its title bar; where it ends up is
/// kept in the layout.
pub struct FloatingToolWindow {
    /// The layout and the registered tool windows.
    docking: Entity<DockingService>,
    /// The floating group this window shows.
    group: GroupId,
    /// The open window position menu and its subscription.
    position_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Records which tool window gets the focus in this window.
    focus_watch: ToolWindowFocusWatch,
    /// What held the focus of this window last.
    focus_holder: FocusHolder,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for FloatingToolWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FloatingToolWindow").field("group", &self.group).finish_non_exhaustive()
    }
}

impl FloatingToolWindow {
    /// Creates the content of the window of the floating group `group`. The tool window it shows has the focus of this window from the start when the window
    /// opens in front, and gets it when the window comes to the front without one, so that shortcuts work at once (DOCK-045).
    pub fn new(docking: Entity<DockingService>, group: GroupId, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe_in(&docking, window, |this, docking, window, context| {
                this.focus_watch.watch(&docking, window, context);
                context.notify();
            }),
            context.subscribe_in(&docking, window, |this, _, event: &DockingEvent, window, context| match *event {
                DockingEvent::FocusRequested(id) => this.focus(id, window, context),
                DockingEvent::PositionMenuRequested(id) => this.open_position_menu(id, window, context),
                DockingEvent::Closed(_) | DockingEvent::WorkGoesOnInMainWindow => {}
            }),
            context.observe_window_activation(window, |this, window, context| {
                if window.is_window_active() && window.focused(context).is_none() {
                    this.focus_shown(window, context);
                }
            }),
            context.on_focus_lost(window, |this, window, context| {
                if window.is_window_active() && this.focus_holder.is_gone(window, context) {
                    this.docking.update(context, |_, docking_context| docking_context.emit(DockingEvent::WorkGoesOnInMainWindow));
                }
            }),
            // The window manager has already moved the window, so its new bounds go straight into the layout: running
            // a command for it would move the window a second time.
            context.observe_window_bounds(window, |this, window, context| {
                let bounds = window.bounds();
                let floating = FloatingBounds {
                    x: f32::from(bounds.origin.x),
                    y: f32::from(bounds.origin.y),
                    width: f32::from(bounds.size.width),
                    height: f32::from(bounds.size.height),
                };
                let monitors = Monitor::all(context);
                let monitor = Monitor::of(window, &monitors, context).map(|found| found.id.clone());
                let moved_group = this.group;
                let recorded = this.docking.update(context, |service, _| {
                    service.move_floating(moved_group, floating)?;
                    monitor.map_or(Ok(()), |id| service.set_monitor(moved_group, id))
                });
                if let Err(error) = recorded {
                    tracing::debug!(%error, "a floating window moved after its group docked");
                }
            }),
        ];
        WindowActivation::report(window, context);
        let mut focus_watch = ToolWindowFocusWatch::default();
        focus_watch.watch(&docking, window, context);
        let opens_in_front = docking.read(context).takes_focus_when_opened(group);
        let floating = Self { docking, group, position_menu: None, focus_watch, focus_holder: FocusHolder::default(), _subscriptions: subscriptions };
        if opens_in_front {
            floating.focus_shown(window, context);
        }
        floating
    }

    /// Returns whether the tool window `id` is in this window's group.
    fn holds(&self, id: ToolWindowId, app: &App) -> bool {
        self.docking.read(app).layout().group_of(id).is_some_and(|group| group.id == self.group)
    }

    /// Gives the focus of this window to `id` when it is in this window's group.
    fn focus(&self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.holds(id, context) {
            return;
        }
        if let Some(handle) = self.docking.read(context).tool_window(id).map(|registered| registered.entry.focus_handle().clone()) {
            window.focus(&handle, context);
        }
    }

    /// Gives the focus of this window to the tool window that its group shows.
    fn focus_shown(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let layout = self.docking.read(context).layout();
        if let Some(shown) = layout.group(self.group).and_then(|group| layout.shown_window(group)) {
            self.focus(shown, window, context);
        }
    }

    /// Opens the window position menu of `id` when it is in this window's group.
    fn open_position_menu(&mut self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        if !self.holds(id, context) || !service.layout().is_floating(id) {
            return;
        }
        let items = position_menu_items(service, id);
        let title_height = ActiveTheme::of(context).metrics.tool_window_title_height.get();
        let origin = point(window.viewport_size().width - px(50.0), px(title_height));
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.position_menu = None;
                context.notify();
            }
        });
        self.position_menu = Some((popup, subscription));
        context.notify();
    }
}

impl Render for FloatingToolWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.focus_holder.record(window, context);
        let theme = ActiveTheme::of(context);
        let group =
            self.docking.read(context).layout().floating().iter().find(|floating| floating.group.id == self.group).map(|floating| floating.group.clone());
        let docking = self.docking.clone();
        let frame = group.and_then(|group| render_group_frame(&group, &docking, FramePlace::Floating, None, window, context));
        div()
            .on_action(run_shortcut)
            .size_full()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_secondary))
            .children(frame)
            .children(self.position_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(modal_blocker(window, context))
    }
}

/// Returns how to open the window of the floating `group`: at its place, on the monitor of `monitors` that the place is on, and with the keys when
/// `is_in_front`. gpui opens a window on the first monitor unless it is told the monitor, also when the place is on another one (DOCK-043).
pub fn floating_window_options(group: &FloatingGroup, is_in_front: bool, monitors: &[Monitor]) -> WindowOptions {
    let FloatingBounds { x, y, width, height } = group.bounds;
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), size(px(width), px(height))))),
        titlebar: None,
        focus: is_in_front,
        kind: WindowKind::Floating,
        display_id: Monitor::at(group.bounds, group.monitor.as_ref(), monitors).map(|monitor| monitor.display),
        ..WindowOptions::default()
    }
}
