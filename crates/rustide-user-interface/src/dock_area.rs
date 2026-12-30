//! The [`DockArea`] type: the docked tool windows around the document well, the auto-hide strips, the slid-out
//! window, dragging with dock guides, and the floating windows (DOCK-001 to DOCK-036, DOCK-060).

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt,
    rc::Rc,
};

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, Div, ElementId, Entity, Focusable as _, Hsla, InteractiveElement as _, IntoElement,
    Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, TextRun, WeakEntity, Window, WindowOptions, canvas, deferred, div, font, point,
    prelude::FluentBuilder as _, px, svg,
};
use rustide_commands::CommandArguments;
use rustide_platform::NativeWindow;
use rustide_theme::{Theme, ThemeColor, ThemeMetrics};

use crate::{
    ActiveTheme, CommandDispatcher, DOCK_TOOL_WINDOW, DockCross, DockLayout, DockNode, DockPane, DockSide, DockTarget, DockingEvent, DockingService,
    DocumentWell, DocumentWellView, FLOAT, FloatingBounds, FloatingGroup, FloatingHost, FloatingMove, FloatingToolWindow, GroupId, MainWindow, MenuPopup,
    MenuPopupEvent, Monitor, PageWithTab, RESIZE_PANE, RESIZE_SLID_OUT_WINDOW, SHOW_TOOL_WINDOW, SLIDE_IN, SettingsRegistry, SplitAxis, ToolWindowId,
    WindowActivation, cross_guides,
    dock_guides::{DockGuides, place_among_tabs, tool_window_with_tab},
    dock_overlay::{DropPreview, ShownGuides, render_dock_overlay},
    docking_commands::{FLOATING_SIZE, SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER},
    drop_preview, edge_guides,
    floating_drag::FloatingDragWatch,
    floating_panels::room_of,
    floating_tool_window::undocked_window_options,
    floating_window_options,
    guide_window::GuideWindow,
    place_on_monitor,
    pointer_capture::{DRAG_THRESHOLD, cancellable_pointer_capture},
    shown_drag::ShownDrag,
    slid_out_place::SlidOutPlace,
    splitter_drag::{SizeLimits, SplitterDrag},
    text_field_in_use::TextFieldInUse,
    text_width, to_color,
    tool_window_frame::{DragHandle, FrameHooks, FramePlace, HandlePress, TabsDrawn, position_menu_items, render_group_frame, run_for, shown_mark},
    tool_window_in_use::{ToolWindowFocusWatch, ToolWindowInUse},
    tool_window_tab_drag::{ToolWindowTabDrag, distance_from_row},
    vertical_label::{LabelTurn, VerticalLabel},
    window_placing::{put_at, to_bounds, to_place},
};

/// Where the parts of the dock area were drawn in the last frame, in window coordinates.
#[derive(Debug, Default)]
struct DrawnBounds {
    /// The whole docked area.
    area: Option<Bounds<Pixels>>,
    /// Each node, by its path from the root.
    nodes: HashMap<Vec<usize>, Bounds<Pixels>>,
    /// Each pane, with its path.
    panes: HashMap<DockPane, (Vec<usize>, Bounds<Pixels>)>,
    /// The tabs of each docked group that has a row of them, in the order that they show in.
    tabs: HashMap<GroupId, Vec<(ToolWindowId, Bounds<Pixels>)>>,
    /// How wide the tab of each open tool window is in a row of tabs, wherever the window is now.
    tab_widths: HashMap<ToolWindowId, Pixels>,
}

impl DrawnBounds {
    /// Forgets where the parts were, because they are drawn anew, with tabs that are as wide as `tab_widths` say.
    fn begin_frame(&mut self, tab_widths: HashMap<ToolWindowId, Pixels>) {
        self.nodes.clear();
        self.panes.clear();
        self.tabs.clear();
        self.tab_widths = tab_widths;
    }

    /// Returns where the pane of `group` is, if it is docked and takes space.
    fn group(&self, group: GroupId) -> Option<Bounds<Pixels>> {
        self.panes.get(&DockPane::Group(group)).map(|(_, bounds)| *bounds)
    }

    /// Returns the docked group whose pane is at `position`, with where that is.
    fn group_at(&self, position: Point<Pixels>) -> Option<(GroupId, Bounds<Pixels>)> {
        self.panes.iter().find_map(|(pane, (_, bounds))| match pane {
            DockPane::Group(group) if bounds.contains(&position) => Some((*group, *bounds)),
            DockPane::Group(_) | DockPane::Documents => None,
        })
    }

    /// Returns how wide the tabs of `windows` are together.
    fn tabs_width<'windows>(&self, windows: impl IntoIterator<Item = &'windows ToolWindowId>) -> Pixels {
        windows.into_iter().filter_map(|id| self.tab_widths.get(id)).fold(px(0.0), |sum, width| sum + *width)
    }

    /// Returns the cross over `pane`.
    fn cross(&self, pane: DockPane, metrics: &ThemeMetrics) -> Option<DockCross> {
        self.panes.get(&pane).map(|(_, bounds)| cross_guides(pane, *bounds, metrics))
    }

    /// Returns the pane that the cross belongs over while the pointer is at `position`: `shown`, which it is over now, as long as the pointer is on its plate
    /// (DOCK-058), and otherwise the pane under the pointer (DOCK-013).
    fn pane_of_cross(&self, shown: Option<DockPane>, position: Point<Pixels>, metrics: &ThemeMetrics) -> Option<DockPane> {
        shown
            .filter(|pane| self.cross(*pane, metrics).is_some_and(|cross| cross.is_on_plate(position, metrics)))
            .or_else(|| self.panes.iter().find(|(_, (_, bounds))| bounds.contains(&position)).map(|(pane, _)| *pane))
    }
}

/// What a splitter resizes.
#[derive(Debug, Clone, PartialEq)]
enum Resized {
    /// The two panes beside the splitter (DOCK-019). The size in the drag is that of the one before it.
    Panes {
        /// The path of the split.
        path: Vec<usize>,
        /// The child before the splitter.
        index: usize,
        /// The size of both panes together, along the axis.
        total: f32,
        /// Where the splitter is.
        strip: Bounds<Pixels>,
        /// The layout that the splitter belongs to. The drag ends with it, because the path and the child can be those of other panes then.
        layout: Box<DockLayout>,
    },
    /// The window that is slid out (DOCK-060).
    SlidOut(ToolWindowId),
}

/// A drag in progress.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// A splitter is pressed, and a line follows the pointer once it moves (DOCK-019, DOCK-060).
    Splitter {
        /// What gets another size when the button is released.
        resized: Resized,
        /// The splitter.
        drag: SplitterDrag,
    },
    /// A title bar is pressed; it becomes a window drag once the pointer moves far enough.
    Pressed {
        /// The tool window.
        id: ToolWindowId,
        /// Where the press was.
        start: Point<Pixels>,
    },
    /// A tab is pressed or dragged along its row (DOCK-077); it becomes a window drag once the pointer is far enough from the row (DOCK-063).
    Tab(ToolWindowTabDrag),
    /// A tool window is dragged over the dock guides (DOCK-013 to DOCK-017).
    Window {
        /// The tool window.
        id: ToolWindowId,
        /// Where the pointer is on the dragged pane, from its top left corner.
        grab: Point<Pixels>,
        /// The dragged pane's size, which it keeps when it floats.
        pane_size: Option<gpui::Size<Pixels>>,
        /// Where the pointer is.
        aim: Aim,
        /// The tab that the window was pulled out by, which goes on being dragged along its row when the pointer is back there; `None` for a title bar.
        tab: Option<ToolWindowTabDrag>,
    },
    /// The system moves the window of a floating group, over guides in a window of their own (DOCK-055), or the user moves its panel inside the main window
    /// (DOCK-070).
    Floating {
        /// The group.
        group: GroupId,
        /// Where the pointer is.
        aim: Aim,
        /// The window of the guides; `None` when they are drawn in the main window, above the panel.
        guides: Option<Entity<GuideWindow>>,
    },
}

