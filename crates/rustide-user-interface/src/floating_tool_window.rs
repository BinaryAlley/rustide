//! The [`FloatingToolWindow`] type: a tool window group in its own window (DOCK-009 to DOCK-011, DOCK-028, DOCK-031, DOCK-071).

use std::fmt;

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, Subscription, Window, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div, point, px, size,
};
use rustide_commands::CommandArguments;
use rustide_theme::ThemeMetrics;

use crate::{
    ActiveTheme, CLOSE_TOOL_WINDOW, CommandDispatcher, DockingEvent, DockingService, FloatingGroup, FloatingHost, FloatingWindowSize, GroupId, MenuPopup,
    MenuPopupEvent, ModalDialog, Monitor, MonitorId, ToolWindowId, WindowActivation,
    floating_tab_rows::FloatingTabRows,
    focus_holder::FocusHolder,
    key_bindings::run_shortcut,
    modal_dialog::modal_blocker,
    program_window_options,
    resize_edges::resize_edges,
    text_field_in_use::TextFieldInUse,
    to_color,
    tool_window_frame::{FramePlace, position_menu_items, render_group_frame},
    tool_window_in_use::{ToolWindowFocusWatch, ToolWindowInUse},
    window_placing::{Placing, own_place, to_bounds, to_place},
};

