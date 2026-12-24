//! The [`FloatingToolWindow`] type: a tool window group in its own window (DOCK-009 to DOCK-011, DOCK-028, DOCK-031).

use std::fmt;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Styled as _, Subscription, Window,
    WindowBounds, WindowKind, WindowOptions, div, point, px,
};

use crate::{
    ActiveTheme, DockingEvent, DockingService, FloatingGroup, GroupId, MenuPopup, MenuPopupEvent, Monitor, MonitorId, ToolWindowId, WindowActivation,
    focus_holder::FocusHolder,
    key_bindings::run_shortcut,
    modal_dialog::modal_blocker,
    text_field_in_use::TextFieldInUse,
    to_color,
    tool_window_frame::{FramePlace, position_menu_items, render_group_frame},
    tool_window_in_use::ToolWindowFocusWatch,
    window_placing::{Placing, own_place, to_bounds, to_place},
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
    /// The arrangement that is drawn, as the number of switches up to it.
    switch_count: usize,
    /// Records which tool window gets the focus in this window.
    focus_watch: ToolWindowFocusWatch,
    /// What held the focus of this window last.
    focus_holder: FocusHolder,
    /// Where the window was when its place was last taken note of, or when it opened; `None` while Rustide itself moves it.
    last_bounds: Option<Bounds<Pixels>>,
    /// The monitor that the window is on. It is looked up only when that changes, not at every step of a move.
    monitor: Option<MonitorId>,
    /// Whether the place in the layout is that of the window, because the user has moved or resized it.
    is_moved: bool,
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
                this.follow_arrangement(window, context);
                context.notify();
            }),
            context.subscribe_in(&docking, window, |this, _, event: &DockingEvent, window, context| match *event {
                DockingEvent::FocusRequested(id) if this.holds(id, context) => {
                    this.focus(id, window, context);
                    TextFieldInUse::go_on_in(window, context);
                    WindowActivation::follow_focus(window, context);
                }
                DockingEvent::PositionMenuRequested(id) => this.open_position_menu(id, window, context),
                DockingEvent::FocusRequested(_) | DockingEvent::Closed(_) | DockingEvent::WorkGoesOnInMainWindow | DockingEvent::FloatingWindowMoved(_) => {}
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
            context.observe_window_bounds(window, Self::bounds_changed),
            context.observe_window_display(window, Self::monitor_changed),
        ];
        WindowActivation::report(window, context);
        let mut focus_watch = ToolWindowFocusWatch::default();
        focus_watch.watch(&docking, window, context);
        let opens_in_front = docking.read(context).takes_focus_when_opened(group);
        let switch_count = docking.read(context).switch_count();
        let floating = Self {
            docking,
            group,
            position_menu: None,
            switch_count,
            focus_watch,
            focus_holder: FocusHolder::default(),
            last_bounds: Some(window.bounds()),
            monitor: Monitor::id_of(window, context),
            is_moved: false,
            _subscriptions: subscriptions,
        };
        if opens_in_front {
            floating.focus_shown(window, context);
        }
        floating
    }

    /// Closes the window position menu when another arrangement is in force, in which its tool window may be elsewhere (DOCK-064).
    fn follow_arrangement(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let switch_count = self.docking.read(context).switch_count();
        if self.switch_count == switch_count {
            return;
        }
        self.switch_count = switch_count;
        if let Some((popup, _)) = &self.position_menu {
            popup.clone().update(context, |menu, menu_context| menu.dismiss(window, menu_context));
        }
    }

    /// Takes note that Rustide itself moves the window, which is no change of its place in the layout (DOCK-051).
    pub(crate) fn placed(&mut self, step: Placing, window: &Window, _context: &mut Context<'_, Self>) {
        self.last_bounds = match step {
            Placing::Begins => None,
            Placing::Ended => Some(window.bounds()),
        };
    }

    /// Records in the layout where the user has moved or resized the window. The window manager has already done it, so this is no command: that would move the
    /// window a second time.
    fn bounds_changed(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(bounds) = own_place(window).filter(|bounds| self.last_bounds.is_some_and(|last| last != *bounds)) else { return };
        self.last_bounds = Some(bounds);
        self.is_moved = true;
        self.record(bounds, context);
    }

    /// Takes note that the window is on another monitor, which gpui says only after the step that brought it there.
    fn monitor_changed(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.monitor = Monitor::id_of(window, context);
        if let Some(bounds) = own_place(window).filter(|_| self.is_moved) {
            self.record(bounds, context);
        }
    }

    /// Records in the layout that the window is at `bounds` of its monitor.
    fn record(&self, bounds: Bounds<Pixels>, context: &mut Context<'_, Self>) {
        let (group, monitor) = (self.group, self.monitor.clone());
        let recorded = self.docking.update(context, |service, docking_context| {
            service.move_floating(group, to_place(bounds))?;
            docking_context.emit(DockingEvent::FloatingWindowMoved(group));
            monitor.map_or(Ok(()), |id| service.set_monitor(group, id))
        });
        if let Err(error) = recorded {
            tracing::debug!(%error, "a floating window moved after its group docked");
        }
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
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(to_bounds(group.bounds))),
        titlebar: None,
        focus: is_in_front,
        kind: WindowKind::Floating,
        display_id: Monitor::at(group.bounds, group.monitor.as_ref(), monitors).map(|monitor| monitor.display),
        ..WindowOptions::default()
    }
}