/// Where the pointer is while a window is dragged, for the guides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Aim {
    /// The pointer; `None` while it is not over the main window, or over another window that covers it.
    position: Option<Point<Pixels>>,
    /// Whether Ctrl is held, which keeps the window from docking (DOCK-027).
    is_docking_suppressed: bool,
    /// The pane that the cross of targets is over.
    pane: Option<DockPane>,
}

impl Aim {
    /// Returns the aim once the pointer is at `position` with Ctrl held or not, over the panes as they are `drawn`.
    fn moved(self, position: Option<Point<Pixels>>, is_control_held: bool, drawn: &DrawnBounds, metrics: &ThemeMetrics) -> Self {
        // While the guides are hidden, there is no cross that could wait for the pointer.
        let shown = self.pane.filter(|_| !self.is_docking_suppressed);
        let pane = position.and_then(|pointer| drawn.pane_of_cross(shown, pointer, metrics));
        Self { position, is_docking_suppressed: is_control_held, pane }
    }
}

/// A floating group whose window is open.
#[derive(Debug)]
struct OpenFloatingWindow {
    /// The window.
    window: AnyWindowHandle,
    /// What tells of its moves, where the system does.
    _drag_watch: Option<FloatingDragWatch>,
}

/// The docked tool windows around the document well, and everything that moves them.
pub struct DockArea {
    /// The window that the area is drawn in.
    main_window: AnyWindowHandle,
    /// The document tabs and the active document, drawn where the layout has the document well.
    document_well: Entity<DocumentWellView>,
    /// The layout and the registered tool windows.
    docking: Entity<DockingService>,
    /// Where the parts were drawn in the last frame.
    drawn: Rc<RefCell<DrawnBounds>>,
    /// The drag in progress.
    drag: Option<Drag>,
    /// The open window position menu and its subscription.
    position_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The windows of the floating groups.
    floating_windows: BTreeMap<GroupId, OpenFloatingWindow>,
    /// The floating groups whose windows are being opened.
    opening: BTreeSet<GroupId>,
    /// The arrangement that is drawn, as the number of switches up to it.
    switch_count: usize,
    /// The floating group whose drag was ended here while the system goes on with it, until the system says that it is over.
    abandoned_drag: Option<GroupId>,
    /// Records which tool window gets the focus in the main window.
    focus_watch: ToolWindowFocusWatch,
    /// The subscriptions that keep the area up to date.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for DockArea {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DockArea").field("drag", &self.drag).field("floating_windows", &self.floating_windows.len()).finish_non_exhaustive()
    }
}

impl DockArea {
    /// Creates the dock area drawing the layout of `docking`.
    pub fn new(docking: Entity<DockingService>, documents: Entity<DocumentWell>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let document_well = context.new(|well_context| DocumentWellView::new(documents, window, well_context));
        let subscriptions = vec![
            context.observe_in(&docking, window, |this, docking, window, context| {
                this.focus_watch.watch(&docking, window, context);
                this.follow_arrangement(window, context);
                this.sync_floating_windows(context);
                this.end_outdated_splitter_drag(context);
                this.end_outdated_tab_drag(context);
                context.notify();
            }),
            context.subscribe_in(&docking, window, |this, _, event: &DockingEvent, window, context| match *event {
                DockingEvent::FocusRequested(id) => this.focus(id, window, context),
                DockingEvent::PositionMenuRequested(id) => this.open_position_menu(id, window, context),
                DockingEvent::Closed(_) | DockingEvent::WorkGoesOnInMainWindow | DockingEvent::FloatingWindowMoved(_) => {}
            }),
            // The title bar of the tool window in use is marked (DOCK-072).
            context.observe_global::<ToolWindowInUse>(|_, context| context.notify()),
        ];
        let mut focus_watch = ToolWindowFocusWatch::default();
        focus_watch.watch(&docking, window, context);
        let switch_count = docking.read(context).switch_count();
        let mut area = Self {
            main_window: window.window_handle(),
            docking,
            document_well,
            drawn: Rc::default(),
            drag: None,
            position_menu: None,
            floating_windows: BTreeMap::new(),
            opening: BTreeSet::new(),
            switch_count,
            abandoned_drag: None,
            focus_watch,
            _subscriptions: subscriptions,
        };
        // In a layout that was kept, some windows float from the start (DOCK-049).
        area.sync_floating_windows(context);
        area
    }

    /// Gives the focus to `id` when it is drawn in this window, also when the user worked in another one.
    fn focus(&self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        if self.is_in_other_window(id, context) {
            return;
        }
        if let Some(handle) = service.focus_target(id) {
            window.focus(&handle, context);
            TextFieldInUse::go_on_in(window, context);
            WindowActivation::follow_focus(window, context);
        }
    }

    /// Returns whether `id` floats in a window of its own, which does itself what is to be done there.
    fn is_in_other_window(&self, id: ToolWindowId, app: &App) -> bool {
        self.docking.read(app).is_in_own_window(id)
    }

