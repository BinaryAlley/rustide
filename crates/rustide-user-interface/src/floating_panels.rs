//! The [`FloatingPanels`] type: the floating tool windows inside the main window, where the desktop does not tell a program the places of its windows
//! (DOCK-070).

use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    Render, ResizeEdge, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use rustide_commands::CommandArguments;

use crate::{
    ActiveTheme, CommandDispatcher, DockArea, DockingService, DocumentWellView, FLOAT_DOCUMENT, FloatingBounds, FloatingGroup, FloatingHost, FloatingMove,
    GroupId, PLACE_FLOATING_TOOL_WINDOW, ToolWindowInUse,
    floating_document::{DocumentArea, FloatingDocument, FloatingDocumentId},
    floating_document_window::{close_floating, floating_entry, floating_title, is_active},
    floating_documents::FloatingDocuments,
    floating_panel_place::FloatingPanelPlace,
    floating_tab_rows::FloatingTabRows,
    icon,
    pointer_capture::{DRAG_THRESHOLD, cancellable_pointer_capture},
    resize_edges::edge_strips,
    to_color,
    tool_window_frame::{FramePlace, render_group_frame},
};

/// What a panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelContent {
    /// A floating group of tool windows.
    ToolWindows(GroupId),
    /// A floating document (DOCWELL-074).
    Document(FloatingDocumentId),
}

/// What the user does to a panel with the button down.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PanelDrag {
    /// What the panel shows.
    content: PanelContent,
    /// The edge or corner that is dragged, or `None` for the title bar, which moves the panel.
    edge: Option<ResizeEdge>,
    /// Where the press was.
    start: Point<Pixels>,
    /// Where the panel was then.
    from: FloatingBounds,
    /// Where it is now; `None` until the pointer has moved far enough.
    current: Option<FloatingBounds>,
}

/// The floating tool windows and documents as panels above everything else that belongs to the main window. There is nothing where they have windows of their
/// own, and no panel for a group that the user has made a window of (DOCK-071).
///
/// A panel shows a floating group in the same frame as a window of its own does, and the user moves and resizes it here, because no window of the desktop does
/// it for them. While it is moved, the dock area is told of each step as it is of a window's, and shows the guides (DOCK-055).
#[derive(Debug)]
pub(crate) struct FloatingPanels {
    /// The layout and the registered tool windows.
    docking: Entity<DockingService>,
    /// The dock area, where a panel is docked.
    dock_area: Entity<DockArea>,
    /// The floating documents, and where one is docked.
    floating_documents: Entity<FloatingDocuments>,
    /// What the panel of each floating document shows below its title bar.
    document_views: BTreeMap<FloatingDocumentId, Entity<DocumentWellView>>,
    /// The rows of tabs of the panels, whose tabs can be dragged along them (DOCK-077).
    tab_rows: Entity<FloatingTabRows>,
    /// The drag in progress.
    drag: Option<PanelDrag>,
    /// The arrangement that is drawn, as the number of switches up to it.
    switch_count: usize,
    /// Keep the panels up to date with the layout, the tool window in use, the documents and a tab that is dragged.
    _subscriptions: [Subscription; 4],
}

impl FloatingPanels {
    /// Creates the panels of `docking` and `floating_documents`, which dock in `dock_area`.
    pub(crate) fn new(
        docking: Entity<DockingService>,
        dock_area: Entity<DockArea>,
        floating_documents: Entity<FloatingDocuments>,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let subscription = context.observe(&docking, |this, docking, context| {
            // The dock area ends its part of the drag by itself. In another arrangement, what is dragged may be gone or elsewhere (DOCK-064).
            let service = docking.read(context);
            let is_same_arrangement = this.switch_count == service.switch_count();
            this.switch_count = service.switch_count();
            this.drag = this.drag.filter(|drag| match drag.content {
                PanelContent::ToolWindows(group) => is_same_arrangement && service.open_panel(group).is_some(),
                PanelContent::Document(_) => true,
            });
            context.notify();
        });
        // The title bar of the tool window in use is marked (DOCK-072).
        let in_use_subscription = context.observe_global::<ToolWindowInUse>(|_, context| context.notify());
        let documents = floating_documents.read(context).documents().clone();
        let documents_subscription = context.observe(&documents, |this, documents, context| {
            let floating: Vec<FloatingDocumentId> = documents.read(context).floating().map(|(_, floating)| floating.id).collect();
            this.document_views.retain(|id, _| floating.contains(id));
            this.drag = this.drag.filter(|drag| !matches!(drag.content, PanelContent::Document(id) if !floating.contains(&id)));
            context.notify();
        });
        let tab_rows = context.new(|rows_context| FloatingTabRows::new(docking.clone(), rows_context));
        let rows_subscription = context.observe(&tab_rows, |_, _, context| context.notify());
        let switch_count = docking.read(context).switch_count();
        Self {
            docking,
            dock_area,
            floating_documents,
            document_views: BTreeMap::new(),
            tab_rows,
            drag: None,
            switch_count,
            _subscriptions: [subscription, in_use_subscription, documents_subscription, rows_subscription],
        }
    }

