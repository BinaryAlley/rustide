//! The [`DocumentGroupView`] type: a row of document tabs and, under it, the document that shows.

use std::{
    cell::Cell,
    collections::HashSet,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, deferred,
    div, point, prelude::FluentBuilder as _, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeColor};

use crate::{
    ACTIVATE_DOCUMENT, ActiveTheme, CHOOSE_FROM_TAB_LIST, CLOSE_DOCUMENT, CLOSE_TAB_LIST, CommandDispatcher, DISMISS_TAB_OVERFLOW_HINT, DockSide,
    DocumentEntry, DocumentFocus, DocumentWell, DocumentWellEvent, FLOAT_DOCUMENT, FloatingHost, MOVE_TAB, MenuPopup, MenuPopupEvent, PageWithTab,
    SET_TAB_LAYOUT, SettingsRegistry, TAB_LIST, TabLayout, TooltipView,
    docking_commands::USUAL_FLOATING_BOUNDS,
    document_groups::DocumentGroupId,
    document_tab::{DocumentTab, TabBounds, TabPlace, TabPress, TabState, run_with_path},
    document_tab_menu::document_tab_menu,
    document_well::OpenTab,
    document_well_settings::{MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, PINNED_TABS_HAVE_THEIR_OWN_ROW},
    document_well_view::focus_activated,
    floating_document::DocumentArea,
    floating_panels::room_of,
    icon,
    pointer_capture::cancellable_pointer_capture,
    tab_drag::{OtherTab, ShownTabs, TabDrag, TabDragStep},
    tab_list_popup::{TabListEvent, TabListPopup},
    tab_measurer::TabMeasurer,
    tab_strip_layout::{StripRoom, TabSlot, TabStripLayout},
    text_field_in_use::TextFieldInUse,
    to_color,
    tool_window_in_use::ToolWindowInUse,
    window_placing::{place_of_drop, to_place},
};

/// The gear at the right end of the tab strip, which opens the tab well's options (DOCWELL-015, DOCWELL-018).
const TAB_WELL_OPTIONS: CommandId = CommandId::new("window.tab-well-options");

/// The hint shown the first time the tabs do not fit in one row (DOCWELL-037).
const OVERFLOW_HINT: &str = "Not every tab fits. Turn the mouse wheel down over the tabs to show them all in several rows, and up to go back to one row.";

/// Where a group of documents was drawn.
#[derive(Debug, Clone, Copy, Default)]
struct DrawnGroup {
    /// The whole of it.
    whole: Option<Bounds<Pixels>>,
    /// The rows of tabs.
    strip: Option<Bounds<Pixels>>,
}

/// A tab that is dragged outside the strip (DOCWELL-071).
#[derive(Debug, Clone)]
struct TornTab {
    /// The path of its document.
    path: PathBuf,
    /// Where the pointer is.
    pointer: Point<Pixels>,
}

/// A row of tabs, one for each document that has its tab here, and under it the one of them that shows: a group in the document well of the main window
/// (DOCWELL-077), or what the window of a floating document has below its title bar (DOCWELL-068).
pub(crate) struct DocumentGroupView {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// Which of them it shows: those of a group of the well, or the one that floats here.
    area: DocumentArea,
    /// Where it was drawn in the last frame, and where the row of tabs was, in the window.
    drawn: Rc<Cell<DrawnGroup>>,
    /// The tab that was dragged out of the strip, whose document floats where it is let go.
    torn: Option<TornTab>,
    /// How wide each tab is.
    measurer: TabMeasurer,
    /// Where each tab was drawn in the last frame.
    tab_bounds: TabBounds,
    /// The width of a row of tabs in the last frame, from the first tab's left edge to the strip's right end.
    row_width: Rc<Cell<Option<f32>>>,
    /// Where the tab list button was drawn in the last frame.
    tab_list_button: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The tab pressed or dragged along the strip.
    drag: Option<TabDrag<PathBuf>>,
    /// The open tab list and its subscription.
    tab_list: Option<(Entity<TabListPopup>, Subscription)>,
    /// The open context menu of a tab and its subscription (DOCWELL-057).
    tab_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The hint about the mouse wheel, created the first time it shows.
    overflow_hint: Option<AnyView>,
    /// The focus of all of this, which holds that of the document.
    focus_handle: FocusHandle,
    /// The subscriptions that keep the view up to date.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for DocumentGroupView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentGroupView").field("drag", &self.drag).finish_non_exhaustive()
    }
}