    /// Opens the window position menu of `id` below its title bar's position button (DOCK-020, DOCK-021).
    fn open_position_menu(&mut self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        if self.is_in_other_window(id, context) {
            return;
        }
        let items = position_menu_items(service, id);
        let group = service.layout().group_of(id).map(|group| group.id);
        let panel = group.and_then(|found| service.open_floating_group(found)).map(|floating| to_bounds(room_of(window, context).shown(floating.bounds)));
        let group_bounds = panel.or_else(|| group.and_then(|found| self.drawn.borrow().group(found)));
        let title_height = ActiveTheme::of(context).metrics.tool_window_title_height.get();
        let origin = group_bounds.map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.right() - px(50.0), bounds.top() + px(title_height)));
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

    /// Ends every drag without a change and closes the window position menu when another arrangement is in force: what they act on may be gone (DOCK-064).
    fn follow_arrangement(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let switch_count = self.docking.read(context).switch_count();
        if self.switch_count == switch_count {
            return;
        }
        self.switch_count = switch_count;
        if let Some(Drag::Floating { group, guides, .. }) = &self.drag {
            // The system goes on with the drag of a window of its own. That of a panel is over, because the panels end it, too (DOCK-070).
            self.abandoned_drag = guides.is_some().then_some(*group);
            self.end_floating_drag(context);
        }
        self.drag_cancelled(context);
        if let Some((popup, _)) = &self.position_menu {
            popup.clone().update(context, |menu, menu_context| menu.dismiss(window, menu_context));
        }
    }

    /// Opens a window for every floating group that has none and an open window, and closes the windows of groups
    /// that no longer float (DOCK-009, DOCK-031). When one of those had the keyboard, the main window gets it (DOCK-044).
    ///
    /// A drag of a group that no longer floats, or of a panel that is one no longer, is over, too. No window opens for a group that is a panel inside the main
    /// window (DOCK-070, DOCK-071).
    fn sync_floating_windows(&mut self, context: &mut Context<'_, Self>) {
        if self.is_floating_drag_over(context) {
            self.end_floating_drag(context);
        }
        let service = self.docking.read(context);
        let has_window =
            |floating: &&FloatingGroup| service.host_of(floating) == FloatingHost::OwnWindow && !service.layout().open_windows(&floating.group).is_empty();
        let wanted: Vec<FloatingGroup> = service.layout().floating().iter().filter(has_window).cloned().collect();
        let stale: Vec<GroupId> = self.floating_windows.keys().copied().filter(|group| !wanted.iter().any(|floating| floating.group.id == *group)).collect();
        for group in stale {
            if let Some(OpenFloatingWindow { window: handle, .. }) = self.floating_windows.remove(&group) {
                if context.active_window() == Some(handle) {
                    self.docking.update(context, |_, docking_context| docking_context.emit(DockingEvent::WorkGoesOnInMainWindow));
                }
                let closed = handle.update(context, |_, window, _| window.remove_window());
                if closed.is_err() {
                    tracing::debug!(group = group.0, "a floating window was already closed");
                }
            }
        }
        for floating in wanted {
            if self.floating_windows.contains_key(&floating.group.id) || self.opening.contains(&floating.group.id) {
                continue;
            }
            self.open_floating_window(&floating, context);
        }
    }

    /// Returns how to open the window of the `floating` group: at its place, or where its title bar can be reached when that is not so there, which come with
    /// the scale of the monitor there. Where the desktop chooses the place, there is only the size (DOCK-071).
    fn opening_of(&self, floating: &FloatingGroup, app: &App) -> (WindowOptions, Option<(FloatingBounds, f32)>) {
        let service = self.docking.read(app);
        let is_in_front = service.takes_focus_when_opened(floating.group.id);
        let metrics = ActiveTheme::of(app).metrics;
        if let (FloatingHost::MainWindow, Some(size)) = (service.floating_host(), floating.window_size) {
            return (undocked_window_options(size, is_in_front, &metrics, app), None);
        }
        let monitors = Monitor::all(app);
        let reachable = Monitor::reachable(floating.bounds, floating.monitor.as_ref(), metrics.tool_window_title_height.get(), &monitors);
        let (bounds, scale_factor) = reachable.as_ref().map_or((floating.bounds, 1.0), |(monitor, bounds)| (*bounds, monitor.scale_factor));
        let monitor = reachable.map(|(monitor, _)| monitor.id.clone());
        let shown = FloatingGroup { bounds, monitor, ..floating.clone() };
        (floating_window_options(&shown, is_in_front, &monitors, app), Some((bounds, scale_factor)))
    }

    /// Opens the window of the `floating` group. When it cannot be at its place, the layout keeps that, so that the window is back at it once its monitor is
    /// (DOCK-051). It closes again when the main window is gone before it is there.
    fn open_floating_window(&mut self, floating: &FloatingGroup, context: &mut Context<'_, Self>) {
        let docking = self.docking.clone();
        let group = floating.group.id;
        let (options, place) = self.opening_of(floating, context);
        // A window that was a panel tells nothing of its moves, and does not dock by them.
        let is_watched = place.is_some();
        let opening = context.open_window(options, move |window, window_context| {
            window_context.new(|view_context| FloatingToolWindow::new(docking, group, window, view_context))
        });
        self.opening.insert(group);
        context
            .spawn(async move |this, task_context| {
                let opened = opening.await;
                let window = opened.as_ref().ok().copied();
                if let Some((window, (bounds, scale_factor))) = window.zip(place) {
                    put_at(window, bounds, scale_factor, task_context, FloatingToolWindow::placed);
                }
                let recorded = this.update(task_context, |this, this_context| {
                    this.opening.remove(&group);
                    match opened {
                        Ok(handle) => {
                            let area = this_context.weak_entity();
                            let start = || FloatingDragWatch::start(handle.into(), group, this.main_window, area, this_context);
                            let drag_watch = if is_watched { start() } else { None };
                            this.floating_windows.insert(group, OpenFloatingWindow { window: handle.into(), _drag_watch: drag_watch });
                        }
                        Err(error) => tracing::warn!(%error, "a floating tool window could not be opened"),
                    }
                    this.sync_floating_windows(this_context);
                });
                if recorded.is_err()
                    && let Some(window) = window
                {
                    // The main window closed meanwhile, and no floating window outlives it (EXITING-002).
                    if window.update(task_context, |_, orphan, _| orphan.remove_window()).is_err() {
                        tracing::debug!("a floating window that nobody needs was closed already");
                    }
                }
            })
            .detach();
    }

    /// Starts watching a press on `handle` of the tool window `id`.
    fn press_handle(&mut self, id: ToolWindowId, handle: DragHandle, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        self.drag = match handle {
            DragHandle::TitleBar => Some(Drag::Pressed { id, start: position }),
            DragHandle::Tab => ToolWindowTabDrag::new(id, position, self.docking.read(context)).map(Drag::Tab),
        };
        context.notify();
    }

    /// Follows the pointer to `position` after a press on the tab of `tab`: along the row of tabs, whose order changes (DOCK-077), or away from it, where the
    /// drag of the window begins (DOCK-063).
    fn pull_tab(&mut self, mut tab: ToolWindowTabDrag, position: Point<Pixels>, is_control_held: bool, context: &mut Context<'_, Self>) {
        let metrics = ActiveTheme::of(context).metrics;
        let mut drawn = self.drawn.borrow_mut();
        let Some(row) = drawn.group(tab.group()).map(|pane| row_of_tabs(pane, &metrics)) else { return };
        let Some(tabs) = drawn.tabs.get_mut(&tab.group()) else { return };
        if !tab.is_along(row, position, metrics.tab_pull_distance.get()) {
            tab.pull_away(tabs);
            drop(drawn);
            self.begin_window_drag((tab.id(), tab.start()), Some(tab), position, is_control_held, context);
            return;
        }
        let is_changed = tab.follow(position, tabs);
        drop(drawn);
        if is_changed {
            tab.bring_into_view(&self.docking, context);
            context.notify();
        }
        self.drag = Some(Drag::Tab(tab));
        self.tell_drag(context);
    }

    /// Returns whether the pointer at `position` is on the row that `tab` was pulled out of, where nothing keeps it from being dragged along that again:
    /// neither a dock target over the row nor Ctrl.
    fn is_back_on_row(&self, tab: &ToolWindowTabDrag, position: Point<Pixels>, app: &App) -> bool {
        let metrics = ActiveTheme::of(app).metrics;
        let is_free = self.guides(&metrics).is_some_and(|(guides, pointer)| guides.at(pointer, &metrics).is_none());
        let row = self.drawn.borrow().group(tab.group()).map(|pane| row_of_tabs(pane, &metrics));
        is_free && !tab.is_over(self.docking.read(app)) && row.is_some_and(|bounds| distance_from_row(bounds, position) <= 0.0)
    }

    /// Begins the drag of the tool window `id`, which was pressed at `start`, with the pointer at `position`. `tab` is its tab when it was pulled out by that.
    fn begin_window_drag(
        &mut self,
        (id, start): (ToolWindowId, Point<Pixels>),
        tab: Option<ToolWindowTabDrag>,
        position: Point<Pixels>,
        is_control_held: bool,
        context: &mut Context<'_, Self>,
    ) {
        let metrics = ActiveTheme::of(context).metrics;
        let drawn = self.drawn.borrow();
        let pane = self.docking.read(context).layout().group_of(id).and_then(|group| drawn.group(group.id));
        let grab = pane.map_or_else(|| point(px(0.0), px(0.0)), |bounds| start - bounds.origin);
        let aim = Aim::default().moved(Some(position), is_control_held, &drawn, &metrics);
        drop(drawn);
        self.drag = Some(Drag::Window { id, grab, pane_size: pane.map(|bounds| bounds.size), aim, tab });
        self.tell_drag(context);
        context.notify();
    }

    /// Starts moving the splitter after child `index` of the split at `path` (DOCK-019).
    fn press_splitter(&mut self, path: Vec<usize>, index: usize, axis: SplitAxis, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let metrics = ActiveTheme::of(context).metrics;
        let layout = self.docking.read(context).layout();
        let Some(DockNode::Split(split)) = layout.root().at(&path) else { return };
        let next = split.children.iter().enumerate().skip(index.saturating_add(1)).find(|(_, child)| layout.takes_space(&child.node));
        let (Some(first), Some((next, second))) = (split.children.get(index), next) else { return };
        let [least_first, least_second] = [first, second].map(|child| layout.least_size(&child.node, axis, &metrics));
        let drawn = self.drawn.borrow();
        let bounds_of = |child: usize| drawn.nodes.get(&[path.as_slice(), &[child]].concat()).copied();
        let (Some(before), Some(after)) = (bounds_of(index), bounds_of(next)) else { return };
        drop(drawn);
        let width = px(metrics.splitter_width.get());
        let (size, other, strip) = match axis {
            SplitAxis::Row => (before.size.width, after.size.width, Bounds::new(point(before.right(), before.top()), gpui::size(width, before.size.height))),
            SplitAxis::Column => {
                (before.size.height, after.size.height, Bounds::new(point(before.left(), before.bottom()), gpui::size(before.size.width, width)))
            }
        };
        let total = f32::from(size + other);
        let limits = SizeLimits { least: least_first, greatest: total - least_second };
        let drag = SplitterDrag::new(axis, true, position, f32::from(size), limits);
        self.drag = Some(Drag::Splitter { resized: Resized::Panes { path, index, total, strip, layout: Box::new(layout.clone()) }, drag });
        context.notify();
    }

    /// Starts the `drag` of the splitter beside the window `id` that is slid out (DOCK-060).
    fn press_slid_out_splitter(&mut self, id: ToolWindowId, drag: SplitterDrag, context: &mut Context<'_, Self>) {
        self.drag = Some(Drag::Splitter { resized: Resized::SlidOut(id), drag });
        context.notify();
    }

    /// Ends the drag of a splitter between panes when the layout is another one than when it was pressed, such as after an agent has closed a pane (DOCK-019).
    fn end_outdated_splitter_drag(&mut self, context: &mut Context<'_, Self>) {
        if let Some(Drag::Splitter { resized: Resized::Panes { layout, .. }, .. }) = &self.drag
            && self.docking.read(context).layout() != layout.as_ref()
        {
            self.drag_cancelled(context);
        }
    }

    /// Ends the drag of a tab along its row when the row has other tabs than when it was pressed, such as after an agent has closed a window (DOCK-077).
    fn end_outdated_tab_drag(&mut self, context: &mut Context<'_, Self>) {
        if let Some(Drag::Tab(tab)) = &self.drag
            && tab.is_over(self.docking.read(context))
        {
            self.drag_cancelled(context);
        }
    }

    /// Returns the splitter that is pressed, with what it resizes.
    const fn pressed_splitter(&self) -> Option<(&Resized, &SplitterDrag)> {
        match &self.drag {
            Some(Drag::Splitter { resized, drag }) => Some((resized, drag)),
            Some(Drag::Pressed { .. } | Drag::Tab(_) | Drag::Window { .. } | Drag::Floating { .. }) | None => None,
        }
    }

    /// Gives what the splitter resizes the size at which the line is.
    fn resize_dropped(&self, resized: &Resized, drag: &SplitterDrag, context: &mut Context<'_, Self>) {
        let Some(size) = drag.new_size() else { return };
        let (command, arguments) = match resized {
            Resized::Panes { path, index, total, .. } => {
                let split = path.iter().map(ToString::to_string).collect::<Vec<_>>().join("/");
                let share = (size / total).to_string();
                (RESIZE_PANE, CommandArguments::default().with("split", split).with("index", index.to_string()).with("share", share))
            }
            // Another window can have come into view meanwhile, whose size this is not.
            Resized::SlidOut(id) if self.docking.read(context).slid_out() != Some(*id) => return,
            Resized::SlidOut(_) => (RESIZE_SLID_OUT_WINDOW, CommandArguments::default().with("size", size.to_string())),
        };
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(?outcome, "splitter dropped");
    }

    /// Returns whether the drag in progress is one of a floating group that no longer floats, or of a panel that is one no longer.
    fn is_floating_drag_over(&self, app: &App) -> bool {
        let service = self.docking.read(app);
        match &self.drag {
            Some(Drag::Floating { group, guides: Some(_), .. }) => service.open_floating_group(*group).is_none(),
            Some(Drag::Floating { group, guides: None, .. }) => service.open_panel(*group).is_none(),
            Some(Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_) | Drag::Window { .. }) | None => false,
        }
    }

    /// Returns whether `group` floats and has an open tool window.
    fn floats(&self, group: GroupId, app: &App) -> bool {
        self.docking.read(app).open_floating_group(group).is_some()
    }

    /// Follows a move of the window or the panel of the floating group `group` (DOCK-055, DOCK-070): shows the guides over the main window, and docks the whole
    /// group when it is let go on one.
    pub fn floating_window_moved(&mut self, group: GroupId, step: FloatingMove, context: &mut Context<'_, Self>) {
        if self.abandoned_drag == Some(group) {
            if matches!(step, FloatingMove::Ended { .. } | FloatingMove::Cancelled) {
                self.abandoned_drag = None;
            }
            return;
        }
        if !self.floats(group, context) {
            return;
        }
        let is_dragged = matches!(self.drag, Some(Drag::Floating { group: dragged, .. }) if dragged == group);
        match step {
            FloatingMove::Moved { position, is_control_held } => self.aim_floating(group, position, is_control_held, context),
            FloatingMove::Ended { position, is_control_held } if is_dragged => {
                self.aim_floating(group, position, is_control_held, context);
                let target = self.target(&ActiveTheme::of(context).metrics, context);
                self.end_floating_drag(context);
                self.drop_floating(group, target, context);
            }
            FloatingMove::Cancelled if is_dragged => self.end_floating_drag(context),
            // Nothing was seen of a drag that ends before its first step was told.
            FloatingMove::Ended { .. } | FloatingMove::Cancelled => {}
        }
    }

    /// Takes note that the window of `group` is dragged with the pointer at `position`, and shows the guides for that. The window of the guides opens with the
    /// first step, also when there is nothing to show yet, because opening it takes long and the pointer is still far from a target then. For a panel there is
    /// no such window, and the main window draws the guides.
    fn aim_floating(&mut self, group: GroupId, position: Option<Point<Pixels>>, is_control_held: bool, context: &mut Context<'_, Self>) {
        let metrics = ActiveTheme::of(context).metrics;
        let (aim, guides) = match &self.drag {
            Some(Drag::Floating { group: dragged, aim, guides }) if *dragged == group => (*aim, guides.clone()),
            _ => {
                self.end_floating_drag(context);
                let Some(area) = self.drawn.borrow().area else { return };
                let has_guide_window = self.docking.read(context).floating_host() == FloatingHost::OwnWindow;
                (Aim::default(), has_guide_window.then(|| GuideWindow::open(area, self.main_window, context)))
            }
        };
        let aim = aim.moved(position, is_control_held, &self.drawn.borrow(), &metrics);
        self.drag = Some(Drag::Floating { group, aim, guides: guides.clone() });
        self.tell_drag(context);
        match guides {
            Some(window) => {
                let shown = self.shown_guides(&metrics, context);
                window.update(context, |guide_window, window_context| guide_window.show(shown, window_context));
            }
            None => context.notify(),
        }
    }

    /// Docks all windows of the floating `group` to `target`, if it was let go on one. Otherwise the window stays where the system has put it.
    fn drop_floating(&self, group: GroupId, target: Option<DockTarget>, context: &mut Context<'_, Self>) {
        let layout = self.docking.read(context).layout();
        let shown = layout.group(group).and_then(|found| layout.shown_window(found));
        let (Some(target), Some(id)) = (target, shown) else { return };
        let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("target", target.to_string()).with("wholeGroup", "true");
        let outcome = CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, context);
        tracing::debug!(?outcome, "floating window dropped");
    }

    /// Ends the drag of a floating window, if there is one, and closes the window of the guides.
    fn end_floating_drag(&mut self, context: &mut Context<'_, Self>) {
        if let Some(Drag::Floating { guides, .. }) = self.drag.take_if(|drag| matches!(drag, Drag::Floating { .. })) {
            self.tell_drag(context);
            match guides {
                Some(window) => window.update(context, GuideWindow::close),
                None => context.notify(),
            }
        }
    }

    /// Returns the window of the guides as the system knows it, while a floating window is dragged.
    pub(crate) fn guide_window(&self, app: &App) -> Option<NativeWindow> {
        match &self.drag {
            Some(Drag::Floating { guides, .. }) => guides.as_ref()?.read(app).native(),
            Some(Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_) | Drag::Window { .. }) | None => None,
        }
    }

    /// Follows the pointer during a drag.
    fn drag_moved(&mut self, position: Point<Pixels>, is_control_held: bool, context: &mut Context<'_, Self>) {
        match self.drag.clone() {
            Some(Drag::Splitter { resized, drag: last }) => {
                let drag = last.moved(position);
                if drag != last {
                    self.drag = Some(Drag::Splitter { resized, drag });
                    context.notify();
                }
            }
            Some(Drag::Pressed { id, start }) => {
                // The drag begins a few pixels from the press (DOCK-026).
                if f32::from((position.x - start.x).abs()).max(f32::from((position.y - start.y).abs())) > DRAG_THRESHOLD {
                    self.begin_window_drag((id, start), None, position, is_control_held, context);
                }
            }
            Some(Drag::Tab(tab)) => self.pull_tab(tab, position, is_control_held, context),
            Some(Drag::Window { id, grab, pane_size, aim: last, tab }) => {
                let aim = last.moved(Some(position), is_control_held, &self.drawn.borrow(), &ActiveTheme::of(context).metrics);
                self.drag = Some(Drag::Window { id, grab, pane_size, aim, tab: tab.clone() });
                match tab.filter(|pulled| self.is_back_on_row(pulled, position, context)) {
                    Some(pulled) => self.pull_tab(pulled, position, is_control_held, context),
                    None => self.tell_drag(context),
                }
                context.notify();
            }
            // The system or the panel has the pointer, and tells of each step.
            Some(Drag::Floating { .. }) | None => {}
        }
    }

    /// Follows the modifier keys during a window drag, also while the pointer rests (DOCK-027). Whoever draws the dock area calls this for keys that change
    /// while the focus is outside it, because a changed modifier key only goes to the element with the focus and to what contains that.
    pub(crate) fn modifiers_changed(&mut self, modifiers: Modifiers, context: &mut Context<'_, Self>) {
        match self.drag {
            Some(Drag::Window { aim: Aim { position: Some(position), .. }, .. }) => self.drag_moved(position, modifiers.control, context),
            Some(Drag::Floating { group, aim: Aim { position, .. }, guides: None }) => self.aim_floating(group, position, modifiers.control, context),
            // The watch of a window of the desktop tells of the keys, too.
            Some(Drag::Window { .. } | Drag::Floating { .. } | Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_)) | None => {}
        }
    }

    /// Ends a drag: a window dropped on a guide or on the tabs of a pane docks there (DOCK-026, DOCK-074); dropped anywhere else, or with Ctrl held, it
    /// floats where it was dropped, keeping its size (DOCK-027, DOCK-043). What a splitter resizes gets the size at which the line is
    /// (DOCK-019, DOCK-060). `window` is the main window.
    fn drag_ended(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let target = self.target(&ActiveTheme::of(context).metrics, context);
        let drag = self.drag.take();
        self.tell_drag(context);
        context.notify();
        if let Some(Drag::Splitter { resized, drag: splitter }) = &drag {
            self.resize_dropped(resized, splitter, context);
        }
        if let Some(Drag::Tab(tab)) = &drag {
            tab.land(context);
        }
        let Some(Drag::Window { id, grab, pane_size, aim: Aim { position: Some(position), .. }, .. }) = drag else { return };
        let is_in_main_window = self.docking.read(context).floating_host() == FloatingHost::MainWindow;
        let (command, arguments) = if let Some(target) = target {
            (DOCK_TOOL_WINDOW, CommandArguments::default().with("toolWindow", id.as_str()).with("target", target.to_string()))
        } else {
            let size = pane_size.unwrap_or_else(|| gpui::size(px(FLOATING_SIZE.0), px(FLOATING_SIZE.1)));
            let dropped = |corner: Point<Pixels>| to_place(Bounds::new(corner, size));
            let arguments = if is_in_main_window {
                place_arguments(id, room_of(window, context).shown(dropped(position - grab)))
            } else {
                float_arguments(id, dropped(window.bounds().origin + position - grab), window, context)
            };
            (FLOAT, arguments)
        };
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(?outcome, "tool window dropped");
    }

    /// Ends a drag that Esc was pressed in: the tool window stays where and as large as it was, and so does what a splitter resizes (DOCK-059).
    fn drag_cancelled(&mut self, context: &mut Context<'_, Self>) {
        self.drag = None;
        self.tell_drag(context);
        context.notify();
    }

    /// Tells the service what shows of the drag now, for automation (DOCK-076, DOCK-077).
    fn tell_drag(&self, context: &mut Context<'_, Self>) {
        if let Some(Drag::Tab(tab)) = &self.drag {
            let shown = tab.shown();
            self.docking.update(context, |service, _| service.set_drag(shown));
            return;
        }
        let windows = self.dragged_windows(context);
        let drag = (!windows.is_empty()).then(|| {
            let metrics = ActiveTheme::of(context).metrics;
            let preview = self.shown_guides(&metrics, context).and_then(|shown| shown.preview);
            ShownDrag { windows, target: self.target(&metrics, context), preview }
        });
        self.docking.update(context, |service, _| service.set_drag(drag));
    }

    /// Returns the windows that are dragged, in the order of their tabs: a docked one alone, or all open ones of a floating group.
    fn dragged_windows(&self, app: &App) -> Vec<ToolWindowId> {
        match &self.drag {
            Some(Drag::Window { id, .. }) => vec![*id],
            Some(Drag::Floating { group, .. }) => {
                let layout = self.docking.read(app).layout();
                layout.group(*group).map(|found| layout.open_windows(found)).unwrap_or_default()
            }
            Some(Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_)) | None => Vec::new(),
        }
    }

    /// Returns where the pointer is while a window is dragged, docked or floating.
    const fn aim(&self) -> Option<Aim> {
        match &self.drag {
            Some(Drag::Window { aim, .. } | Drag::Floating { aim, .. }) => Some(*aim),
            Some(Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_)) | None => None,
        }
    }

    /// Returns the guides while a window is dragged over the main window, and the pointer: the edge targets and the cross over one pane. With Ctrl held there
    /// are none (DOCK-027).
    fn guides(&self, metrics: &ThemeMetrics) -> Option<(DockGuides, Point<Pixels>)> {
        let Aim { position: Some(position), is_docking_suppressed: false, pane } = self.aim()? else { return None };
        let drawn = self.drawn.borrow();
        let cross = pane.and_then(|shown| drawn.cross(shown, metrics));
        Some((DockGuides { edges: edge_guides(drawn.area?, metrics), cross }, position))
    }

    /// Returns the target that the pointer is on while a window is dragged: one of the guides, or the tabs of a pane where no guide covers them.
    fn target(&self, metrics: &ThemeMetrics, app: &App) -> Option<DockTarget> {
        let (guides, position) = self.guides(metrics)?;
        guides.at(position, metrics).map(|guide| guide.target).or_else(|| self.tab_target(position, metrics, app))
    }

    /// Returns the place among the tabs of a docked pane that a window dropped at `position` takes, when that is on the row of tabs (DOCK-074) or, where a pane
    /// has none, on its title bar (DOCK-075). The tab of a window that is dragged out of the same pane does not count.
    fn tab_target(&self, position: Point<Pixels>, metrics: &ThemeMetrics, app: &App) -> Option<DockTarget> {
        let drawn = self.drawn.borrow();
        let (group, pane) = drawn.group_at(position)?;
        let dragged = self.dragged_windows(app);
        if let Some(tabs) = drawn.tabs.get(&group) {
            let others = tabs.iter().filter(|(id, _)| !dragged.contains(id)).map(|(_, bounds)| *bounds);
            let is_on_row = distance_from_row(row_of_tabs(pane, metrics), position) <= 0.0;
            return is_on_row.then(|| DockTarget::Tab { group, place: place_among_tabs(others, position) });
        }
        let title_height = px(metrics.pane_border_width.get() + metrics.tool_window_title_height.get());
        let is_own = self.docking.read(app).layout().group(group).is_some_and(|found| found.windows.iter().any(|id| dragged.contains(id)));
        (position.y < pane.top() + title_height && !is_own).then_some(DockTarget::Tab { group, place: 1 })
    }

    /// Returns the preview of becoming the tab at `place` of `group`, whose pane is at `pane`: a page with its tab, as wide as the tabs of all dragged windows.
    fn tab_preview(&self, (group, place): (GroupId, usize), pane: Bounds<Pixels>, metrics: &ThemeMetrics, app: &App) -> PageWithTab {
        let drawn = self.drawn.borrow();
        let dragged = self.dragged_windows(app);
        let before = if let Some(tabs) = drawn.tabs.get(&group) {
            tabs.iter().filter(|(id, _)| !dragged.contains(id)).take(place).fold(px(0.0), |sum, (_, bounds)| sum + bounds.size.width)
        } else {
            let layout = self.docking.read(app).layout();
            drawn.tabs_width(&layout.group(group).map(|found| layout.open_windows(found)).unwrap_or_default())
        };
        tool_window_with_tab(pane, before, drawn.tabs_width(&dragged), metrics)
    }

    /// Returns what is shown of the guides while a window is dragged (DOCK-013 to DOCK-016, DOCK-074). A target that is not implemented has no preview
    /// (DOCK-056).
    fn shown_guides(&self, metrics: &ThemeMetrics, app: &App) -> Option<ShownGuides> {
        let pane_under = self.aim()?.pane;
        let (guides, _) = self.guides(metrics)?;
        let drawn = self.drawn.borrow();
        let area = drawn.area?;
        let preview = self.target(metrics, app).filter(|target| target.is_implemented()).map(|target| {
            if let DockTarget::Tab { group, place } = target {
                return DropPreview::PageWithTab(self.tab_preview((group, place), drawn.group(group).unwrap_or(area), metrics, app));
            }
            let (pane, outer) = pane_under.and_then(|pane| drawn.panes.get(&pane)).map_or((area, area), |(path, pane)| {
                let outer = path.split_last().and_then(|(_, parent)| drawn.nodes.get(parent).copied()).unwrap_or(area);
                (*pane, outer)
            });
            DropPreview::Area(drop_preview(target, area, pane, outer, metrics.side_pane_width_fraction))
        });
        Some(ShownGuides { guides, preview, origin: area.origin })
    }

    /// Returns an invisible element that records where its parent, which shows `pane` at `path`, is drawn.
    fn pane_recorder(&self, pane: DockPane, path: &[usize]) -> impl IntoElement {
        let drawn = Rc::clone(&self.drawn);
        let pane_path = path.to_vec();
        canvas(
            move |bounds, _, _| {
                drawn.borrow_mut().panes.insert(pane, (pane_path, bounds));
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Returns the docked tree from `node` at `path`, or `None` when it takes no space.
    fn render_node(&self, node: &DockNode, path: &[usize], window: &mut Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let service = self.docking.read(context);
        if !service.layout().takes_space(node) {
            return None;
        }
        let theme = ActiveTheme::of(context);
        match node {
            DockNode::DocumentWell => {
                let pane = div().debug_selector(|| "document-area".to_owned()).relative().size_full().child(self.document_well.clone());
                Some(pane.child(self.pane_recorder(DockPane::Documents, path)).into_any_element())
            }
            DockNode::Group(group) => {
                let entity = context.entity().downgrade();
                let on_press: HandlePress = Rc::new(move |id, handle, event, _, press_app| {
                    if entity.update(press_app, |this, this_context| this.press_handle(id, handle, event.position, this_context)).is_err() {
                        tracing::debug!("the dock area is gone");
                    }
                });
                let group = group.clone();
                let docking = self.docking.clone();
                let (drawn, number) = (Rc::clone(&self.drawn), group.id);
                let on_tabs_drawn: TabsDrawn = Rc::new(move |tabs, _| {
                    drawn.borrow_mut().tabs.insert(number, tabs);
                });
                let dragged_tab = if let Some(Drag::Tab(tab)) = &self.drag { tab.within(number) } else { None };
                let hooks = FrameHooks { on_press, on_tabs_drawn, dragged_tab };
                let frame = render_group_frame(&group, &docking, FramePlace::Docked, Some(&hooks), window, context)?;
                Some(div().relative().size_full().child(frame).child(self.pane_recorder(DockPane::Group(group.id), path)).into_any_element())
            }
            DockNode::Split(split) => Some(self.render_split(split, path, &theme, window, context)),
        }
    }

    /// Returns a split: its children with splitters between them (DOCK-019).
    fn render_split(&self, split: &crate::DockSplit, path: &[usize], theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        let axis = split.axis;
        let mut container = div().size_full().flex().min_w_0().min_h_0();
        container = if axis == SplitAxis::Row { container.flex_row() } else { container.flex_col() };
        let layout = self.docking.read(context).layout();
        let shown_weight: f32 = split.children.iter().filter(|child| layout.takes_space(&child.node)).map(|child| child.weight).sum();
        let mut previous: Option<usize> = None;
        for (index, child) in split.children.iter().enumerate() {
            let mut child_path = path.to_vec();
            child_path.push(index);
            let Some(element) = self.render_node(&child.node, &child_path, window, context) else { continue };
            if let Some(before) = previous {
                container = container.child(self.render_splitter(path.to_vec(), before, axis, theme, context));
            }
            previous = Some(index);
            let least = px(self.docking.read(context).layout().least_size(&child.node, axis, &theme.metrics));
            let drawn = Rc::clone(&self.drawn);
            let recorded_path = child_path.clone();
            let recorder = canvas(
                move |bounds, _, _| {
                    drawn.borrow_mut().nodes.insert(recorded_path, bounds);
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            let pane = div().relative().flex_grow(if shown_weight > 0.0 { child.weight / shown_weight } else { 1.0 }).flex_basis(px(0.0));
            let pane = if axis == SplitAxis::Row { pane.min_w(least).min_h_0() } else { pane.min_w_0().min_h(least) };
            container = container.child(pane.child(element).child(recorder));
        }
        container.into_any_element()
    }

    /// Returns the splitter after child `index` of the split at `path`, darker while it is pressed (DOCK-019).
    fn render_splitter(&self, path: Vec<usize>, index: usize, axis: SplitAxis, theme: &Theme, context: &mut Context<'_, Self>) -> AnyElement {
        let is_pressed = self
            .pressed_splitter()
            .is_some_and(|(resized, _)| matches!(resized, Resized::Panes { path: pressed, index: before, .. } if *pressed == path && *before == index));
        splitter_strip(format!("splitter-{path:?}-{index}"), axis, theme)
            .bg(splitter_color(is_pressed, theme))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, event: &MouseDownEvent, _, this_context| {
                    this.press_splitter(path.clone(), index, axis, event.position, this_context);
                }),
            )
            .into_any_element()
    }

    /// Returns the line that follows the pointer while a splitter between panes is dragged, in the area of the panes (DOCK-019).
    fn render_pane_splitter_line(&self, theme: &Theme) -> Option<Div> {
        let (Resized::Panes { strip, .. }, drag) = self.pressed_splitter()? else { return None };
        let offset = px(drag.line_offset()?);
        let origin = strip.origin - self.drawn.borrow().area?.origin;
        let (left, top) = match drag.axis() {
            SplitAxis::Row => (origin.x + offset, origin.y),
            SplitAxis::Column => (origin.x, origin.y + offset),
        };
        let line = splitter_line("splitter-line", drag.axis(), theme.colors.splitter_line);
        Some(line.absolute().left(left).top(top).w(strip.size.width).h(strip.size.height))
    }

    /// Returns the auto-hide strip of `side` with a tab for each of `windows` (DOCK-012, DOCK-039, DOCK-040): each
    /// tab is its label, as long as the label, with a bar on the strip's outer side; tabs start at the strip's start,
    /// with a gap between them. The bar of the window that is slid into view has the accent color (DOCK-073).
    fn render_strip(&self, side: DockSide, windows: &[ToolWindowId], theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let strip = metrics.auto_hide_strip.get();
        let bar = metrics.auto_hide_tab_bar.get();
        let font_size = theme.fonts.user_interface_size.get();
        let is_vertical = matches!(side, DockSide::Left | DockSide::Right);
        let docking = self.docking.clone();
        let service = self.docking.read(app);
        let titles = windows.iter().filter_map(|id| service.tool_window(*id).map(|registered| (*id, registered.entry.tab_title().clone())));
        let tabs = titles.map(|(id, title): (ToolWindowId, SharedString)| {
            let run = TextRun {
                len: title.len(),
                font: font(theme.fonts.user_interface_family),
                color: to_color(colors.text_dim),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let length = f32::from(window.text_system().shape_line(title.clone(), px(font_size), &[run], None).width).ceil();
            let bar_element = auto_hide_bar(id, service.slid_out() == Some(id), theme);
            let name = SharedString::from(format!("auto-hide-tab-{id}"));
            let selector = name.to_string();
            let tab = div().id(name).debug_selector(move || selector).relative().flex().flex_none().text_color(to_color(colors.text_dim));
            let tab = if is_vertical {
                let thickness = strip - bar;
                let turn = if side == DockSide::Right { LabelTurn::Clockwise } else { LabelTurn::Counterclockwise };
                let label = VerticalLabel {
                    text: &title,
                    length,
                    thickness,
                    baseline: metrics.auto_hide_label_baseline.get(),
                    family: theme.fonts.user_interface_family,
                    size: font_size,
                    turn,
                };
                let label = svg().data(label.to_svg().as_bytes()).w(px(thickness)).h(px(length)).flex_none().text_color(to_color(colors.text_dim));
                let bar_element = bar_element.w(px(bar)).h(px(length));
                if side == DockSide::Right { tab.flex_row().child(label).child(bar_element) } else { tab.flex_row().child(bar_element).child(label) }
            } else {
                let label = div().h(px(strip - bar)).flex().items_center().whitespace_nowrap().child(title);
                let bar_element = bar_element.h(px(bar)).w(px(length));
                if side == DockSide::Bottom { tab.flex_col().child(label).child(bar_element) } else { tab.flex_col().child(bar_element).child(label) }
            };
            let click_docking = docking.clone();
            tab.on_click(move |_, click_window, click_app| click_auto_hide_tab(&click_docking, id, click_window, click_app)).on_hover(
                move |is_hovered, _, hover_app| {
                    if *is_hovered && SettingsRegistry::get(hover_app, &SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER) {
                        run_for(SHOW_TOOL_WINDOW, id, hover_app);
                    }
                },
            )
        });
        // A press on the strip leaves the focus where it is: the main window would take it otherwise, which slides the window that is out back in (DOCK-061).
        // On the tab of that window it would do so before the click arrives, so that the click would show it again instead of hiding it (DOCK-033).
        let container = div()
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .flex()
            .flex_none()
            .gap(px(metrics.auto_hide_tab_gap.get()))
            .bg(to_color(colors.frame_background))
            .children(tabs);
        if is_vertical { container.flex_col().w(px(strip)).h_full() } else { container.flex_row().h(px(strip)).w_full() }.into_any_element()
    }

    /// Returns the slid-out auto-hidden window, next to its strip (DOCK-033), with the splitter that resizes it beside its inner edge, and the line that
    /// follows the pointer while that is dragged (DOCK-060).
    fn render_slid_out(
        &self,
        strips: &BTreeMap<DockSide, Vec<ToolWindowId>>,
        theme: &Theme,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let service = self.docking.read(context);
        let id = service.slid_out()?;
        let group = service.layout().group_of(id)?.clone();
        let side = service.layout().auto_hide_side(group.id);
        let area = self.drawn.borrow().area?;
        let place = SlidOutPlace::new(side, area.size, |edge| strips.contains_key(&edge), &theme.metrics);
        let shown_size = place.shown_size(service.slid_out_size());
        let docking = self.docking.clone();
        let frame = render_group_frame(&group, &docking, FramePlace::SlidOut, None, window, context)?;
        let panel = div().occlude().flex().overflow_hidden();
        let panel = place.put(panel, 0.0, shown_size + place.splitter());
        let pressed = self.pressed_splitter().filter(|(resized, _)| **resized == Resized::SlidOut(id)).map(|(_, drag)| *drag);
        let splitter = slid_out_splitter(side, place.splitter(), pressed.is_some(), theme);
        let zone = slid_out_splitter_zone(side, place.splitter(), theme).on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, press_window, this_context| {
                // The window that is resized keeps the focus.
                press_window.prevent_default();
                let drag = SplitterDrag::new(side.axis(), side.comes_first(), event.position, shown_size, place.limits());
                this.press_slid_out_splitter(id, drag, this_context);
            }),
        );
        let pane = div().relative().flex_1().min_w_0().min_h_0().overflow_hidden().child(frame);
        let panel = if side.axis() == SplitAxis::Row { panel.flex_row() } else { panel.flex_col() };
        // The documents are after a window at the left or the top, and before one at the right or the bottom.
        let panel = if side.comes_first() { panel.child(pane).child(splitter) } else { panel.child(splitter).child(pane) };
        let line = pressed.and_then(|drag| drag.new_size()).map(|next| {
            let color = if side == DockSide::Left { theme.colors.slid_out_left_splitter_line } else { theme.colors.splitter_line };
            place.put(splitter_line("slid-out-splitter-line", side.axis(), color), next, place.splitter())
        });
        Some(div().absolute().inset_0().child(panel.child(zone)).children(line).into_any_element())
    }

    /// Returns the guides and the drop preview while a docked window or a panel is dragged. Those for a floating window of the desktop have a window of their
    /// own (DOCK-055).
    fn render_drag_overlay(&self, theme: &Theme, app: &App) -> Option<AnyElement> {
        if !matches!(self.drag, Some(Drag::Window { .. } | Drag::Floating { guides: None, .. })) {
            return None;
        }
        let shown = self.shown_guides(&theme.metrics, app)?;
        Some(deferred(render_dock_overlay(&shown, theme)).with_priority(3).into_any_element())
    }
}

impl Render for DockArea {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let root = self.docking.read(context).layout().root().clone();
        let strips = self.docking.read(context).layout().auto_hidden();
        let docked = self.render_node(&root, &[], window, context);
        let drawn = Rc::clone(&self.drawn);
        let area_recorder = canvas(move |bounds, _, _| drawn.borrow_mut().area = Some(bounds), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
        let margin = px(metrics.frame_margin.get());
        let side = |strip_side: DockSide| strips.get(&strip_side).map(|windows| self.render_strip(strip_side, windows, &theme, window, context));
        let left = side(DockSide::Left).unwrap_or_else(|| div().w(margin).flex_none().into_any_element());
        let right = side(DockSide::Right).unwrap_or_else(|| div().w(margin).flex_none().into_any_element());
        let bottom = side(DockSide::Bottom).unwrap_or_else(|| div().h(margin).flex_none().into_any_element());
        let top = side(DockSide::Top);
        let slid_out = self.render_slid_out(&strips, &theme, window, context);
        let overlay = self.render_drag_overlay(&theme, context);
        let line = self.render_pane_splitter_line(&theme);
        self.drawn.borrow_mut().begin_frame(tab_widths(self.docking.read(context), &theme, window));
        let has_pointer = matches!(self.drag, Some(Drag::Splitter { .. } | Drag::Pressed { .. } | Drag::Tab(_) | Drag::Window { .. }));
        let listener = has_pointer.then(|| drag_listener(context.entity().downgrade()));
        let pressed_docking = self.docking.clone();
        let middle = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(top)
            .child(
                // What lies over the panes, such as an open menu or the window that is slid out, keeps a press from them.
                div()
                    .capture_any_mouse_down(move |_, _, press_app| slide_in_for_press(&pressed_docking, press_app))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(docked)
                    .child(area_recorder)
                    .children(line)
                    .children(overlay),
            )
            .child(bottom);
        let menu = self.position_menu.as_ref().map(|(popup, _)| popup.clone());
        div()
            .on_modifiers_changed(context.listener(|this, event: &ModifiersChangedEvent, _, context| this.modifiers_changed(event.modifiers, context)))
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .child(left)
            .child(middle)
            .child(right)
            .children(slid_out)
            .children(listener)
            .children(menu)
    }
}

/// Returns how wide the tab of each open tool window of `service` is in a row of tabs: its name with the room beside it (DOCK-005).
fn tab_widths(service: &DockingService, theme: &Theme, window: &Window) -> HashMap<ToolWindowId, Pixels> {
    let open = service.tool_window_ids().into_iter().filter(|id| service.layout().is_open(*id));
    let titles = open.filter_map(|id| service.tool_window(id).map(|registered| (id, registered.entry.tab_title().clone())));
    titles.map(|(id, title)| (id, text_width(window, theme, &title) + px(2.0 * theme.metrics.tab_padding.get()))).collect()
}

/// Returns where the row of tabs is in the pane at `pane`, at the bottom of it.
fn row_of_tabs(pane: Bounds<Pixels>, metrics: &ThemeMetrics) -> Bounds<Pixels> {
    let height = px(metrics.tab_strip_height.get());
    Bounds::new(point(pane.left(), pane.bottom() - height), gpui::size(pane.size.width, height))
}

/// Returns the strip of a splitter that moves along `axis`, without what a press on it does: as wide as a splitter, as long as its room, and with the pointer
/// that says which way it moves (DOCK-019). `name` tells it from the other splitters.
fn splitter_strip(name: String, axis: SplitAxis, theme: &Theme) -> Stateful<Div> {
    let width = px(theme.metrics.splitter_width.get());
    let selector = name.clone();
    let strip = resizing_along(div(), axis).id(ElementId::Name(name.into())).debug_selector(move || selector).flex_none();
    if axis == SplitAxis::Row { strip.w(width).h_full() } else { strip.h(width).w_full() }
}

/// Returns `element` with the pointer over it that says that a splitter moves along `axis`.
fn resizing_along(element: Div, axis: SplitAxis) -> Div {
    match axis {
        SplitAxis::Row => element.cursor_col_resize(),
        SplitAxis::Column => element.cursor_row_resize(),
    }
}

/// Returns the color of a splitter, which is darker while it is pressed (DOCK-019, DOCK-060).
fn splitter_color(is_pressed: bool, theme: &Theme) -> Hsla {
    to_color(if is_pressed { theme.colors.splitter_pressed } else { theme.colors.frame_background })
}

/// Returns the line in `color` that follows the pointer while a splitter that moves along `axis` is dragged. `name` tells it from the others in tests.
fn splitter_line(name: &'static str, axis: SplitAxis, color: ThemeColor) -> Div {
    resizing_along(div(), axis).debug_selector(|| name.to_owned()).bg(to_color(color))
}

/// Returns what is seen of the splitter beside the window that is slid out at `side` of the main window: a strip of `width`, darker while it is pressed
/// (DOCK-060).
fn slid_out_splitter(side: DockSide, width: f32, is_pressed: bool, theme: &Theme) -> Div {
    let strip = div().debug_selector(|| "slid-out-splitter".to_owned()).flex_none().bg(splitter_color(is_pressed, theme));
    if side.axis() == SplitAxis::Row { strip.w(px(width)).h_full() } else { strip.h(px(width)).w_full() }
}

/// Returns where the pointer resizes the window that is slid out at `side`, without what a press there does: over the splitter of `width`, and at the right and
/// the bottom over the border line of the window, too (DOCK-060). It lies over the panel.
fn slid_out_splitter_zone(side: DockSide, width: f32, theme: &Theme) -> Div {
    let zone = resizing_along(div(), side.axis()).debug_selector(|| "slid-out-splitter-zone".to_owned()).absolute().occlude();
    let over_border = px(width + theme.metrics.pane_border_width.get());
    match side {
        DockSide::Left => zone.top_0().bottom_0().right_0().w(px(width)),
        DockSide::Right => zone.top_0().bottom_0().left_0().w(over_border),
        DockSide::Top => zone.left_0().right_0().bottom_0().h(px(width)),
        DockSide::Bottom => zone.left_0().right_0().top_0().h(over_border),
    }
}

/// Slides in the window that is out over its edge, if there is one, because the user pressed the mouse where the documents and the docked tool windows are
/// (DOCK-061).
fn slide_in_for_press(docking: &Entity<DockingService>, app: &mut App) {
    if docking.read(app).slid_out().is_some() {
        let outcome = CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), app);
        tracing::trace!(?outcome, "pressed beside the slid-out window");
    }
}

