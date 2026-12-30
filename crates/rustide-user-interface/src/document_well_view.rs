//! The [`DocumentWellView`] type: the document tabs and, under them, the active document.

use std::{
    cell::Cell,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, AnyView, AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, deferred,
    div, point, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeColor};

use crate::{
    ACTIVATE_DOCUMENT, ActiveTheme, CHOOSE_FROM_TAB_LIST, CLOSE_DOCUMENT, CLOSE_TAB_LIST, CommandDispatcher, DISMISS_TAB_OVERFLOW_HINT, DocumentEntry,
    DocumentWell, DocumentWellEvent, MOVE_TAB, MenuPopup, MenuPopupEvent, SET_TAB_LAYOUT, SettingsRegistry, TAB_LIST, TabLayout, TooltipView,
    document_tab::{DocumentTab, TabBounds, TabPlace, TabPress, TabState, run_with_path},
    document_tab_menu::document_tab_menu,
    document_well::OpenTab,
    document_well_settings::{MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, PINNED_TABS_HAVE_THEIR_OWN_ROW},
    icon,
    pointer_capture::cancellable_pointer_capture,
    tab_drag::{OtherTab, ShownTabs, TabDrag, TabDragStep},
    tab_list_popup::{TabListEvent, TabListPopup},
    tab_measurer::TabMeasurer,
    tab_strip_layout::{StripRoom, TabSlot, TabStripLayout},
    text_field_in_use::TextFieldInUse,
    to_color,
    tool_window_in_use::ToolWindowInUse,
};

/// The gear at the right end of the tab strip, which opens the tab well's options (DOCWELL-015, DOCWELL-018).
const TAB_WELL_OPTIONS: CommandId = CommandId::new("window.tab-well-options");

/// The hint shown the first time the tabs do not fit in one row (DOCWELL-037).
const OVERFLOW_HINT: &str = "Not every tab fits. Turn the mouse wheel down over the tabs to show them all in several rows, and up to go back to one row.";

/// The document well as drawn: a strip of tabs, one for each open document, and the active document under it.
pub struct DocumentWellView {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// How wide each tab is.
    measurer: TabMeasurer,
    /// Where each tab was drawn in the last frame.
    tab_bounds: TabBounds,
    /// The width of a row of tabs in the last frame, from the first tab's left edge to the strip's right end.
    row_width: Rc<Cell<Option<f32>>>,
    /// Where the tab list button was drawn in the last frame.
    tab_list_button: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The tab pressed or dragged along the strip.
    drag: Option<TabDrag>,
    /// The open tab list and its subscription.
    tab_list: Option<(Entity<TabListPopup>, Subscription)>,
    /// The open context menu of a tab and its subscription (DOCWELL-057).
    tab_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The hint about the mouse wheel, created the first time it shows.
    overflow_hint: Option<AnyView>,
    /// The focus of the well as a whole, which holds the active document's.
    focus_handle: FocusHandle,
    /// The subscriptions that keep the view up to date.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for DocumentWellView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentWellView").field("drag", &self.drag).finish_non_exhaustive()
    }
}

