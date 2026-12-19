//! The [`DockArea`] type: the docked tool windows around the document well, the auto-hide strips, the slid-out
//! window, dragging with dock guides, and the floating windows (DOCK-001 to DOCK-036).

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt,
    rc::Rc,
};

use gpui::{
    AnyElement, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TextRun, WeakEntity, Window,
    WindowBounds, WindowKind, WindowOptions, canvas, deferred, div, font, point, px, size, svg,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CommandDispatcher, DOCK_TOOL_WINDOW, DockGuide, DockNode, DockSide, DockingEvent, DockingService, DocumentWell, DocumentWellView, FLOAT,
    FloatingToolWindow, GroupId, MenuPopup, MenuPopupEvent, RESIZE_PANE, SHOW_TOOL_WINDOW, SLIDE_IN, SettingsRegistry, SplitAxis, ToolWindowId, cross_guides,
    docking_commands::SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER,
    drop_preview, edge_guides, guide_at,
    pointer_capture::{DRAG_THRESHOLD, pointer_capture},
    to_color,
    tool_window_frame::{FramePlace, TitlePress, position_menu_items, render_group_frame, run_for},
    tool_window_in_use::ToolWindowFocusWatch,
    vertical_label::{LabelTurn, VerticalLabel},
};

/// Where the parts of the dock area were drawn in the last frame, in window coordinates.
#[derive(Debug, Default)]
struct DrawnBounds {
    /// The whole docked area.
    area: Option<Bounds<Pixels>>,
    /// Each node, by its path from the root.
    nodes: HashMap<Vec<usize>, Bounds<Pixels>>,
    /// Each docked group, with its path.
    groups: HashMap<GroupId, (Vec<usize>, Bounds<Pixels>)>,
}

/// A drag in progress.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// A splitter is moved.
    Splitter {
        /// The path of the split.
        path: Vec<usize>,
        /// The child before the splitter.
        index: usize,
        /// The split's axis.
        axis: SplitAxis,
        /// Where the drag started.
        start: Point<Pixels>,
        /// The size of the child before the splitter at the start, along the axis.
        first: f32,
        /// The size of both children next to the splitter at the start, along the axis.
        total: f32,
    },
    /// A title bar is pressed; it becomes a window drag once the pointer moves far enough.
    Pressed {
        /// The tool window.
        id: ToolWindowId,
        /// Where the press was.
        start: Point<Pixels>,
    },
    /// A tool window is dragged over the dock guides (DOCK-013 to DOCK-017).
    Window {
        /// The tool window.
        id: ToolWindowId,
        /// The pointer.
        position: Point<Pixels>,
        /// Where the pointer is on the dragged pane, from its top left corner.
        grab: Point<Pixels>,
        /// The dragged pane's size, which it keeps when it floats.
        pane_size: Option<gpui::Size<Pixels>>,
        /// Whether Ctrl is held, which keeps the window from docking (DOCK-027).
        is_docking_suppressed: bool,
    },
}