/// Returns the bar beside the label of the auto-hide tab of `id`, which has the accent color while its window `is_shown` (DOCK-039, DOCK-073).
fn auto_hide_bar(id: ToolWindowId, is_shown: bool, theme: &Theme) -> Div {
    let color = if is_shown { theme.colors.accent } else { theme.colors.auto_hide_bar };
    div().flex_none().bg(to_color(color)).when(is_shown, |mark| mark.debug_selector(|| shown_mark(id)))
}

/// Handles a click on the auto-hide tab of `id`: shows its window, or slides it back in when it is already out (DOCK-033). The main window has the focus then,
/// not the document (DOCK-061).
fn click_auto_hide_tab(docking: &Entity<DockingService>, id: ToolWindowId, window: &mut Window, app: &mut App) {
    if docking.read(app).slid_out() == Some(id) {
        if let Some(main_window) = window.root::<MainWindow>().flatten() {
            let handle = main_window.focus_handle(app);
            window.focus(&handle, app);
        }
        let outcome = CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), app);
        tracing::trace!(?outcome, %id, "clicked the tab of the slid-out window");
    } else {
        run_for(SHOW_TOOL_WINDOW, id, app);
    }
}

/// Returns the arguments of Float for the tool window `id` that was dropped at `dropped`, which counts as `main` does (DOCK-043).
fn float_arguments(id: ToolWindowId, dropped: FloatingBounds, main: &Window, app: &App) -> CommandArguments {
    let monitors = Monitor::all(app);
    let scale_factor = Monitor::of(main, &monitors, app).map_or(1.0, |monitor| monitor.scale_factor);
    let placed = place_on_monitor(dropped, scale_factor, &monitors);
    let (monitor, bounds) = placed.map_or((None, dropped), |(monitor, bounds)| (Some(monitor), bounds));
    let arguments = place_arguments(id, bounds);
    match monitor {
        Some(monitor) => arguments.with("monitor", monitor.as_str()),
        None => arguments,
    }
}

