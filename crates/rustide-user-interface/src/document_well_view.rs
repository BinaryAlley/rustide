//! The [`DocumentWellView`] type: the document groups of the main window.

use std::{cell::Cell, collections::BTreeMap, path::Path, rc::Rc};

use gpui::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, Styled as _, Subscription,
    Window, canvas, div, px,
};

use crate::{
    ActiveTheme, DocumentWell, DocumentWellEvent, FloatingHost, PageWithTab, SplitAxis, WindowActivation, document_group_view::DocumentGroupView,
    document_groups::DocumentGroupId, floating_document::DocumentArea, to_color, window_placing::to_place,
};

/// A place in the row of tabs of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TabGoal {
    /// The group.
    pub(crate) group: DocumentGroupId,
    /// The place among its tabs, counted from 0.
    pub(crate) index: usize,
}

/// The document well of the main window: its groups of documents, side by side or one above the other, each with its own row of tabs (DOCWELL-077).
#[derive(Debug)]
pub struct DocumentWellView {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The view of each group.
    groups: BTreeMap<DocumentGroupId, Entity<DocumentGroupView>>,
    /// Where the well was drawn in the last frame, in the window.
    drawn: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The subscriptions that keep the view up to date.
    _subscriptions: [Subscription; 2],
}

impl DocumentWellView {
    /// Creates the view of `documents`; a document that becomes active takes the focus. While the focus is in the well,
    /// the user works in the active document, not in a tool window.
    pub fn new(documents: Entity<DocumentWell>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe_in(&documents, window, |this, _, window, context| {
                this.sync_groups(window, context);
                context.notify();
            }),
            context.subscribe_in(&documents, window, |this, _, event: &DocumentWellEvent, window, context| {
                focus_activated(&this.documents, event, |area| matches!(area, DocumentArea::Group(_)), window, context);
            }),
        ];
        let mut view = Self { documents, groups: BTreeMap::new(), drawn: Rc::default(), _subscriptions: subscriptions };
        view.sync_groups(window, context);
        view
    }

    /// Creates the views of the groups that are new, and lets go of those that are gone.
    fn sync_groups(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let ids: Vec<DocumentGroupId> = self.documents.read(context).groups().ids().collect();
        self.groups.retain(|id, _| ids.contains(id));
        for id in ids {
            let documents = &self.documents;
            self.groups
                .entry(id)
                .or_insert_with(|| context.new(|view_context| DocumentGroupView::new(documents.clone(), DocumentArea::Group(id), window, view_context)));
        }
    }

    /// Returns where the whole well was drawn last, in its window.
    pub(crate) fn drawn_bounds(&self) -> Option<Bounds<Pixels>> {
        self.drawn.get()
    }

    /// Returns the place that a tab gets which is let go at `position`, or `None` when that is not on a row of tabs (DOCWELL-071).
    pub(crate) fn tab_place_at(&self, position: Point<Pixels>, app: &gpui::App) -> Option<TabGoal> {
        self.groups.iter().find_map(|(group, view)| Some(TabGoal { group: *group, index: view.read(app).tab_place_at(position, app)? }))
    }

    /// Returns what the floating document at `path` looks like once it is docked at `goal`, or where a new tab goes (DOCWELL-071). `None` before the first
    /// frame.
    pub(crate) fn docked_shape(&self, path: &Path, goal: Option<TabGoal>, app: &gpui::App) -> Option<PageWithTab> {
        let group = goal.map_or_else(|| self.documents.read(app).focused_group(), |goal| goal.group);
        self.groups.get(&group)?.read(app).docked_shape(path, goal.map(|goal| goal.index), app)
    }
}

/// Gives the document that `event` says became active the focus of `window`, when it has its tab in an area that `is_here` holds for.
pub(crate) fn focus_activated(
    documents: &Entity<DocumentWell>,
    event: &DocumentWellEvent,
    is_here: impl Fn(DocumentArea) -> bool,
    window: &mut Window,
    app: &mut gpui::App,
) {
    let DocumentWellEvent::Activated(path) = event else { return };
    let well = documents.read(app);
    if let Some(entry) = well.find(path).filter(|_| well.area_of(path).is_some_and(is_here)) {
        let handle = entry.focus_handle().clone();
        window.focus(&handle, app);
        WindowActivation::follow_focus(window, app);
    }
}

impl Render for DocumentWellView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let gap = px(theme.metrics.splitter_width.get());
        let well = self.documents.read(context);
        let groups = well.groups();
        let axis = groups.axis().unwrap_or(SplitAxis::Row);
        // A floating window counts its place on the screen, and a panel in the main window (DOCWELL-068).
        let corner = if well.floating_host() == FloatingHost::OwnWindow { window.bounds().origin } else { Point::default() };
        let (drawn, place) = (Rc::clone(&self.drawn), well.drawn_place());
        let recorder = canvas(
            move |bounds, _, _| {
                drawn.set(Some(bounds));
                place.set(Some(to_place(bounds + corner)));
            },
            |_, (), _, _| {},
        );
        let panes = groups.ids().enumerate().filter_map(|(index, id)| {
            let pane = div().debug_selector(move || format!("document-group-{index}")).flex_grow(groups.share(id)).flex_basis(px(0.0)).min_w_0().min_h_0();
            Some(pane.child(self.groups.get(&id)?.clone()))
        });
        let row = div().relative().flex().size_full().gap(gap).bg(to_color(theme.colors.frame_background));
        let row = if axis == SplitAxis::Row { row.flex_row() } else { row.flex_col() };
        row.child(recorder.absolute().top_0().left_0().size_full()).children(panes)
    }
}
