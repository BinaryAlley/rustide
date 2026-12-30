//! The [`FloatingDocuments`] type: the windows of the floating documents, and docking one by dragging it (DOCWELL-067 to DOCWELL-074).

use std::collections::{BTreeMap, BTreeSet};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Point, Render, Styled as _, Subscription, Window, div,
};
use rustide_commands::CommandArguments;
use rustide_platform::NativeWindow;

use crate::{
    ActiveTheme, CommandDispatcher, DOCK_DOCUMENT, DockTarget, DocumentWell, DocumentWellView, FloatingHost, FloatingMove, GroupPosition, Monitor,
    SolutionService,
    dock_guides::{DockGuides, document_cross},
    dock_overlay::{DropPreview, ShownGuides, render_dock_overlay},
    document_well_view::TabGoal,
    floating_document::{FloatingDocument, FloatingDocumentId, FloatingDocumentPlace},
    floating_document_window::{FloatingDocumentWindow, document_window_options, floating_entry, is_active},
    floating_drag::FloatingDragWatch,
    guide_window::GuideWindow,
    window_placing::put_at,
};

/// The window of a floating document, once it is open.
#[derive(Debug)]
struct OpenDocumentWindow {
    /// The window.
    window: AnyWindowHandle,
    /// What tells of its moves, where the system does.
    _drag_watch: Option<FloatingDragWatch>,
}

/// A floating document that the user moves.
#[derive(Debug)]
struct DocumentDrag {
    /// The document, by the number of its window or panel.
    id: FloatingDocumentId,
    /// Where the pointer is in the main window; `None` while it is not over it.
    position: Option<Point<Pixels>>,
    /// Whether Ctrl is held, which keeps the document from docking.
    is_docking_suppressed: bool,
    /// The window of the guides; `None` when they are drawn in the main window, above the panel.
    guides: Option<Entity<GuideWindow>>,
}

/// Where a floating document goes that is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocumentDrop {
    /// It becomes a tab at this place in the row of tabs of a group.
    TabAt(TabGoal),
    /// It becomes a tab where a new one goes.
    NewTab,
}

/// Opens a window for each document that floats, unless it is a panel inside the main window, and closes it once the document is docked or closed. While such a
/// document is moved over the document well, it shows where the document can go, and docks it when it is let go there (DOCWELL-071).
#[derive(Debug)]
pub(crate) struct FloatingDocuments {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The open solution, whose name is in the titles.
    solution: Entity<SolutionService>,
    /// The document well as it is drawn in the main window.
    well_view: Entity<DocumentWellView>,
    /// The main window.
    main_window: AnyWindowHandle,
    /// The windows that are open.
    windows: BTreeMap<FloatingDocumentId, OpenDocumentWindow>,
    /// The documents whose windows are being opened.
    opening: BTreeSet<FloatingDocumentId>,
    /// The drag in progress.
    drag: Option<DocumentDrag>,
    /// Follows the documents.
    _subscription: Subscription,
}

impl FloatingDocuments {
    /// Creates the windows of `documents`, which dock in `well_view`, the document well of the main window `window`.
    pub(crate) fn new(
        documents: Entity<DocumentWell>,
        solution: Entity<SolutionService>,
        well_view: Entity<DocumentWellView>,
        window: &Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let subscription = context.observe(&documents, |this, _, context| this.sync_windows(context));
        let main_window = window.window_handle();
        let mut windows =
            Self { documents, solution, well_view, main_window, windows: BTreeMap::new(), opening: BTreeSet::new(), drag: None, _subscription: subscription };
        windows.sync_windows(context);
        windows
    }

    /// Returns the documents that float.
    pub(crate) const fn documents(&self) -> &Entity<DocumentWell> {
        &self.documents
    }

    /// Returns the open solution.
    pub(crate) const fn solution(&self) -> &Entity<SolutionService> {
        &self.solution
    }

    /// Opens the windows that are missing, and closes those whose documents are docked or closed. A drag of one of these is over, too.
    fn sync_windows(&mut self, context: &mut Context<'_, Self>) {
        let well = self.documents.read(context);
        let is_floating = |id: FloatingDocumentId| well.floating().any(|(_, floating)| floating.id == id);
        let is_drag_over = self.drag.as_ref().is_some_and(|drag| !is_floating(drag.id));
        let stale: Vec<FloatingDocumentId> = self.windows.keys().copied().filter(|id| !is_floating(*id)).collect();
        let have_windows = well.floating_host() == FloatingHost::OwnWindow;
        let missing = |floating: &&FloatingDocument| have_windows && !self.windows.contains_key(&floating.id) && !self.opening.contains(&floating.id);
        let wanted: Vec<FloatingDocument> = well.floating().map(|(_, floating)| floating).filter(missing).cloned().collect();
        if is_drag_over {
            self.end_drag(context);
        }
        for id in stale {
            if let Some(OpenDocumentWindow { window, .. }) = self.windows.remove(&id)
                && window.update(context, |_, closing, _| closing.remove_window()).is_err()
            {
                tracing::debug!(%id, "the window of a document was already closed");
            }
        }
        for floating in wanted {
            self.open_window(&floating, context);
        }
    }