    /// Returns the own place of the panel with `content`, or `None` when it is gone.
    fn bounds_of(&self, content: PanelContent, app: &App) -> Option<FloatingBounds> {
        match content {
            PanelContent::ToolWindows(group) => self.docking.read(app).open_panel(group).map(|floating| floating.bounds),
            PanelContent::Document(id) => {
                let well = self.floating_documents.read(app).documents().read(app);
                well.floating().find(|(_, floating)| floating.id == id).map(|(_, floating)| floating.place.bounds)
            }
        }
    }

    /// Takes note of a press at `start` on the title bar of the panel with `content`, or on its `edge`.
    fn press(&mut self, content: PanelContent, edge: Option<ResizeEdge>, start: Point<Pixels>, window: &Window, context: &mut Context<'_, Self>) {
        let Some(own) = self.bounds_of(content, context) else { return };
        let from = room_of(window, context).shown(own);
        self.drag = Some(PanelDrag { content, edge, start, from, current: None });
        context.notify();
    }

    /// Follows the pointer to `position`.
    fn drag_moved(&mut self, position: Point<Pixels>, is_control_held: bool, window: &Window, context: &mut Context<'_, Self>) {
        let Some(drag) = &mut self.drag else { return };
        let way = position - drag.start;
        let is_far_enough = f32::from(way.x.abs()).max(f32::from(way.y.abs())) > DRAG_THRESHOLD;
        if drag.edge.is_none() && drag.current.is_none() && !is_far_enough {
            return;
        }
        let room = room_of(window, context);
        let place = drag.edge.map_or_else(|| room.moved(drag.from, way), |edge| room.resized(drag.from, edge, way));
        if drag.current.replace(place) != Some(place) {
            context.notify();
        }
        self.tell_dock_area(FloatingMove::Moved { position: Some(position), is_control_held }, context);
    }

    /// Ends the drag with the pointer at `position`: the layout has the place of the panel, and a moved one docks when it was dropped on a guide.
    fn drag_ended(&mut self, position: Point<Pixels>, is_control_held: bool, context: &mut Context<'_, Self>) {
        let Some(PanelDrag { content, from, current: Some(place), .. }) = self.drag else { return self.end(context) };
        // First the place and then the drop, whose reason for docking nothing stays in the status bar that way.
        self.place(content, from, place, context);
        self.tell_dock_area(FloatingMove::Ended { position: Some(position), is_control_held }, context);
        self.end(context);
    }

    /// Ends a drag that Esc was pressed in: the panel is where and as large as it was (DOCK-059).
    fn drag_cancelled(&mut self, context: &mut Context<'_, Self>) {
        self.tell_dock_area(FloatingMove::Cancelled, context);
        self.end(context);
    }

    /// Forgets the drag.
    fn end(&mut self, context: &mut Context<'_, Self>) {
        self.drag = None;
        context.notify();
    }

    /// Tells who shows the guides of `step` while a panel is moved, not while it is resized.
    fn tell_dock_area(&self, step: FloatingMove, context: &mut Context<'_, Self>) {
        let Some(PanelDrag { content, edge: None, current: Some(_), .. }) = self.drag else { return };
        match content {
            PanelContent::ToolWindows(group) => self.dock_area.update(context, |area, area_context| area.floating_window_moved(group, step, area_context)),
            PanelContent::Document(id) => {
                self.floating_documents.update(context, |documents, documents_context| documents.window_moved(id, step, documents_context));
            }
        }
    }