impl DocumentWellView {
    /// Creates the view of `documents`; a document that becomes active takes the focus. While the focus is in the well,
    /// the user works in the active document, not in a tool window.
    pub fn new(documents: Entity<DocumentWell>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let subscriptions = vec![
            context.on_focus_in(&focus_handle, window, |_, window, context| {
                ToolWindowInUse::leave(context);
                TextFieldInUse::follow_focus(window, context);
            }),
            context.observe_in(&documents, window, |this, _, window, context| {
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
            context.subscribe_in(&documents, window, |this, _, event: &DocumentWellEvent, window, context| {
                let DocumentWellEvent::Activated(path) = event else { return };
                if let Some(entry) = this.documents.read(context).find(path) {
                    let handle = entry.focus_handle().clone();
                    window.focus(&handle, context);
                }
            }),
        ];
        let tab_bounds = documents.read(context).tab_places();
        Self {
            documents,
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

    /// Opens the tab list's popup when the well says the list is open, and closes it when it says it is closed. A
    /// list closed without a choice gives the focus back to what held it.
    fn sync_tab_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_open = self.documents.read(context).is_tab_list_open();
        if is_open && self.tab_list.is_none() {
            let origin = self.tab_list_button.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left(), bounds.bottom()));
            let documents = self.documents.clone();
            let popup = context.new(|popup_context| TabListPopup::new(documents, origin, window, popup_context));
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
        let Some((original_index, pressed)) = well.tabs().enumerate().find(|(_, tab)| tab.entry.path() == path) else { return };
        let pinned_others = well.tabs().filter(|tab| tab.is_pinned && tab.entry.path() != path).count();
        if pressed.is_preview {
            // The preview stands apart from the row that a tab is dragged along (DOCWELL-051).
            return;
        }
        let last = well.tabs().filter(|tab| !tab.is_preview).count().saturating_sub(1);
        let allowed = if pressed.is_pinned { 0..=pinned_others } else { pinned_others..=last };
        self.drag = Some(TabDrag::new(path.to_path_buf(), position, original_index, allowed));
        context.notify();
    }

    /// Returns where the last frame drew the tab of `dragged` and the others.
    fn shown_tabs(&self, dragged: &Path, context: &Context<'_, Self>) -> ShownTabs {
        let drawn = self.tab_bounds.borrow();
        let others = self.documents.read(context).tabs().filter(|tab| !tab.is_preview && tab.entry.path() != dragged).enumerate();
        ShownTabs {
            dragged: drawn.get(dragged).copied(),
            others: others.filter_map(|(index, tab)| Some(OtherTab { index, bounds: *drawn.get(tab.entry.path())? })).collect(),
        }
    }

    /// Follows the pointer while a tab is pressed or dragged; a pointer that leaves the strip vertically ends the drag
    /// along the strip, leaving the tab where it was.
    fn drag_moved(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let strip_height = ActiveTheme::of(context).metrics.document_tab_height.get();
        let Some(shown) = self.drag.as_ref().map(|drag| self.shown_tabs(drag.path(), context)) else { return };
        let Some(drag) = self.drag.as_mut() else { return };
        let before = drag.target();
        if drag.follow(position, strip_height, &shown) == TabDragStep::LeftTheStrip {
            self.drag = None;
            context.notify();
        } else if drag.target() != before {
            // Until the next frame nothing is where the last one drew it.
            self.tab_bounds.borrow_mut().clear();
            context.notify();
        }
    }

    /// Ends a press or a drag: a tab dragged to a new place moves there (DOCWELL-025).
    fn drag_ended(&mut self, context: &mut Context<'_, Self>) {
        let Some(drag) = self.drag.take() else { return };
        context.notify();
        if let Some(index) = drag.landing() {
            let arguments = CommandArguments::default().with("path", drag.path().to_string_lossy()).with("index", index.to_string());
            let outcome = CommandDispatcher::run(MOVE_TAB, &arguments, context);
            tracing::debug!(?outcome, "document tab dropped");
        }
    }

    /// Puts a dragged tab back where it was (Esc during the drag).
    fn cancel_drag(&mut self, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            context.notify();
        }
    }

    /// Returns the tabs in the order the strip shows them: tab order, with a dragged tab where it has changed places to (DOCWELL-025).
    fn measure_tabs(&mut self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Vec<DocumentTab> {
        let well = self.documents.read(context);
        let active_path = well.active().map(DocumentEntry::path);
        self.measurer.begin_frame(theme, context);
        let mut tabs: Vec<DocumentTab> = well
            .tabs()
            .map(|OpenTab { entry, is_pinned, is_preview, color, .. }| {
                let path = entry.path();
                let state = TabState { is_active: active_path == Some(path), is_pinned, is_preview, color };
                let measure = self.measurer.measure(path, entry.drawn_label(context), state.is_active, theme, window);
                DocumentTab::new(path.to_path_buf(), entry.drawn_title(context), entry.tooltip(context), measure, state)
            })
            .collect();
        self.measurer.end_frame(tabs.len(), |path| well.find(path).is_some());
        if let Some(drag) = &self.drag
            && let Some(target) = drag.target()
            && let Some(current) = tabs.iter().position(|tab| tab.path() == drag.path().as_path())
        {
            let dragged = tabs.remove(current);
            tabs.insert(target.min(tabs.len()), dragged);
        }
        tabs
    }

    /// Tells the well how the strip laid the tabs out, so automation sees it, and brings a hidden active tab into the
    /// strip (DOCWELL-036). Nothing is told while a tab is dragged or before the strip's width is known.
    fn report_layout(&self, tabs: &[DocumentTab], layout: &TabStripLayout, window: &Window, context: &mut Context<'_, Self>) {
        if self.drag.is_some() || self.row_width.get().is_none() {
            return;
        }
        let paths_at = |indexes: &[usize]| indexes.iter().filter_map(|index| tabs.get(*index)).map(DocumentTab::path).collect::<Vec<_>>();
        let hidden_active = layout.hidden.iter().filter_map(|index| tabs.get(*index)).find(|tab| tab.state().is_active).map(|tab| tab.path().to_path_buf());
        let well = self.documents.read(context);
        let is_known = |indexes: &[usize], known: &[PathBuf]| paths_at(indexes).into_iter().eq(known.iter().map(PathBuf::as_path));
        let are_rows_known = layout.rows.len() == well.drawn_rows().len() && layout.rows.iter().zip(well.drawn_rows()).all(|(row, known)| is_known(row, known));
        if are_rows_known && is_known(&layout.hidden, well.hidden()) && hidden_active.is_none() {
            return;
        }
        let paths = |indexes: &[usize]| paths_at(indexes).into_iter().map(Path::to_path_buf).collect::<Vec<_>>();
        let rows: Vec<Vec<PathBuf>> = layout.rows.iter().map(|row| paths(row)).collect();
        let hidden = paths(&layout.hidden);
        let documents = self.documents.clone();
        window.defer(context, move |_, app| {
            documents.update(app, |deferred_well, well_context| {
                deferred_well.set_drawn_tabs(rows, hidden, well_context);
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
        let is_tool_window_in_use = ToolWindowInUse::current(context).is_some();
        let row_count = layout.rows.len().max(1);
        let mut end_buttons = end_buttons;
        (0..row_count)
            .map(|row_index| {
                let is_last = row_index + 1 == row_count;
                let height = if is_last { strip_height } else { strip_height - metrics.document_tab_row_gap.get() };
                let place = TabPlace { height, on_press: &on_press, on_menu: &on_menu, drawn: &self.tab_bounds, is_tool_window_in_use };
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
    /// the gear.
    fn render_end_buttons(&self, is_tab_list_open: bool, are_tabs_hidden: bool, theme: &Theme, window: &Window) -> AnyElement {
        let metrics = &theme.metrics;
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
            .on_click(|_, _, app| run_command(TAB_LIST, &CommandArguments::default(), app));
        let options = div()
            .id("document-tab-well-options")
            .debug_selector(|| "document-tab-well-options".to_owned())
            .flex()
            .flex_none()
            .items_center()
            .child(icon("gear", window))
            .tooltip(TooltipView::builder("Tab Well Options"))
            .on_click(|_, _, app| run_command(TAB_WELL_OPTIONS, &CommandArguments::default(), app));
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .pr(px(1.0))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(tab_list)
            .child(options)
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
            move |_: &MouseUpEvent, _, app| {
                if released_view.update(app, Self::drag_ended).is_err() {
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
        let hint = self.documents.read(context).is_overflow_hint_shown().then(|| self.render_overflow_hint(strip_height, window, context));
        div()
            .id("document-tab-strip")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .children(rows)
            .child(line.absolute().bottom_0().left_0().right_0())
            .child(width_recorder)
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
                if vertical != 0.0 && wanted != layout {
                    run_command(SET_TAB_LAYOUT, &CommandArguments::default().with("layout", wanted.name()), app);
                }
            })
            .into_any_element()
    }
}

/// Runs `command` with `arguments`, as a click in the tab strip does.
fn run_command(command: CommandId, arguments: &CommandArguments, app: &mut gpui::App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a tab strip button was used");
}

impl Render for DocumentWellView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let tabs = self.measure_tabs(&theme, window, context);
        let well = self.documents.read(context);
        let (layout_mode, is_tab_list_open) = (DocumentWell::tab_layout(context), well.is_tab_list_open());
        let active_view = well.active().map(|entry| entry.view().clone());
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
        self.tab_bounds.borrow_mut().clear();
        let line_color =
            tabs.iter().find(|tab| tab.state().is_active).map(|tab| tab.state().color.map_or(theme.colors.accent, |color| color.value(&theme.colors)));
        let end_buttons = (!tabs.is_empty()).then(|| self.render_end_buttons(is_tab_list_open, !layout.hidden.is_empty(), &theme, window));
        let rows = self.render_rows(&tabs, &layout, end_buttons, window, context);
        let strip = self.render_strip(rows, line_color, layout_mode, window, context);
        let listener = self.drag.is_some().then(|| Self::render_drag_listener(context));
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
            .children(listener)
            .children(popup)
            .children(tab_menu)
    }
}