    /// Opens the window of a document that is `floating`. When it cannot be at its place, the document keeps that, so that the window is back at it once its
    /// monitor is (DOCWELL-074). It closes again when the main window is gone before it is there.
    fn open_window(&mut self, floating: &FloatingDocument, context: &mut Context<'_, Self>) {
        let FloatingDocument { id, place } = floating.clone();
        let monitors = Monitor::all(context);
        let title_height = ActiveTheme::of(context).metrics.tool_window_title_height.get();
        let reachable = Monitor::reachable(place.bounds, place.monitor.as_ref(), title_height, &monitors);
        let (bounds, scale_factor) = reachable.as_ref().map_or((place.bounds, 1.0), |(monitor, bounds)| (*bounds, monitor.scale_factor));
        let shown = FloatingDocumentPlace { bounds, monitor: reachable.map(|(monitor, _)| monitor.id.clone()) };
        let options = document_window_options(&shown, is_active(&self.documents, id, context), &monitors, context);
        let (documents, solution) = (self.documents.clone(), self.solution.clone());
        let opening = context.open_window(options, move |window, window_context| {
            window_context.new(|view_context| FloatingDocumentWindow::new(documents, solution, id, window, view_context))
        });
        self.opening.insert(id);
        context
            .spawn(async move |this, task_context| {
                let opened = opening.await;
                let new_window = opened.as_ref().ok().copied();
                if let Some(window) = new_window {
                    put_at(window, bounds, scale_factor, task_context, FloatingDocumentWindow::placed);
                }
                let recorded = this.update(task_context, |this, this_context| {
                    this.opening.remove(&id);
                    match opened {
                        Ok(handle) => {
                            let window = handle.into();
                            let drag_watch = this.watch_moves(id, window, this_context);
                            this.windows.insert(id, OpenDocumentWindow { window, _drag_watch: drag_watch });
                            this.sync_windows(this_context);
                        }
                        Err(error) => {
                            tracing::warn!(%error, "a document could not float in a window, so it has a tab again");
                            this.dock(id, None, this_context);
                        }
                    }
                });
                if recorded.is_err()
                    && let Some(window) = new_window
                {
                    // The main window closed meanwhile, and no other window outlives it (EXITING-002).
                    if window.update(task_context, |_, orphan, _| orphan.remove_window()).is_err() {
                        tracing::debug!("the window of a document that nobody needs was closed already");
                    }
                }
            })
            .detach();
    }

    /// Follows the moves of `window`, which has the document `id`, where the system tells of them.
    fn watch_moves(&self, id: FloatingDocumentId, window: AnyWindowHandle, context: &mut Context<'_, Self>) -> Option<FloatingDragWatch> {
        let moved = move |this: &mut Self, step: FloatingMove, moved_context: &mut Context<'_, Self>| this.window_moved(id, step, moved_context);
        FloatingDragWatch::start_telling(window, self.main_window, context.weak_entity(), Self::guide_window, moved, context)
    }

    /// Follows a move of the window or the panel `id`: shows the guides over the document well, and docks the document when it is let go on a place for it.
    pub(crate) fn window_moved(&mut self, id: FloatingDocumentId, step: FloatingMove, context: &mut Context<'_, Self>) {
        if floating_entry(&self.documents, id, context).is_none() {
            return;
        }
        let is_dragged = self.drag.as_ref().is_some_and(|drag| drag.id == id);
        match step {
            FloatingMove::Moved { position, is_control_held } => self.aim(id, position, is_control_held, context),
            FloatingMove::Ended { position, is_control_held } if is_dragged => {
                self.aim(id, position, is_control_held, context);
                let target = self.target(context);
                self.end_drag(context);
                match target {
                    Some(DocumentDrop::TabAt(goal)) => self.dock(id, Some(goal), context),
                    Some(DocumentDrop::NewTab) => self.dock(id, None, context),
                    None => {}
                }
            }
            FloatingMove::Cancelled if is_dragged => self.end_drag(context),
            // Nothing was seen of a drag that ends before its first step was told.
            FloatingMove::Ended { .. } | FloatingMove::Cancelled => {}
        }
    }