    /// Makes `place` the place of the panel with `content`, which was shown at `from`. Only what is different is told, so that a panel which is shown elsewhere
    /// or smaller because the main window is small keeps the rest of its own place.
    fn place(&self, content: PanelContent, from: FloatingBounds, place: FloatingBounds, context: &mut Context<'_, Self>) {
        let (command, whose) = match content {
            PanelContent::ToolWindows(group) => {
                let layout = self.docking.read(context).layout();
                let Some(shown) = layout.group(group).and_then(|found| layout.shown_window(found)) else { return };
                (PLACE_FLOATING_TOOL_WINDOW, CommandArguments::default().with("toolWindow", shown.as_str()))
            }
            PanelContent::Document(id) => {
                let Some(entry) = floating_entry(self.floating_documents.read(context).documents(), id, context) else { return };
                (FLOAT_DOCUMENT, CommandArguments::default().with("path", entry.path().to_string_lossy()))
            }
        };
        let edges = [("x", from.x, place.x), ("y", from.y, place.y), ("width", from.width, place.width), ("height", from.height, place.height)];
        let changed = edges.into_iter().filter(|(_, before, after)| before.total_cmp(after).is_ne());
        let arguments = changed.fold(whose, |given, (name, _, after)| given.with(name, after.to_string()));
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(?outcome, "floating panel dropped");
    }

    /// Returns the panel of the document that is `floating`: a title bar with its title and Close, and below it what a window of its own shows (DOCWELL-074).
    fn render_document(&mut self, floating: &FloatingDocument, window: &mut Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let id = floating.id;
        let windows = self.floating_documents.read(context);
        let (documents, solution) = (windows.documents().clone(), windows.solution().clone());
        let title = floating_title(&documents, &solution, id, context)?;
        let theme = ActiveTheme::of(context);
        let text_color = if is_active(&documents, id, context) { theme.colors.text_primary } else { theme.colors.text_dim };
        let view = self.document_views.entry(id).or_insert_with(|| {
            let shown = documents.clone();
            context.new(|view_context| DocumentWellView::in_area(shown, DocumentArea::Floating(id), window, view_context))
        });
        let view = view.clone();
        let panels = context.entity().downgrade();
        let close = div()
            .id("floating-document-close")
            .debug_selector(move || format!("floating-document-close-{id}"))
            .flex_none()
            .child(icon("close", window))
            .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation())
            .on_click(move |_, _, click_app| close_floating(&documents, id, click_app));
        let title_bar = div()
            .id("floating-document-title")
            .debug_selector(move || format!("floating-document-title-{id}"))
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .h(px(theme.metrics.tool_window_title_height.get()))
            .px(px(theme.metrics.frame_margin.get()))
            .text_color(to_color(text_color))
            .on_mouse_down(MouseButton::Left, move |event, press_window, press_app| {
                press_panel(&panels, PanelContent::Document(id), None, event, press_window, press_app);
            })
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(close);
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.frame_background))
            .border_1()
            .border_color(to_color(theme.colors.accent))
            .child(title_bar)
            .child(div().flex_1().min_h_0().px(px(theme.metrics.frame_margin.get())).pb(px(theme.metrics.frame_margin.get())).child(view));
        Some(self.render_place(PanelContent::Document(id), floating.place.bounds, frame.into_any_element(), window, context))
    }

    /// Returns the panel of the `floating` group, or `None` when none of its windows is open.
    fn render_panel(&self, floating: &FloatingGroup, window: &mut Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        let group = floating.group.id;
        let title_panels = context.entity().downgrade();
        let on_title_press = move |event: &MouseDownEvent, press_window: &mut Window, app: &mut App| {
            press_panel(&title_panels, PanelContent::ToolWindows(group), None, event, press_window, app);
        };
        let hooks = FloatingTabRows::hooks(&self.tab_rows, group, on_title_press, context);
        let frame = render_group_frame(&floating.group, &self.docking, FramePlace::Panel, Some(&hooks), window, context)?;
        Some(self.render_place(PanelContent::ToolWindows(group), floating.bounds, frame, window, context))
    }

    /// Returns the panel around `frame`, whose own place is `own`: where it is shown now, with the edges that resize it.
    fn render_place(&self, content: PanelContent, own: FloatingBounds, frame: AnyElement, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let dragged = self.drag.filter(|drag| drag.content == content).and_then(|drag| drag.current);
        let place = room_of(window, context).shown(dragged.unwrap_or(own));
        let panels = context.entity().downgrade();
        let raised_docking = self.docking.clone();
        let edge_docking = self.docking.clone();
        let edges = edge_strips(&theme, move |edge, event, press_window, app| {
            // The panel that is resized keeps the focus, and so does everything else.
            press_window.prevent_default();
            bring_to_front(&edge_docking, content, app);
            press_panel(&panels, content, Some(edge), event, press_window, app);
        });
        let name = match content {
            PanelContent::ToolWindows(group) => format!("floating-panel-{}", group.0),
            PanelContent::Document(id) => format!("floating-document-{id}"),
        };
        let selector = name.clone();
        let panel = div()
            .id(gpui::ElementId::Name(name.into()))
            .debug_selector(move || selector)
            .absolute()
            .left(px(place.x))
            .top(px(place.y))
            .w(px(place.width))
            .h(px(place.height))
            .occlude()
            .capture_any_mouse_down(move |_, _, app| bring_to_front(&raised_docking, content, app))
            .child(frame)
            .children(edges);
        panel.into_any_element()
    }
}