/// Returns the arguments of Float for the tool window `id` at `bounds`.
fn place_arguments(id: ToolWindowId, bounds: FloatingBounds) -> CommandArguments {
    CommandArguments::default()
        .with("toolWindow", id.as_str())
        .with("x", bounds.x.to_string())
        .with("y", bounds.y.to_string())
        .with("width", bounds.width.to_string())
        .with("height", bounds.height.to_string())
}

/// Returns an element that follows the pointer anywhere in the window while a drag is in progress.
fn drag_listener(area: WeakEntity<DockArea>) -> AnyElement {
    let (moved_area, cancelled_area) = (area.clone(), area.clone());
    cancellable_pointer_capture(
        move |event: &MouseMoveEvent, _, app| {
            if moved_area.update(app, |this, context| this.drag_moved(event.position, event.modifiers.control, context)).is_err() {
                tracing::debug!("the dock area is gone");
            }
        },
        move |event: &MouseUpEvent, released_window, app| {
            let ended = area.update(app, |this, context| {
                this.modifiers_changed(event.modifiers, context);
                this.drag_ended(released_window, context);
            });
            if ended.is_err() {
                tracing::debug!("the dock area is gone");
            }
        },
        move |_, app| {
            if cancelled_area.update(app, DockArea::drag_cancelled).is_err() {
                tracing::debug!("the dock area is gone");
            }
        },
    )
}

#[cfg(test)]
#[path = "../tests/unit/dock_area.rs"]
mod tests;