    /// Takes note that `id` is dragged with the pointer at `position`, and shows the guides for that. The window of the guides opens with the first step, also
    /// when there is nothing to show yet, because opening it takes long.
    fn aim(&mut self, id: FloatingDocumentId, position: Option<Point<Pixels>>, is_docking_suppressed: bool, context: &mut Context<'_, Self>) {
        let last = self.drag.take_if(|drag| drag.id == id);
        let guides = if let Some(drag) = last {
            drag.guides
        } else {
            self.end_drag(context);
            let Some(area) = self.well_view.read(context).drawn_bounds() else { return };
            let has_guide_window = self.documents.read(context).floating_host() == FloatingHost::OwnWindow;
            has_guide_window.then(|| GuideWindow::open(area, self.main_window, context))
        };
        self.drag = Some(DocumentDrag { id, position, is_docking_suppressed, guides: guides.clone() });
        match guides {
            Some(window) => {
                let shown = self.shown_guides(context);
                window.update(context, |guide_window, window_context| guide_window.show(shown, window_context));
            }
            None => context.notify(),
        }
    }

    /// Ends the drag, if there is one, and closes the window of the guides.
    fn end_drag(&mut self, context: &mut Context<'_, Self>) {
        if let Some(DocumentDrag { guides, .. }) = self.drag.take() {
            match guides {
                Some(window) => window.update(context, GuideWindow::close),
                None => context.notify(),
            }
        }
    }

    /// Returns the window of the guides as the system knows it, while a document is dragged.
    fn guide_window(&self, app: &App) -> Option<NativeWindow> {
        self.drag.as_ref()?.guides.as_ref()?.read(app).native()
    }

    /// Returns the five targets while a document is dragged over the document well, and the pointer. With Ctrl held there are none (DOCK-027).
    fn guides(&self, app: &App) -> Option<(DockGuides, Point<Pixels>)> {
        let drag = self.drag.as_ref().filter(|drag| !drag.is_docking_suppressed)?;
        let position = drag.position?;
        let area = self.well_view.read(app).drawn_bounds().filter(|area| area.contains(&position))?;
        Some((DockGuides { edges: Vec::new(), cross: Some(document_cross(area, &ActiveTheme::of(app).metrics)) }, position))
    }

    /// Returns where the dragged document would go if it were let go now. The targets lie above the row of tabs.
    fn target(&self, app: &App) -> Option<DocumentDrop> {
        let (guides, position) = self.guides(app)?;
        let metrics = ActiveTheme::of(app).metrics;
        if let Some(guide) = guides.at(position, &metrics) {
            return (guide.target == DockTarget::Documents(GroupPosition::Center)).then_some(DocumentDrop::NewTab);
        }
        if guides.cross.is_some_and(|cross| cross.is_on_plate(position, &metrics)) {
            return None;
        }
        self.well_view.read(app).tab_place_at(position, app).map(DocumentDrop::TabAt)
    }

    /// Returns what is shown while a document is dragged: the targets, and the page with its tab that it would be.
    fn shown_guides(&self, app: &App) -> Option<ShownGuides> {
        let (guides, _) = self.guides(app)?;
        let view = self.well_view.read(app);
        let origin = view.drawn_bounds()?.origin;
        let dragged = self.drag.as_ref().and_then(|drag| floating_entry(&self.documents, drag.id, app));
        let shape = dragged.zip(self.target(app)).and_then(|(entry, target)| {
            let goal = match target {
                DocumentDrop::TabAt(place) => Some(place),
                DocumentDrop::NewTab => None,
            };
            view.docked_shape(entry.path(), goal, app)
        });
        Some(ShownGuides { guides, preview: shape.map(DropPreview::PageWithTab), origin })
    }

    /// Gives the document `id` its tab back, at `goal` or where a new one goes.
    fn dock(&self, id: FloatingDocumentId, goal: Option<TabGoal>, context: &mut Context<'_, Self>) {
        let Some(path) = floating_entry(&self.documents, id, context).map(|entry| entry.path().to_string_lossy().into_owned()) else { return };
        let arguments = CommandArguments::default().with("path", path);
        let place = goal.and_then(|TabGoal { group, index }| Some((self.documents.read(context).groups().index_of(group)?, index)));
        let arguments = match place {
            Some((group, index)) => arguments.with("group", group.to_string()).with("index", index.to_string()),
            None => arguments,
        };
        let outcome = CommandDispatcher::run(DOCK_DOCUMENT, &arguments, context);
        tracing::debug!(?outcome, "a floating document was let go over the document well");
    }
}

impl Render for FloatingDocuments {
    /// Draws the guides in the main window while a panel is dragged. There is nothing otherwise.
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let is_drawn_here = self.drag.as_ref().is_some_and(|drag| drag.guides.is_none());
        let shown = self.shown_guides(context).filter(|_| is_drawn_here);
        let area = self.well_view.read(context).drawn_bounds();
        let overlay = shown.zip(area).map(|(guides, bounds)| {
            let place = div().absolute().left(bounds.left()).top(bounds.top()).w(bounds.size.width).h(bounds.size.height);
            place.child(render_dock_overlay(&guides, &ActiveTheme::of(context)))
        });
        div().absolute().inset_0().children(overlay)
    }
}

#[cfg(test)]
#[path = "../tests/unit/floating_documents.rs"]
mod tests;