/// A floating tool window group, drawn in its own window. The window moves by its title bar; where it ends up is
/// kept in the layout, or only its size where the desktop tells no more (DOCK-071).
pub struct FloatingToolWindow {
    /// The layout and the registered tool windows.
    docking: Entity<DockingService>,
    /// The floating group this window shows.
    group: GroupId,
    /// The row of tabs of the group, whose tabs can be dragged along it (DOCK-077).
    tab_rows: Entity<FloatingTabRows>,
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
    /// The title that the desktop has for the window, or `None` where it is not told, because the window is no entry of the taskbar.
    desktop_title: Option<SharedString>,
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
        let mut subscriptions = Self::subscribe(&docking, window, context);
        let tab_rows = context.new(|rows_context| FloatingTabRows::new(docking.clone(), rows_context));
        subscriptions.push(context.observe(&tab_rows, |_, _, context| context.notify()));
        WindowActivation::report(window, context);
        let mut focus_watch = ToolWindowFocusWatch::default();
        focus_watch.watch(&docking, window, context);
        let opens_in_front = docking.read(context).takes_focus_when_opened(group);
        let switch_count = docking.read(context).switch_count();
        let was_panel = docking.read(context).floating_host() == FloatingHost::MainWindow;
        if was_panel {
            close_from_desktop(&docking, group, window, context);
        }
        let mut floating = Self {
            docking,
            group,
            tab_rows,
            position_menu: None,
            switch_count,
            focus_watch,
            focus_holder: FocusHolder::default(),
            last_bounds: Some(window.bounds()),
            monitor: Monitor::id_of(window, context),
            is_moved: false,
            desktop_title: was_panel.then(SharedString::default),
            _subscriptions: subscriptions,
        };
        floating.show_desktop_title(window, context);
        if opens_in_front {
            floating.focus_shown(window, context);
        }
        floating
    }

    /// Subscribes the window to everything that changes what it shows, its focus or its place.
    fn subscribe(docking: &Entity<DockingService>, window: &mut Window, context: &mut Context<'_, Self>) -> Vec<Subscription> {
        vec![
            context.observe_in(docking, window, |this, docking, window, context| {
                this.focus_watch.watch(&docking, window, context);
                this.follow_arrangement(window, context);
                this.show_desktop_title(window, context);
                context.notify();
            }),
            context.subscribe_in(docking, window, |this, _, event: &DockingEvent, window, context| match *event {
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
            // The title bar of the tool window in use is marked (DOCK-072).
            context.observe_global::<ToolWindowInUse>(|_, context| context.notify()),
            context.observe_window_bounds(window, Self::bounds_changed),
            context.observe_window_display(window, Self::monitor_changed),
            // The desktop can begin to draw a frame, or stop, which decides whether the window has edges of its own (DOCK-071).
            context.observe_window_appearance(window, |_, _, context| context.notify()),
        ]
    }

    /// Returns whether the window was a panel inside the main window (DOCK-071).
    const fn was_panel(&self) -> bool {
        self.desktop_title.is_some()
    }

    /// Gives the desktop the title of the tool window in view for the taskbar, when it is another one than before (DOCK-071).
    fn show_desktop_title(&mut self, window: &mut Window, app: &App) {
        let service = self.docking.read(app);
        let title = shown_in(service, self.group).and_then(|id| service.tool_window(id)).map(|registered| registered.entry.title().clone());
        if let (Some(told), Some(new)) = (&mut self.desktop_title, title)
            && *told != new
        {
            window.set_window_title(&new);
            *told = new;
        }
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
        // Of a window that was a panel, only the size is kept.
        if self.was_panel() {
            return;
        }
        if let Some(bounds) = own_place(window).filter(|_| self.is_moved) {
            self.record(bounds, context);
        }
    }

    /// Records in the layout that the window is at `bounds` of its monitor, or how large it is when it was a panel, whose place stays (DOCK-071).
    fn record(&self, bounds: Bounds<Pixels>, context: &mut Context<'_, Self>) {
        let (group, was_panel) = (self.group, self.was_panel());
        let monitor = self.monitor.clone().filter(|_| !was_panel);
        let recorded = self.docking.update(context, |service, docking_context| {
            let place = to_place(bounds);
            if was_panel {
                service.own_window_resized(group, FloatingWindowSize { width: place.width, height: place.height })?;
            } else {
                service.move_floating(group, place)?;
            }
            docking_context.emit(DockingEvent::FloatingWindowMoved(group));
            monitor.map_or(Ok(()), |id| service.set_monitor(group, id))
        });
        if let Err(error) = recorded {
            tracing::debug!(%error, "a floating window moved after its group docked");
        }
    }

    /// Returns whether the tool window `id` is in this window's group, and that has not become a panel, which it does just before this window closes.
    fn holds(&self, id: ToolWindowId, app: &App) -> bool {
        let service = self.docking.read(app);
        service.is_in_own_window(id) && service.layout().group_of(id).is_some_and(|group| group.id == self.group)
    }

    /// Gives the focus of this window to `id` when it is in this window's group.
    fn focus(&self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.holds(id, context) {
            return;
        }
        if let Some(handle) = self.docking.read(context).focus_target(id) {
            window.focus(&handle, context);
        }
    }

    /// Gives the focus of this window to the tool window that its group shows.
    fn focus_shown(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(shown) = shown_in(self.docking.read(context), self.group) {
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
        let place = if self.was_panel() { FramePlace::Undocked } else { FramePlace::Floating };
        // The desktop moves the window by its title bar.
        let hooks = FloatingTabRows::hooks(&self.tab_rows, self.group, |_, _, _| {}, context);
        let frame = group.and_then(|group| render_group_frame(&group, &docking, place, Some(&hooks), window, context));
        // A maximized window has no border that could be dragged.
        let edges = if self.was_panel() && !window.is_maximized() { resize_edges(&theme, window) } else { Vec::new() };
        let edges = (!edges.is_empty()).then(|| div().debug_selector(|| "own-window-edges".to_owned()).absolute().inset_0().children(edges));
        div()
            .on_action(run_shortcut)
            .size_full()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_secondary))
            .children(frame)
            .children(FloatingTabRows::listener(&self.tab_rows, context))
            .children(edges)
            .children(self.position_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(modal_blocker(window, context))
    }
}

/// Returns the tool window that the floating group `group` shows.
fn shown_in(service: &DockingService, group: GroupId) -> Option<ToolWindowId> {
    let layout = service.layout();
    layout.group(group).and_then(|found| layout.shown_window(found))
}

/// Makes the desktop's way to close `window`, which shows `group`, close every tool window in it, as the close button of a window does (DOCK-071). While
/// another window waits for an answer, nothing closes (QUESTION-035).
fn close_from_desktop(docking: &Entity<DockingService>, group: GroupId, window: &Window, app: &App) {
    let docking = docking.clone();
    window.on_window_should_close(app, move |closed_window, close_app| {
        if let Some(shown) = shown_in(docking.read(close_app), group).filter(|_| !ModalDialog::blocks(closed_window, close_app)) {
            // The window goes with its last tool window. That is a task, so that it is not removed while the request of the desktop is handled.
            let arguments = CommandArguments::default().with("toolWindow", shown.as_str()).with("wholeGroup", "true");
            let close = async move |later_app: &mut AsyncApp| {
                let outcome = later_app.update(|task_app| CommandDispatcher::run(CLOSE_TOOL_WINDOW, &arguments, task_app));
                tracing::debug!(?outcome, "a floating window was closed from the desktop");
            };
            close_app.spawn(close).detach();
        }
        false
    });
}

/// Returns how to open a window of `window_size` that was a panel inside the main window: a window of the desktop like the main one, with an entry in the
/// taskbar, without a frame from the desktop, no smaller than a panel, and with the keys when `is_in_front` (DOCK-071). The desktop chooses the place.
pub(crate) fn undocked_window_options(window_size: FloatingWindowSize, is_in_front: bool, metrics: &ThemeMetrics, app: &App) -> WindowOptions {
    let mut options = program_window_options(app);
    options.window_bounds = Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(window_size.width), px(window_size.height)))));
    options.titlebar = None;
    options.focus = is_in_front;
    options.kind = WindowKind::Normal;
    options.window_min_size = Some(size(px(metrics.floating_panel_smallest_width.get()), px(metrics.slid_out_smallest_size.get())));
    options.window_decorations = Some(WindowDecorations::Client);
    options
}

/// Returns how to open the window of the floating `group`: at its place, on the monitor of `monitors` that the place is on, and with the keys when
/// `is_in_front`. gpui opens a window on the first monitor unless it is told the monitor, also when the place is on another one (DOCK-043).
pub fn floating_window_options(group: &FloatingGroup, is_in_front: bool, monitors: &[Monitor], app: &App) -> WindowOptions {
    let mut options = program_window_options(app);
    options.window_bounds = Some(WindowBounds::Windowed(to_bounds(group.bounds)));
    options.titlebar = None;
    options.focus = is_in_front;
    options.kind = WindowKind::Floating;
    options.display_id = Monitor::at(group.bounds, group.monitor.as_ref(), monitors).map(|monitor| monitor.display);
    options
}

#[cfg(test)]
#[path = "../tests/unit/floating_tool_window.rs"]
mod tests;