impl Render for FloatingPanels {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let service = self.docking.read(context);
        let floating: Vec<FloatingGroup> =
            service.layout().floating().iter().filter(|floating| service.host_of(floating) == FloatingHost::MainWindow).cloned().collect();
        // The last one is drawn last, in front of the others.
        let panels: Vec<AnyElement> = floating.iter().filter_map(|group| self.render_panel(group, window, context)).collect();
        let well = self.floating_documents.read(context).documents().read(context);
        let are_panels = well.floating_host() == FloatingHost::MainWindow;
        let floating_documents: Vec<FloatingDocument> = well.floating_by_use().filter(|_| are_panels).cloned().collect();
        let documents: Vec<AnyElement> = floating_documents.iter().filter_map(|floating| self.render_document(floating, window, context)).collect();
        let listener = self.drag.is_some().then(|| drag_listener(context.entity().downgrade()));
        div().absolute().inset_0().children(documents).children(panels).children(listener).children(FloatingTabRows::listener(&self.tab_rows, context))
    }
}

/// Returns the room that `window`, the main window, has for panels.
pub(crate) fn room_of(window: &Window, app: &App) -> FloatingPanelPlace {
    FloatingPanelPlace::new(window.viewport_size(), &ActiveTheme::of(app).metrics)
}

/// Brings the panel with `content` in front of the others of its kind. One of a document comes forward when it becomes the active one.
fn bring_to_front(docking: &Entity<DockingService>, content: PanelContent, app: &mut App) {
    match content {
        PanelContent::ToolWindows(group) => docking.update(app, |service, context| service.bring_panel_to_front(group, context)),
        PanelContent::Document(_) => {}
    }
}

/// Tells `panels` of a press on the title bar of the panel with `content`, or on its `edge`.
fn press_panel(panels: &WeakEntity<FloatingPanels>, content: PanelContent, edge: Option<ResizeEdge>, event: &MouseDownEvent, window: &Window, app: &mut App) {
    if panels.update(app, |this, context| this.press(content, edge, event.position, window, context)).is_err() {
        tracing::debug!("the floating panels are gone");
    }
}

/// Returns an element that follows the pointer anywhere in the window while a panel is dragged.
fn drag_listener(panels: WeakEntity<FloatingPanels>) -> AnyElement {
    let (moved_panels, cancelled_panels) = (panels.clone(), panels.clone());
    let note = |updated: Result<(), _>| {
        if updated.is_err() {
            tracing::debug!("the floating panels are gone");
        }
    };
    cancellable_pointer_capture(
        move |event, window, app| {
            note(moved_panels.update(app, |this, context| this.drag_moved(event.position, event.modifiers.control, window, context)));
        },
        move |event, _, app| note(panels.update(app, |this, context| this.drag_ended(event.position, event.modifiers.control, context))),
        move |_, app| note(cancelled_panels.update(app, FloatingPanels::drag_cancelled)),
    )
}