impl DocumentGroupView {
    /// Creates the view of those of `documents` that have their tabs in `area`. While the focus is in it, the user works in the document that it shows, not in
    /// a tool window.
    pub(crate) fn new(documents: Entity<DocumentWell>, area: DocumentArea, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let subscriptions = vec![
            context.on_focus_in(&focus_handle, window, |this, window, context| {
                ToolWindowInUse::leave(context);
                TextFieldInUse::follow_focus(window, context);
                this.activate_shown(context);
            }),
            context.observe_in(&documents, window, |this, documents, window, context| {
                let well = documents.read(context);
                this.drag = this.drag.take().filter(|drag| well.area_of(drag.item()) == Some(this.area));
                this.torn = this.torn.take().filter(|torn| well.area_of(&torn.path) == Some(this.area));
                this.sync_tab_list(window, context);
                context.notify();
            }),
            context.observe_global::<SettingsRegistry>(|this, context| {
                // Without the wheel the hint about it says something wrong (DOCWELL-062).
                if this.documents.read(context).is_overflow_hint_shown() && !SettingsRegistry::get(context, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS) {
                    this.documents.update(context, DocumentWell::dismiss_overflow_hint);
                }
                context.notify();
            }),
            context.observe_global::<ToolWindowInUse>(|_, context| context.notify()),
            context.subscribe_in(&documents, window, move |this, _, event: &DocumentWellEvent, window, context| {
                // The well does this for its groups, because a document can become active in a group before that has a view.
                let is_here = |shown| shown == area && matches!(area, DocumentArea::Floating(_));
                focus_activated(&this.documents, event, is_here, window, context);
            }),
        ];
        let tab_bounds = match area {
            DocumentArea::Group(_) => documents.read(context).tab_places(),
            DocumentArea::Floating(_) => documents.read(context).floating_tab_places(),
        };
        Self {
            documents,
            area,
            drawn: Rc::default(),
            torn: None,
            measurer: TabMeasurer::default(),
            tab_bounds,
            row_width: Rc::default(),
            tab_list_button: Rc::default(),
            drag: None,
            tab_list: None,
            tab_menu: None,
            overflow_hint: None,
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    /// Makes the document that shows here the active one, because the focus has come into it from a document elsewhere (DOCWELL-072).
    fn activate_shown(&self, context: &mut Context<'_, Self>) {
        let well = self.documents.read(context);
        let shown = well.shown_in(self.area).map(|entry| entry.path().to_path_buf());
        if let Some(path) = shown.filter(|path| well.active().is_some_and(|active| active.path() != path.as_path())) {
            let activated = self.documents.update(context, |documents, well_context| documents.activate_with_focus(&path, DocumentFocus::Stays, well_context));
            tracing::trace!(?activated, "the focus came into another document");
        }
    }

    /// Forgets where the tabs of this group were drawn, and those that no group has any more. The places are shared with the other groups. A floating document
    /// has its one tab always, and its places are shared with the other floating ones.
    fn forget_tab_places(&self, app: &App) {
        if self.group().is_some() {
            let well = self.documents.read(app);
            let elsewhere: HashSet<&Path> = well
                .docked_tabs()
                .map(|tab| tab.entry.path())
                .filter(|_| well.groups().axis().is_some())
                .filter(|path| well.group_of(path) != self.group())
                .collect();
            self.tab_bounds.borrow_mut().retain(|path, _| elsewhere.contains(path.as_path()));
        }
    }

    /// Returns the group of the well that this shows, or `None` for the window of a floating document.
    const fn group(&self) -> Option<DocumentGroupId> {
        match self.area {
            DocumentArea::Group(group) => Some(group),
            DocumentArea::Floating(_) => None,
        }
    }

    /// Returns what the floating document at `path` looks like once it is docked in this group at `index`, or where a new tab goes: its page below the row of
    /// tabs, and its tab at that place in the row (DOCWELL-071). `None` before the first frame.
    pub(crate) fn docked_shape(&self, path: &Path, index: Option<usize>, app: &App) -> Option<PageWithTab> {
        let theme = ActiveTheme::of(app);
        let whole = self.drawn.get().whole?;
        let row_height = px(theme.metrics.document_tab_height.get());
        let well = self.documents.read(app);
        let place = well.place_when_docked(path, self.group()?, index, app);
        let drawn = self.tab_bounds.borrow();
        let tabs: Vec<Bounds<Pixels>> = well.tabs_in(self.area).filter(|tab| !tab.is_preview).filter_map(|tab| drawn.get(tab.entry.path()).copied()).collect();
        let strip_bottom = self.drawn.get().strip.filter(|_| !tabs.is_empty()).map_or_else(|| whole.top() + row_height, |strip| strip.bottom());
        let gap = px(theme.metrics.document_tab_gap.get());
        let left = tabs.get(place).map(Bounds::left).or_else(|| tabs.last().map(|last| last.right() + gap)).unwrap_or_else(|| whole.left());
        let own_width = well.floating_tab_places().borrow().get(path).map(|tab| tab.size.width);
        let width = own_width.or_else(|| tabs.first().map(|tab| tab.size.width)).unwrap_or(whole.size.width / 4.0).min(whole.size.width);
        Some(PageWithTab {
            page: Bounds::from_corners(point(whole.left(), strip_bottom), whole.bottom_right()),
            tab: Bounds::new(point(left.min(whole.right() - width), strip_bottom - row_height), size(width, row_height)),
            tab_side: DockSide::Top,
        })
    }

    /// Returns the place among the tabs that a tab gets which is let go at `position`, or `None` when that is not on the row of tabs (DOCWELL-071).
    pub(crate) fn tab_place_at(&self, position: Point<Pixels>, app: &App) -> Option<usize> {
        let DrawnGroup { whole, strip } = self.drawn.get();
        let tabs: Vec<PathBuf> = self.documents.read(app).tabs_in(self.area).filter(|tab| !tab.is_preview).map(|tab| tab.entry.path().to_path_buf()).collect();
        if tabs.is_empty() {
            // Without a tab there is no row, and the whole of it takes the first one.
            return whole.filter(|bounds| bounds.contains(&position)).map(|_| 0);
        }
        strip.filter(|bounds| bounds.contains(&position))?;
        let drawn = self.tab_bounds.borrow();
        let mut places = tabs.iter().enumerate().filter_map(|(index, path)| Some((index, *drawn.get(path)?)));
        let in_row = |bounds: &Bounds<Pixels>| (bounds.top()..bounds.bottom()).contains(&position.y);
        let before = places.rfind(|(_, bounds)| in_row(bounds) && bounds.left() <= position.x);
        Some(before.map_or(0, |(index, bounds)| if position.x < bounds.right() { index } else { index + 1 }))
    }

    /// Opens the tab list's popup when the well says the list is open here, and closes it when it says it is closed. A
    /// list closed without a choice gives the focus back to what held it.
    fn sync_tab_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_open = self.documents.read(context).open_tab_list() == Some(self.area);
        if is_open && self.tab_list.is_none() {
            let origin = self.tab_list_button.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left(), bounds.bottom()));
            let list = (self.documents.clone(), self.area);
            let popup = context.new(|popup_context| TabListPopup::new(list, origin, window, popup_context));
            let subscription = context.subscribe_in(&popup, window, |_, _, event: &TabListEvent, window, context| {
                let (command, arguments) = match event {
                    TabListEvent::Dismissed => (CLOSE_TAB_LIST, CommandArguments::default()),
                    TabListEvent::Chosen(path) => (CHOOSE_FROM_TAB_LIST, CommandArguments::default().with("path", path.to_string_lossy())),
                    TabListEvent::Closed(path) => {
                        // The list goes first and gives the focus back, which a question about unsaved changes then takes from the right place.
                        let closed_path = path.to_string_lossy().into_owned();
                        window.defer(context, move |_, app| run_with_path(CLOSE_DOCUMENT, &closed_path, app));
                        (CLOSE_TAB_LIST, CommandArguments::default())
                    }
                };
                let outcome = CommandDispatcher::run(command, &arguments, context);
                tracing::debug!(%command, ?outcome, "tab list used");
            });
            self.tab_list = Some((popup, subscription));
        } else if !is_open && let Some((popup, _)) = self.tab_list.take() {
            let focus = popup.read(context).focus().clone();
            if focus.handle().is_focused(window) {
                focus.give_back(window, context);
            }
        }
    }

    /// Opens the context menu of the tab of the document at `path` at `position` in the window (DOCWELL-057).
    fn open_tab_menu(&mut self, path: &Path, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let rows = document_tab_menu(self.documents.read(context), path, context);
        if rows.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(rows, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.tab_menu = None;
                popup_context.notify();
            }
        });
        self.tab_menu = Some((popup, subscription));
        context.notify();
    }

    /// Starts watching a press at `position` on the tab of `path`, which may become a drag along the strip.
    fn press_tab(&mut self, path: &Path, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let well = self.documents.read(context);
        let Some((original_index, pressed)) = well.tabs_in(self.area).enumerate().find(|(_, tab)| tab.entry.path() == path) else { return };
        let pinned_others = well.tabs_in(self.area).filter(|tab| tab.is_pinned && tab.entry.path() != path).count();
        if pressed.is_preview {
            // The preview stands apart from the row that a tab is dragged along (DOCWELL-051).
            return;
        }
        let last = well.tabs_in(self.area).filter(|tab| !tab.is_preview).count().saturating_sub(1);
        let allowed = if pressed.is_pinned { 0..=pinned_others } else { pinned_others..=last };
        self.drag = Some(TabDrag::new(path.to_path_buf(), position, original_index, allowed));
        context.notify();
    }

    /// Returns where the last frame drew the tab of `dragged` and the others.
    fn shown_tabs(&self, dragged: &Path, context: &Context<'_, Self>) -> ShownTabs {
        let drawn = self.tab_bounds.borrow();
        let others = self.documents.read(context).tabs_in(self.area).filter(|tab| !tab.is_preview && tab.entry.path() != dragged).enumerate();
        ShownTabs {
            dragged: drawn.get(dragged).copied(),
            others: others.filter_map(|(index, tab)| Some(OtherTab { index, bounds: *drawn.get(tab.entry.path())? })).collect(),
        }
    }

    /// Follows the pointer while a tab is pressed or dragged; a pointer that leaves the strip vertically ends the drag
    /// along the strip, leaving the tab where it was, and drags its document out of it (DOCWELL-071).
    fn drag_moved(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        if let Some(torn) = &mut self.torn {
            torn.pointer = position;
            context.notify();
            return;
        }
        let strip_height = ActiveTheme::of(context).metrics.document_tab_height.get();
        let Some(shown) = self.drag.as_ref().map(|drag| self.shown_tabs(drag.item(), context)) else { return };
        let Some(drag) = self.drag.as_mut() else { return };
        let before = drag.target();
        if drag.follow(position, strip_height, &shown) == TabDragStep::LeftTheStrip {
            self.torn = self.drag.take().map(|left| TornTab { path: left.item().clone(), pointer: position });
            context.notify();
        } else if drag.target() != before {
            // Until the next frame nothing is where the last one drew it.
            self.forget_tab_places(context);
            context.notify();
        }
    }

    /// Ends a press or a drag: a tab dragged to a new place moves there (DOCWELL-025), and the document of one that was dragged out of the strip floats where
    /// the pointer is, unless that is on the strip again (DOCWELL-071).
    fn drag_ended(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        if let Some(torn) = self.torn.take() {
            context.notify();
            if self.drawn.get().strip.is_none_or(|strip| !strip.contains(&torn.pointer)) {
                self.float_dropped(&torn, window, context);
            }
            return;
        }
        let Some(drag) = self.drag.take() else { return };
        context.notify();
        if let Some(index) = drag.landing() {
            let arguments = CommandArguments::default().with("path", drag.item().to_string_lossy()).with("index", index.to_string());
            let outcome = CommandDispatcher::run(MOVE_TAB, &arguments, context);
            tracing::debug!(?outcome, "document tab dropped");
        }
    }

    /// Returns where a document floats that is let go with the pointer at `pointer`, in this window: as large as its group, and with its title bar under the
    /// pointer. That of a window lies above the place, and that of a panel is part of it.
    fn dropped_bounds(&self, pointer: Point<Pixels>, app: &App) -> Bounds<Pixels> {
        let title = px(ActiveTheme::of(app).metrics.tool_window_title_height.get());
        let above = if self.documents.read(app).floating_host() == FloatingHost::OwnWindow { title / 2.0 } else { -title / 2.0 };
        let usual = size(px(USUAL_FLOATING_BOUNDS.width), px(USUAL_FLOATING_BOUNDS.height));
        Bounds::new(pointer + point(-title * 2.0, above), self.drawn.get().whole.map_or(usual, |whole| whole.size))
    }

    /// Lets the document of `torn` float where it was let go, also on another monitor.
    fn float_dropped(&self, torn: &TornTab, window: &Window, context: &mut Context<'_, Self>) {
        let dropped = self.dropped_bounds(torn.pointer, context);
        let (monitor, place) = if self.documents.read(context).floating_host() == FloatingHost::MainWindow {
            (None, room_of(window, context).shown(to_place(dropped)))
        } else {
            place_of_drop(to_place(dropped + window.bounds().origin), window, context)
        };
        let arguments = CommandArguments::default()
            .with("path", torn.path.to_string_lossy())
            .with("x", place.x.to_string())
            .with("y", place.y.to_string())
            .with("width", place.width.to_string())
            .with("height", place.height.to_string());
        let arguments = match monitor {
            Some(id) => arguments.with("monitor", id.as_str()),
            None => arguments,
        };
        let outcome = CommandDispatcher::run(FLOAT_DOCUMENT, &arguments, context);
        tracing::debug!(?outcome, "document tab dropped outside the strip");
    }

    /// Returns the frame that shows where the document would float that is dragged out of the strip.
    fn render_outline(&self, theme: &Theme, app: &App) -> Option<AnyElement> {
        let place = self.dropped_bounds(self.torn.as_ref()?.pointer, app);
        // The frame counts from the corner of the group.
        let corner = place.origin - self.drawn.get().whole?.origin;
        let frame = div()
            .debug_selector(|| "document-drag-outline".to_owned())
            .absolute()
            .left(corner.x)
            .top(corner.y)
            .w(place.size.width)
            .h(place.size.height)
            .border(px(theme.metrics.drop_preview_border.get()))
            .border_color(to_color(theme.colors.drop_preview_border));
        Some(deferred(frame).with_priority(1).into_any_element())
    }

    /// Puts a dragged tab back where it was (Esc during the drag).
    fn cancel_drag(&mut self, context: &mut Context<'_, Self>) {
        if self.torn.take().is_some() || self.drag.take().is_some() {
            context.notify();
        }
    }

    /// Returns the tabs in the order the strip shows them: tab order, with a dragged tab where it has changed places to (DOCWELL-025).
    fn measure_tabs(&mut self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Vec<DocumentTab> {
        let well = self.documents.read(context);
        let active_path = well.shown_in(self.area).map(DocumentEntry::path);
        self.measurer.begin_frame(theme, context);
        let mut tabs: Vec<DocumentTab> = well
            .tabs_in(self.area)
            .map(|OpenTab { entry, is_pinned, is_preview, color, .. }| {
                let path = entry.path();
                let state = TabState { is_active: active_path == Some(path), is_pinned, is_preview, color };
                let measure = self.measurer.measure(path, entry.drawn_label(context), state.is_active, theme, window);
                DocumentTab::new(path.to_path_buf(), entry.drawn_title(context), entry.tooltip(context), measure, state)
            })
            .collect();
        self.measurer.end_frame(tabs.len(), |path| well.find(path).is_some());
        if let Some(drag) = &self.drag {
            drag.arrange(&mut tabs, |tab, path| tab.path() == path.as_path());
        }
        tabs
    }

    /// Tells the well how the strip laid the tabs out, so automation sees it, and brings a hidden active tab into the
    /// strip (DOCWELL-036). Nothing is told while a tab is dragged or before the strip's width is known.
    fn report_layout(&self, tabs: &[DocumentTab], layout: &TabStripLayout, window: &Window, context: &mut Context<'_, Self>) {
        let Some(group) = self.group().filter(|_| self.drag.is_none() && self.row_width.get().is_some()) else { return };
        let paths_at = |indexes: &[usize]| indexes.iter().filter_map(|index| tabs.get(*index)).map(DocumentTab::path).collect::<Vec<_>>();
        let hidden_active = layout.hidden.iter().filter_map(|index| tabs.get(*index)).find(|tab| tab.state().is_active).map(|tab| tab.path().to_path_buf());
        let well = self.documents.read(context);
        let is_known = |indexes: &[usize], known: &[PathBuf]| paths_at(indexes).into_iter().eq(known.iter().map(PathBuf::as_path));
        let are_rows_known =
            layout.rows.len() == well.drawn_rows_in(group).len() && layout.rows.iter().zip(well.drawn_rows_in(group)).all(|(row, known)| is_known(row, known));
        if are_rows_known && is_known(&layout.hidden, well.hidden_in(group)) && hidden_active.is_none() {
            return;
        }
        let paths = |indexes: &[usize]| paths_at(indexes).into_iter().map(Path::to_path_buf).collect::<Vec<_>>();
        let rows: Vec<Vec<PathBuf>> = layout.rows.iter().map(|row| paths(row)).collect();
        let hidden = paths(&layout.hidden);
        let documents = self.documents.clone();
        window.defer(context, move |_, app| {
            documents.update(app, |deferred_well, well_context| {
                deferred_well.set_drawn_tabs(group, rows, hidden, well_context);
                if let Some(active) = hidden_active {
                    deferred_well.bring_into_view(&active, well_context);
                }
            });
        });
    }

    /// Returns what pressing a tab does: it activates the tab's document and starts watching for a drag (DOCWELL-012,
    /// DOCWELL-025).
    fn tab_press(context: &Context<'_, Self>) -> TabPress {
        let view = context.entity().downgrade();
        Rc::new(move |path, position, _, app| {
            run_with_path(ACTIVATE_DOCUMENT, &path.to_string_lossy(), app);
            if view.update(app, |this, view_context| this.press_tab(path, position, view_context)).is_err() {
                tracing::debug!("the document well closed while a tab was pressed");
            }
        })
    }

    /// Returns what pressing a tab with the right button does: it activates the tab's document and opens the context menu of the tab (DOCWELL-057).
    fn tab_menu_press(context: &Context<'_, Self>) -> TabPress {
        let view = context.entity().downgrade();
        Rc::new(move |path, position, window, app| {
            run_with_path(ACTIVATE_DOCUMENT, &path.to_string_lossy(), app);
            let (menu_view, menu_path) = (view.clone(), path.to_path_buf());
            // The document takes the focus first, so that the menu can give it back to it.
            window.defer(app, move |menu_window, menu_app| {
                if menu_view.update(menu_app, |this, view_context| this.open_tab_menu(&menu_path, position, menu_window, view_context)).is_err() {
                    tracing::debug!("the document well closed while the menu of a tab opened");
                }
            });
        })
    }

    /// Returns the rows of tabs as `layout` places them, the preview and the buttons at the right end of the last row (DOCWELL-015, DOCWELL-023,
    /// DOCWELL-035).
    fn render_rows(
        &self,
        tabs: &[DocumentTab],
        layout: &TabStripLayout,
        end_buttons: Option<AnyElement>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let strip_height = metrics.document_tab_height.get();
        let (on_press, on_menu) = (Self::tab_press(context), Self::tab_menu_press(context));
        let well = self.documents.read(context);
        let is_shown_active = well.shown_in(self.area).map(DocumentEntry::path) == well.active().map(DocumentEntry::path);
        let is_tool_window_in_use = ToolWindowInUse::current(context).is_some() || !is_shown_active;
        let is_floating = self.group().is_none();
        let row_count = layout.rows.len().max(1);
        let mut end_buttons = end_buttons;
        (0..row_count)
            .map(|row_index| {
                let is_last = row_index + 1 == row_count;
                let height = if is_last { strip_height } else { strip_height - metrics.document_tab_row_gap.get() };
                let place = TabPlace { height, on_press: &on_press, on_menu: &on_menu, drawn: &self.tab_bounds, is_tool_window_in_use, is_floating };
                let placed = layout.rows.get(row_index).into_iter().flatten().filter_map(|index| tabs.get(*index));
                let (previews, others): (Vec<&DocumentTab>, Vec<&DocumentTab>) = placed.partition(|tab| tab.state().is_preview);
                let mut render_all = |drawn: Vec<&DocumentTab>| drawn.into_iter().map(|tab| tab.render(&place, &theme, window, context)).collect::<Vec<_>>();
                let (row_tabs, preview) = (render_all(others), render_all(previews));
                let row = div().flex().flex_row().flex_none().h(px(strip_height)).pl(px(1.0)).gap(px(metrics.document_tab_gap.get())).children(row_tabs);
                if is_last { row.child(div().flex_1()).children(preview).children(end_buttons.take()).into_any_element() } else { row.into_any_element() }
            })
            .collect()
    }

    /// Returns the bar over the triangle of the tab list button, which says that some documents have no tab in the strip (DOCWELL-015).
    fn render_tab_list_bar(is_tab_list_open: bool, theme: &Theme) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let width = metrics.tab_list_bar_width.get();
        div()
            .debug_selector(|| "document-tab-list-bar".to_owned())
            .absolute()
            .top(px(metrics.tab_list_bar_top.get()))
            .left(px((metrics.tab_strip_pressed_button.get() - width) / 2.0))
            .w(px(width))
            .h(px(metrics.tab_list_bar_height.get()))
            .bg(to_color(if is_tab_list_open { colors.tab_strip_button_pressed_glyph } else { colors.tab_strip_button_glyph }))
            .into_any_element()
    }

    /// Returns the tab list button, pressed while the list is open (DOCWELL-016, DOCWELL-028) and with a bar while some tabs are left out (DOCWELL-015), and
    /// the gear, which only the first group has (DOCWELL-077).
    fn render_end_buttons(&self, is_tab_list_open: bool, are_tabs_hidden: bool, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let metrics = &theme.metrics;
        let well = self.documents.read(app);
        // The list of the only group needs no name.
        let named = well.shown_in(self.area).filter(|_| self.group().is_none() || well.groups().axis().is_some());
        let whose = named.map_or_else(CommandArguments::default, |entry| CommandArguments::default().with("path", entry.path().to_string_lossy()));
        let pressed = metrics.tab_strip_pressed_button.get();
        let recorded = Rc::clone(&self.tab_list_button);
        let tab_list = div()
            .id("document-tab-list")
            .debug_selector(|| "document-tab-list".to_owned())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(pressed))
            .h(px(pressed))
            .when(is_tab_list_open, |button| button.bg(to_color(theme.colors.tab_strip_button_pressed_fill)))
            .child(icon("dropdown-arrow", window))
            .children(are_tabs_hidden.then(|| Self::render_tab_list_bar(is_tab_list_open, theme)))
            .child(canvas(move |bounds, _, _| recorded.set(Some(bounds)), |_, (), _, _| {}).absolute().top_0().left_0().size_full())
            .tooltip(TooltipView::builder("Tab List"))
            .on_click(move |_, _, click_app| run_command(TAB_LIST, &whose, click_app));
        let has_options = self.group().is_none_or(|group| group == well.groups().first());
        let options = div()
            .id("document-tab-well-options")
            .debug_selector(|| "document-tab-well-options".to_owned())
            .flex()
            .flex_none()
            .items_center()
            .child(icon("gear", window))
            .tooltip(TooltipView::builder("Tab Well Options"))
            .on_click(|_, _, click_app| run_command(TAB_WELL_OPTIONS, &CommandArguments::default(), click_app));
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .pr(px(1.0))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(tab_list)
            .children(has_options.then_some(options))
            .into_any_element()
    }

    /// Returns the hint about the mouse wheel, under the right end of the strip, `strip_height` tall (DOCWELL-037).
    fn render_overflow_hint(&mut self, strip_height: f32, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        let hint = self.overflow_hint.get_or_insert_with(|| (TooltipView::builder(OVERFLOW_HINT))(window, context)).clone();
        deferred(
            div()
                .id("document-tab-overflow-hint")
                .debug_selector(|| "document-tab-overflow-hint".to_owned())
                .absolute()
                .top(px(strip_height))
                .right_0()
                .child(hint)
                .on_click(|_, _, app| run_command(DISMISS_TAB_OVERFLOW_HINT, &CommandArguments::default(), app)),
        )
        .with_priority(1)
        .into_any_element()
    }

    /// Returns the element that follows the pointer while a tab is pressed or dragged.
    fn render_drag_listener(context: &Context<'_, Self>) -> AnyElement {
        let moved_view = context.entity().downgrade();
        let released_view = context.entity().downgrade();
        let cancelled_view = context.entity().downgrade();
        cancellable_pointer_capture(
            move |event: &MouseMoveEvent, _, app| {
                if moved_view.update(app, |this, view_context| this.drag_moved(event.position, view_context)).is_err() {
                    tracing::debug!("the document well closed during a tab drag");
                }
            },
            move |event: &MouseUpEvent, window, app| {
                let ended = released_view.update(app, |this, view_context| {
                    if this.torn.is_some() {
                        this.drag_moved(event.position, view_context);
                    }
                    this.drag_ended(window, view_context);
                });
                if ended.is_err() {
                    tracing::debug!("the document well closed during a tab drag");
                }
            },
            move |_, app| {
                if cancelled_view.update(app, Self::cancel_drag).is_err() {
                    tracing::debug!("the document well closed during a tab drag");
                }
            },
        )
    }

    /// Returns the tab strip: the rows of tabs, the line in `line_color` under them, if there is one, and what records the strip's width. Turning the
    /// mouse wheel over it switches between one row and several (DOCWELL-034), unless the setting says no (DOCWELL-062).
    fn render_strip(
        &mut self,
        rows: Vec<AnyElement>,
        line_color: Option<ThemeColor>,
        layout: TabLayout,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let strip_height = metrics.document_tab_height.get() * f32::from(u16::try_from(rows.len()).unwrap_or(u16::MAX));
        let line = div().flex_none().h(px(metrics.document_tab_line.get())).when_some(line_color, |line, color| line.bg(to_color(color)));
        let row_width = Rc::clone(&self.row_width);
        let view = context.entity().downgrade();
        let width_recorder = canvas(
            move |bounds, prepaint_window, app| {
                let width = f32::from(bounds.size.width) - 1.0;
                if row_width.get() != Some(width) {
                    row_width.set(Some(width));
                    prepaint_window.defer(app, move |_, deferred_app| {
                        if view.update(deferred_app, |_, view_context| view_context.notify()).is_err() {
                            tracing::debug!("the document well closed before its width was known");
                        }
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let is_well = self.group().is_some();
        let well = self.documents.read(context);
        let hint = (well.is_overflow_hint_shown() && self.group() == Some(well.overflow_hint_group()))
            .then(|| self.render_overflow_hint(strip_height, window, context));
        let drawn = Rc::clone(&self.drawn);
        let strip_recorder = canvas(move |bounds, _, _| drawn.update(|last| DrawnGroup { strip: Some(bounds), ..last }), |_, (), _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full();
        div()
            .id("document-tab-strip")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .children(rows)
            .child(line.absolute().bottom_0().left_0().right_0())
            .child(width_recorder)
            .child(strip_recorder)
            .children(hint)
            .on_scroll(move |event: &ScrollEvent, _, app| {
                app.stop_propagation();
                if !SettingsRegistry::get(app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS) {
                    return;
                }
                let vertical = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    ScrollDelta::Lines(delta) => delta.y,
                };
                let wanted = if vertical < 0.0 { TabLayout::MultipleRows } else { TabLayout::SingleRow };
                if is_well && vertical != 0.0 && wanted != layout {
                    run_command(SET_TAB_LAYOUT, &CommandArguments::default().with("layout", wanted.name()), app);
                }
            })
            .into_any_element()
    }
}

/// Runs `command` with `arguments`, as a click in the tab strip does.
fn run_command(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a tab strip button was used");
}

impl Render for DocumentGroupView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let tabs = self.measure_tabs(&theme, window, context);
        let well = self.documents.read(context);
        let (layout_mode, is_tab_list_open) = (DocumentWell::tab_layout(context), well.open_tab_list() == Some(self.area));
        let active_view = well.shown_in(self.area).map(|entry| entry.view().clone());

        // The preview is the last tab. It takes its room from the others, as the buttons beside it do (DOCWELL-023).
        let preview = tabs.iter().position(|tab| tab.state().is_preview);
        let slots: Vec<TabSlot> =
            tabs.iter().filter(|tab| !tab.state().is_preview).map(|tab| TabSlot { width: tab.width(), is_pinned: tab.state().is_pinned }).collect();
        let gap = metrics.document_tab_gap.get();
        let end_buttons_width = gap + metrics.tab_strip_pressed_button.get() + metrics.document_tab_button_gap.get() + metrics.icon_size.get() + 1.0;
        let preview_width = preview.and_then(|index| tabs.get(index)).map_or(0.0, |tab| gap + tab.width());
        let room = StripRoom { row_width: self.row_width.get().unwrap_or(f32::MAX), end_buttons: end_buttons_width + preview_width, gap };
        let has_pinned_row = SettingsRegistry::get(context, &PINNED_TABS_HAVE_THEIR_OWN_ROW);
        let layout = if has_pinned_row { TabStripLayout::with_pinned_row(&slots, room, layout_mode) } else { TabStripLayout::new(&slots, room, layout_mode) };
        let layout = match preview {
            Some(index) => layout.with_last_tab(index),
            None => layout,
        };
        self.report_layout(&tabs, &layout, window, context);
        self.forget_tab_places(context);
        let line_color =
            tabs.iter().find(|tab| tab.state().is_active).map(|tab| tab.state().color.map_or(theme.colors.accent, |color| color.value(&theme.colors)));
        let end_buttons = (!tabs.is_empty()).then(|| self.render_end_buttons(is_tab_list_open, !layout.hidden.is_empty(), &theme, window, context));
        let rows = self.render_rows(&tabs, &layout, end_buttons, window, context);
        let strip = self.render_strip(rows, line_color, layout_mode, window, context);
        let listener = (self.drag.is_some() || self.torn.is_some()).then(|| Self::render_drag_listener(context));
        let outline = self.render_outline(&theme, context);
        let drawn = Rc::clone(&self.drawn);
        let recorder = canvas(move |bounds, _, _| drawn.update(|last| DrawnGroup { whole: Some(bounds), ..last }), |_, (), _, _| {});
        let popup = self.tab_list.as_ref().map(|(popup, _)| popup.clone());
        let tab_menu = self.tab_menu.as_ref().map(|(menu, _)| menu.clone());
        let border = to_color(theme.colors.document_well_border);
        // Without a document only the background of the frame shows (DOCWELL-019).
        let document_area =
            div().flex_1().min_h_0().when(active_view.is_some(), |filled| filled.border_1().border_t_0().border_color(border)).children(active_view);
        div()
            .track_focus(&self.focus_handle)
            // The editor under the pointer has handled the press by now, so it reported the caret's jump from the tool window.
            .on_any_mouse_down(|_, _, press_app| ToolWindowInUse::leave(press_app))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(to_color(theme.colors.frame_background))
            .child(strip)
            .child(document_area)
            .child(recorder.absolute().top_0().left_0().size_full())
            .children(outline)
            .children(listener)
            .children(popup)
            .children(tab_menu)
    }
}