/// The docked tool windows around the document well, and everything that moves them.
pub struct DockArea {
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
    floating_windows: BTreeMap<GroupId, AnyWindowHandle>,
    /// The floating groups whose windows are being opened.
    opening: BTreeSet<GroupId>,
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
                this.sync_floating_windows(context);
                context.notify();
            }),
            context.subscribe_in(&docking, window, |this, _, event: &DockingEvent, window, context| match *event {
                DockingEvent::FocusRequested(id) => this.focus(id, window, context),
                DockingEvent::PositionMenuRequested(id) => this.open_position_menu(id, window, context),
                DockingEvent::WorkGoesOnInMainWindow => {}
            }),
        ];
        let mut focus_watch = ToolWindowFocusWatch::default();
        focus_watch.watch(&docking, window, context);
        Self {
            docking,
            document_well,
            drawn: Rc::default(),
            drag: None,
            position_menu: None,
            floating_windows: BTreeMap::new(),
            opening: BTreeSet::new(),
            focus_watch,
            _subscriptions: subscriptions,
        }
    }

    /// Gives the focus to `id` when it is drawn in this window.
    fn focus(&self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        if service.layout().is_floating(id) {
            return;
        }
        if let Some(registered) = service.tool_window(id) {
            let handle = registered.entry.focus_handle().clone();
            window.focus(&handle, context);
        }
    }

    /// Opens the window position menu of `id` below its title bar's position button (DOCK-020, DOCK-021).
    fn open_position_menu(&mut self, id: ToolWindowId, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        if service.layout().is_floating(id) {
            return;
        }
        let items = position_menu_items(service, id);
        let group_bounds = service.layout().group_of(id).and_then(|group| self.drawn.borrow().groups.get(&group.id).map(|(_, bounds)| *bounds));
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

    /// Opens a window for every floating group that has none and an open window, and closes the windows of groups
    /// that no longer float (DOCK-009, DOCK-031). When one of those had the keyboard, the main window gets it (DOCK-044).
    fn sync_floating_windows(&mut self, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        let wanted: Vec<(GroupId, crate::FloatingBounds)> = service
            .layout()
            .floating()
            .iter()
            .filter(|floating| !service.layout().open_windows(&floating.group).is_empty())
            .map(|floating| (floating.group.id, floating.bounds))
            .collect();
        let stale: Vec<GroupId> = self.floating_windows.keys().copied().filter(|group| !wanted.iter().any(|(wanted_group, _)| wanted_group == group)).collect();
        for group in stale {
            if let Some(handle) = self.floating_windows.remove(&group) {
                if context.active_window() == Some(handle) {
                    self.docking.update(context, |_, docking_context| docking_context.emit(DockingEvent::WorkGoesOnInMainWindow));
                }
                let closed = handle.update(context, |_, window, _| window.remove_window());
                if closed.is_err() {
                    tracing::debug!(group = group.0, "a floating window was already closed");
                }
            }
        }
        for (group, bounds) in wanted {
            if self.floating_windows.contains_key(&group) || self.opening.contains(&group) {
                continue;
            }
            self.open_floating_window(group, bounds, context);
        }
    }

    /// Opens the window of the floating group `group` at `bounds`. It closes again when the main window is gone before it is there.
    fn open_floating_window(&mut self, group: GroupId, bounds: crate::FloatingBounds, context: &mut Context<'_, Self>) {
        let docking = self.docking.clone();
        let window_bounds = Bounds::new(point(px(bounds.x), px(bounds.y)), size(px(bounds.width), px(bounds.height)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            titlebar: None,
            focus: self.docking.read(context).takes_focus_when_opened(group),
            kind: WindowKind::Floating,
            ..WindowOptions::default()
        };
        let opening = context.open_window(options, move |window, window_context| {
            window_context.new(|view_context| FloatingToolWindow::new(docking, group, window, view_context))
        });
        self.opening.insert(group);
        context
            .spawn(async move |this, task_context| {
                let opened = opening.await;
                let window = opened.as_ref().ok().copied();
                let recorded = this.update(task_context, |this, this_context| {
                    this.opening.remove(&group);
                    match opened {
                        Ok(handle) => {
                            this.floating_windows.insert(group, handle.into());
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

    /// Starts watching a press on the title bar of `id`.
    fn press_title(&mut self, id: ToolWindowId, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        self.drag = Some(Drag::Pressed { id, start: position });
        context.notify();
    }

    /// Starts moving the splitter after child `index` of the split at `path`.
    fn press_splitter(&mut self, path: Vec<usize>, index: usize, axis: SplitAxis, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let service = self.docking.read(context);
        let Some(DockNode::Split(split)) = service.layout().root().at(&path) else { return };
        let next =
            split.children.iter().enumerate().skip(index.saturating_add(1)).find(|(_, child)| service.layout().takes_space(&child.node)).map(|(next, _)| next);
        let drawn = self.drawn.borrow();
        let length = |child: usize| {
            let mut child_path = path.clone();
            child_path.push(child);
            drawn.nodes.get(&child_path).map(|bounds| f32::from(if axis == SplitAxis::Row { bounds.size.width } else { bounds.size.height }))
        };
        let (Some(first), Some(second)) = (length(index), next.and_then(length)) else { return };
        drop(drawn);
        self.drag = Some(Drag::Splitter { path, index, axis, start: position, first, total: first + second });
        context.notify();
    }

    /// Follows the pointer during a drag.
    fn drag_moved(&mut self, position: Point<Pixels>, is_control_held: bool, context: &mut Context<'_, Self>) {
        match self.drag.clone() {
            Some(Drag::Splitter { path, index, axis, start, first, total }) => {
                let delta = f32::from(if axis == SplitAxis::Row { position.x - start.x } else { position.y - start.y });
                let share = if total > 0.0 { (first + delta) / total } else { 0.5 };
                let split = path.iter().map(ToString::to_string).collect::<Vec<_>>().join("/");
                let arguments = CommandArguments::default().with("split", split).with("index", index.to_string()).with("share", share.to_string());
                let outcome = CommandDispatcher::run(RESIZE_PANE, &arguments, context);
                tracing::trace!(?outcome, "splitter moved");
            }
            Some(Drag::Pressed { id, start }) => {
                let moved = f32::from((position.x - start.x).abs()).max(f32::from((position.y - start.y).abs()));
                if moved >= DRAG_THRESHOLD {
                    let pane =
                        self.docking.read(context).layout().group_of(id).and_then(|group| self.drawn.borrow().groups.get(&group.id).map(|(_, bounds)| *bounds));
                    let grab = pane.map_or_else(|| point(px(0.0), px(0.0)), |bounds| start - bounds.origin);
                    let pane_size = pane.map(|bounds| bounds.size);
                    self.drag = Some(Drag::Window { id, position, grab, pane_size, is_docking_suppressed: is_control_held });
                    context.notify();
                }
            }
            Some(Drag::Window { id, grab, pane_size, .. }) => {
                self.drag = Some(Drag::Window { id, position, grab, pane_size, is_docking_suppressed: is_control_held });
                context.notify();
            }
            None => {}
        }
    }

    /// Ends a drag: a window dropped on a guide docks there (DOCK-026); dropped anywhere else, or with Ctrl held, it
    /// floats where it was dropped, keeping its size (DOCK-027, DOCK-043). `window_origin` is where the main window
    /// is on the screen.
    fn drag_ended(&mut self, window_origin: Point<Pixels>, context: &mut Context<'_, Self>) {
        let guides = self.guides(context);
        let drag = self.drag.take();
        context.notify();
        let Some(Drag::Window { id, position, grab, pane_size, .. }) = drag else { return };
        let (command, arguments) = if let Some(guide) = guide_at(&guides, position) {
            (DOCK_TOOL_WINDOW, CommandArguments::default().with("toolWindow", id.as_str()).with("target", guide.target.to_string()))
        } else {
            let corner = window_origin + position - grab;
            let mut arguments = CommandArguments::default()
                .with("toolWindow", id.as_str())
                .with("x", f32::from(corner.x).to_string())
                .with("y", f32::from(corner.y).to_string());
            if let Some(size) = pane_size {
                arguments = arguments.with("width", f32::from(size.width).to_string()).with("height", f32::from(size.height).to_string());
            }
            (FLOAT, arguments)
        };
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(?outcome, "tool window dropped");
    }

    /// Returns the guides shown while a window is dragged: the edge targets and the cross over the pane under the
    /// pointer.
    fn guides(&self, app: &gpui::App) -> Vec<DockGuide> {
        let Some(Drag::Window { position, is_docking_suppressed: false, .. }) = &self.drag else { return Vec::new() };
        let metrics = ActiveTheme::of(app).metrics;
        let drawn = self.drawn.borrow();
        let Some(area) = drawn.area else { return Vec::new() };
        let mut guides = edge_guides(area, &metrics);
        if let Some((group, (_, pane))) = drawn.groups.iter().find(|(_, (_, bounds))| bounds.contains(position)) {
            guides.extend(cross_guides(*group, *pane, &metrics).guides);
        }
        guides
    }

    /// Returns the docked tree from `node` at `path`, or `None` when it takes no space.
    fn render_node(&self, node: &DockNode, path: &[usize], window: &mut Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let service = self.docking.read(context);
        if !service.layout().takes_space(node) {
            return None;
        }
        let theme = ActiveTheme::of(context);
        match node {
            DockNode::DocumentWell => Some(div().size_full().child(self.document_well.clone()).into_any_element()),
            DockNode::Group(group) => {
                let entity = context.entity().downgrade();
                let on_press: TitlePress = Rc::new(move |id, event, _, press_app| {
                    if entity.update(press_app, |this, this_context| this.press_title(id, event.position, this_context)).is_err() {
                        tracing::debug!("the dock area is gone");
                    }
                });
                let group = group.clone();
                let docking = self.docking.clone();
                let frame = render_group_frame(&group, &docking, FramePlace::Docked, Some(on_press), window, context)?;
                let drawn = Rc::clone(&self.drawn);
                let group_path = path.to_vec();
                let recorder = canvas(
                    move |bounds, _, _| {
                        drawn.borrow_mut().groups.insert(group.id, (group_path, bounds));
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full();
                Some(div().relative().size_full().child(frame).child(recorder).into_any_element())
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
                container = container.child(Self::render_splitter(path.to_vec(), before, axis, theme, context));
            }
            previous = Some(index);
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
            container = container.child(
                div()
                    .relative()
                    .flex_grow(if shown_weight > 0.0 { child.weight / shown_weight } else { 1.0 })
                    .flex_basis(px(0.0))
                    .min_w_0()
                    .min_h_0()
                    .child(element)
                    .child(recorder),
            );
        }
        container.into_any_element()
    }

    /// Returns the splitter after child `index` of the split at `path`.
    fn render_splitter(path: Vec<usize>, index: usize, axis: SplitAxis, theme: &Theme, context: &mut Context<'_, Self>) -> AnyElement {
        let width = px(theme.metrics.splitter_width.get());
        let splitter = div().id(gpui::ElementId::Name(format!("splitter-{path:?}-{index}").into())).flex_none();
        let splitter = if axis == SplitAxis::Row { splitter.w(width).h_full().cursor_col_resize() } else { splitter.h(width).w_full().cursor_row_resize() };
        splitter
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, event: &gpui::MouseDownEvent, _, this_context| {
                    this.press_splitter(path.clone(), index, axis, event.position, this_context);
                }),
            )
            .into_any_element()
    }

    /// Returns the auto-hide strip of `side` with a tab for each of `windows` (DOCK-012, DOCK-039, DOCK-040): each
    /// tab is its label, as long as the label, with a bar on the strip's outer side; tabs start at the strip's start,
    /// with a gap between them.
    fn render_strip(&self, side: DockSide, windows: &[ToolWindowId], theme: &Theme, window: &Window, app: &gpui::App) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let strip = metrics.auto_hide_strip.get();
        let bar = metrics.auto_hide_tab_bar.get();
        let font_size = theme.fonts.user_interface_size.get();
        let is_vertical = matches!(side, DockSide::Left | DockSide::Right);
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
            let bar_element = div().flex_none().bg(to_color(colors.auto_hide_bar));
            let name = SharedString::from(format!("auto-hide-tab-{id}"));
            let selector = name.to_string();
            let tab = div().id(name).debug_selector(move || selector).flex().flex_none().text_color(to_color(colors.text_dim));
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
            tab.on_click(move |_, _, click_app| run_for(SHOW_TOOL_WINDOW, id, click_app)).on_hover(move |is_hovered, _, hover_app| {
                if *is_hovered && SettingsRegistry::get(hover_app, &SHOW_AUTO_HIDDEN_WINDOWS_ON_HOVER) {
                    run_for(SHOW_TOOL_WINDOW, id, hover_app);
                }
            })
        });
        let container = div().flex().flex_none().gap(px(metrics.auto_hide_tab_gap.get())).bg(to_color(colors.frame_background)).children(tabs);
        if is_vertical { container.flex_col().w(px(strip)).h_full() } else { container.flex_row().h(px(strip)).w_full() }.into_any_element()
    }

    /// Returns the slid-out auto-hidden window, next to its strip (DOCK-033).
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
        let docking = self.docking.clone();
        let frame = render_group_frame(&group, &docking, FramePlace::SlidOut, None, window, context)?;
        let strip = theme.metrics.auto_hide_strip.get();
        let margin = theme.metrics.frame_margin.get();
        let offset = |strip_side: DockSide| if strips.contains_key(&strip_side) { strip } else { margin };
        let share = theme.metrics.side_pane_width_fraction;
        let panel = div().absolute().occlude().on_mouse_down_out(|_, _, out_app| {
            let outcome = CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), out_app);
            tracing::trace!(?outcome, "clicked outside the slid-out window");
        });
        let width = f32::from(area.size.width) * share;
        let height = f32::from(area.size.height) * share;
        let panel = match side {
            DockSide::Left => panel.left(px(offset(DockSide::Left))).top(px(0.0)).bottom(px(offset(DockSide::Bottom))).w(px(width)),
            DockSide::Right => panel.right(px(offset(DockSide::Right))).top(px(0.0)).bottom(px(offset(DockSide::Bottom))).w(px(width)),
            DockSide::Top => panel.top(px(offset(DockSide::Top))).left(px(offset(DockSide::Left))).right(px(offset(DockSide::Right))).h(px(height)),
            DockSide::Bottom => panel.bottom(px(offset(DockSide::Bottom))).left(px(offset(DockSide::Left))).right(px(offset(DockSide::Right))).h(px(height)),
        };
        Some(panel.child(frame).into_any_element())
    }

    /// Returns the dock guides and the drop preview while a window is dragged (DOCK-013 to DOCK-016).
    fn render_drag_overlay(&self, theme: &Theme, app: &gpui::App) -> Option<AnyElement> {
        let Some(Drag::Window { position, .. }) = &self.drag else { return None };
        let colors = &theme.colors;
        let drawn = self.drawn.borrow();
        let area = drawn.area?;
        let guides = self.guides(app);
        let pane_under = drawn.groups.iter().find(|(_, (_, bounds))| bounds.contains(position)).map(|(group, (path, bounds))| (*group, path.clone(), *bounds));
        let mut overlay = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
        if let Some(guide) = guide_at(&guides, *position) {
            let (pane, outer) = pane_under.as_ref().map_or((area, area), |(_, path, pane)| {
                let outer = path.split_last().and_then(|(_, parent)| drawn.nodes.get(parent).copied()).unwrap_or(area);
                (*pane, outer)
            });
            let preview = drop_preview(guide.target, area, pane, outer, theme.metrics.side_pane_width_fraction);
            overlay = overlay.child(
                placed(preview, area)
                    .bg(to_color(colors.drop_preview_fill))
                    .border(px(theme.metrics.drop_preview_border.get()))
                    .border_color(to_color(colors.drop_preview_border)),
            );
        }
        if let Some((group, _, pane)) = pane_under {
            let cross = cross_guides(group, pane, &theme.metrics);
            overlay = overlay.child(placed(cross.plate, area).bg(to_color(colors.dock_plate_fill)).border_1().border_color(to_color(colors.dock_plate_border)));
        }
        for guide in guides {
            overlay = overlay.child(
                placed(guide.bounds, area)
                    .bg(to_color(colors.dock_target_fill))
                    .border_1()
                    .border_color(to_color(colors.dock_target_border))
                    .p(px(7.0))
                    .child(target_glyph(guide.target).border_color(to_color(colors.dock_target_glyph))),
            );
        }
        Some(deferred(overlay).with_priority(3).into_any_element())
    }
}

/// Returns the glyph of a dock target: a window outline whose thick side shows where the window would go.
fn target_glyph(target: crate::DockTarget) -> gpui::Div {
    let glyph = div().size_full().border_1();
    let side = match target {
        crate::DockTarget::MainWindowEdge(side)
        | crate::DockTarget::Group { position: crate::GroupPosition::Inside(side) | crate::GroupPosition::Outside(side), .. } => side,
        crate::DockTarget::Group { position: crate::GroupPosition::Center, .. } => return glyph.border_t_4().border_b_4(),
    };
    match side {
        DockSide::Left => glyph.border_l_4(),
        DockSide::Top => glyph.border_t_4(),
        DockSide::Right => glyph.border_r_4(),
        DockSide::Bottom => glyph.border_b_4(),
    }
}

/// Returns a div placed at `bounds`, which are window coordinates, inside the dock area at `area`.
fn placed(bounds: Bounds<Pixels>, area: Bounds<Pixels>) -> gpui::Div {
    div().absolute().left(bounds.left() - area.left()).top(bounds.top() - area.top()).w(bounds.size.width).h(bounds.size.height)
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
        self.drawn.borrow_mut().nodes.clear();
        self.drawn.borrow_mut().groups.clear();
        let listener = self.drag.is_some().then(|| drag_listener(context.entity().downgrade()));
        let middle = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(top)
            .child(div().relative().flex_1().min_h_0().children(docked).child(area_recorder).children(overlay))
            .child(bottom);
        let menu = self.position_menu.as_ref().map(|(popup, _)| popup.clone());
        div().relative().flex().flex_row().size_full().child(left).child(middle).child(right).children(slid_out).children(listener).children(menu)
    }
}

/// Returns an element that follows the pointer anywhere in the window while a drag is in progress.
fn drag_listener(area: WeakEntity<DockArea>) -> AnyElement {
    let moved_area = area.clone();
    pointer_capture(
        move |event: &MouseMoveEvent, _, app| {
            if moved_area.update(app, |this, context| this.drag_moved(event.position, event.modifiers.control, context)).is_err() {
                tracing::debug!("the dock area is gone");
            }
        },
        move |_: &MouseUpEvent, released_window, app| {
            let window_origin = released_window.bounds().origin;
            if area.update(app, |this, context| this.drag_ended(window_origin, context)).is_err() {
                tracing::debug!("the dock area is gone");
            }
        },
    )
}
