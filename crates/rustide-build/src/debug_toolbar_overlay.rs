//! The overlay that draws the lists under the debug toolbar's boxes and buttons, and handles their pointer and keys (BUILDCONFIG-004 to BUILDCONFIG-006,
//! STARTBAR-011, STARTBAR-012, STARTBAR-021, STARTBAR-031).

use std::{ops::Range, ptr, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, FocusHandle, Focusable, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    anchored, deferred, div, point, px, transparent_black, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, GroupPlace, ListScrollBar, MainWindowOverlay, MenuChoice, MenuGeometry, MenuPopup, MenuPopupEvent, MenuRowShape,
    RegistrationError, Scrolled as _, icon, popup_backdrop, popup_panel, refresh_main_window_overlays, register_main_window_overlay, text_width, to_color,
    to_pixels,
};

use crate::{
    configuration_service::{ActiveToolbarList, ConfigurationService, ToolbarListKind, ToolbarListRow},
    debug_commands::{CLOSE_CONFIGURATION_LIST, CLOSE_LINKED_BROWSERS_LIST, CLOSE_PLATFORM_LIST, CLOSE_START_LIST, CLOSE_STARTUP_ITEM_LIST},
    session_boxes::{CLOSE_FRAME_LIST, CLOSE_PROCESS_LIST, CLOSE_THREAD_LIST},
};

/// The overlay's identifier among the main window's overlays.
const OVERLAY_ID: &str = "build.debug-toolbar-lists";
/// Where the overlay stands among the main window's overlays.
const OVERLAY_PLACE: GroupPlace = GroupPlace::new(300);
/// The inset of a highlighted row in a menu-style list (MENUBAR-008).
const MENU_HIGHLIGHT_INSET: f32 = 3.0;
/// The opacity of a disabled menu row's icon.
const DISABLED_ICON_OPACITY: f32 = 0.25;
/// The icon of a checked menu row.
const CHECK_ICON: &str = "menu-check";

/// Registers the overlay that draws the lists under the debug toolbar's controls.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateOverlay`] when the overlay id is taken already.
pub(crate) fn register(app: &mut App, service: &Entity<ConfigurationService>) -> Result<(), RegistrationError> {
    let overlay = app.new(|context| DebugToolbarOverlay::new(service, context));
    let draw = Rc::new(move |_window: &mut Window, _overlay_app: &App| -> Option<AnyElement> { Some(overlay.clone().into_any_element()) });
    register_main_window_overlay(app, MainWindowOverlay { id: OVERLAY_ID, place: OVERLAY_PLACE, draw })
}

/// An open list of choices, that of the startup item, of the box Process or of the box Stack Frame, which scrolls when it is long and draws only the rows in
/// view (STARTBAR-012, DEBUGRUN-011).
struct ChoiceList {
    /// Which list it is.
    kind: ToolbarListKind,
    /// The list.
    popup: Entity<MenuPopup>,
    /// The focus that the list took when it opened.
    focus: Option<FocusHandle>,
    /// What held the focus before the list opened.
    previous_focus: Option<FocusHandle>,
    /// Closes the list in the service when the list was dismissed.
    _subscription: Subscription,
}

/// The overlay view that draws the open toolbar list.
pub(crate) struct DebugToolbarOverlay {
    /// The configuration service whose list is drawn.
    service: Entity<ConfigurationService>,
    /// The focus the list holds while open.
    focus_handle: FocusHandle,
    /// What held the focus before the list opened.
    previous_focus: Option<FocusHandle>,
    /// Whether the overlay holds the focus.
    has_focus: bool,
    /// The highlighted row, by index into the list's rows.
    highlight: Option<usize>,
    /// The letters typed in a plain list, for choosing a name (BUILDCONFIG-006).
    typed: String,
    /// The kind of list drawn last, so that a new list starts afresh.
    last_kind: Option<ToolbarListKind>,
    /// The scroll position of a plain list.
    scroll: UniformListScrollHandle,
    /// The scroll bar of a plain list.
    scroll_bar: ListScrollBar,
    /// The open list of choices.
    choice_list: Option<ChoiceList>,
    /// The subscription to the service.
    _subscription: Subscription,
}

impl DebugToolbarOverlay {
    /// Creates the overlay over `service`.
    fn new(service: &Entity<ConfigurationService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let subscription = context.observe(service, |_, _, context| context.notify());
        Self {
            service: service.clone(),
            focus_handle,
            previous_focus: None,
            has_focus: false,
            highlight: None,
            typed: String::new(),
            last_kind: None,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            choice_list: None,
            _subscription: subscription,
        }
    }

    /// Returns the command that closes the open list without a choice.
    fn close_command(kind: ToolbarListKind) -> rustide_commands::CommandId {
        match kind {
            ToolbarListKind::Configuration => CLOSE_CONFIGURATION_LIST,
            ToolbarListKind::Platform => CLOSE_PLATFORM_LIST,
            ToolbarListKind::StartupItem => CLOSE_STARTUP_ITEM_LIST,
            ToolbarListKind::Start => CLOSE_START_LIST,
            ToolbarListKind::LinkedBrowsers => CLOSE_LINKED_BROWSERS_LIST,
            ToolbarListKind::Process => CLOSE_PROCESS_LIST,
            ToolbarListKind::Thread => CLOSE_THREAD_LIST,
            ToolbarListKind::Frame => CLOSE_FRAME_LIST,
        }
    }

    /// Runs `command` with `arguments`, as choosing a row does.
    fn run(command: rustide_commands::CommandId, arguments: &CommandArguments, app: &mut App) {
        let outcome = CommandDispatcher::run(command, arguments, app);
        tracing::debug!(%command, ?outcome, "debug toolbar list row");
    }

    /// Closes the list without a choice.
    fn close(kind: ToolbarListKind, app: &mut App) {
        Self::run(Self::close_command(kind), &CommandArguments::default(), app);
    }

    /// Chooses the row `index`: closes the list and runs its command (BUILDCONFIG-005).
    fn choose(kind: ToolbarListKind, rows: &[ToolbarListRow], index: usize, app: &mut App) {
        if let Some(row) = rows.get(index).filter(|row| !row.is_separator && row.is_enabled) {
            Self::run(row.command, &row.arguments, app);
        }
        Self::close(kind, app);
    }

    /// Chooses the row `index` of the open list, reading its rows from the service.
    fn choose_at(&mut self, kind: ToolbarListKind, index: usize, context: &mut Context<'_, Self>) {
        let Some(list) = self.service.read(context).active_toolbar_list(context) else { return };
        Self::choose(kind, &list.rows, index, context);
    }

    /// Handles a key while the list is open (BUILDCONFIG-006).
    fn press_key(&mut self, event: &KeyDownEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        let Some(list) = self.service.read(context).active_toolbar_list(context) else { return };
        match key {
            "escape" => {
                Self::close(list.kind, context);
                context.stop_propagation();
            }
            "enter" => {
                if let Some(index) = self.highlight {
                    Self::choose(list.kind, &list.rows, index, context);
                } else {
                    Self::close(list.kind, context);
                }
                context.stop_propagation();
            }
            "up" | "down" => {
                let count = list.rows.len();
                let current = self.highlight.unwrap_or_else(|| list.initial_row.unwrap_or(0));
                let next = Self::next_row(&list.rows, current, key == "down", count);
                if let Some(next) = next {
                    self.highlight = Some(next);
                    context.notify();
                }
                context.stop_propagation();
            }
            _ if list.kind == ToolbarListKind::Configuration || list.kind == ToolbarListKind::Platform => {
                if let Some(character) = typed_character(event) {
                    self.typed.push(character.to_ascii_lowercase());
                    if let Some(index) = Self::row_starting_with(&list.rows, &self.typed, self.highlight.unwrap_or(0)) {
                        self.highlight = Some(index);
                        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                        context.notify();
                    }
                    context.stop_propagation();
                }
            }
            _ => {}
        }
    }

    /// Returns the next row from `current` in the direction `is_down`, skipping separators and disabled rows.
    fn next_row(rows: &[ToolbarListRow], current: usize, is_down: bool, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let step = |index: usize| -> usize { if is_down { (index + 1).min(count.saturating_sub(1)) } else { index.saturating_sub(1) } };
        let mut index = step(current);
        for _ in 0..count {
            let row = rows.get(index)?;
            if !row.is_separator {
                return Some(index);
            }
            let next = step(index);
            if next == index {
                return None;
            }
            index = next;
        }
        None
    }

    /// Returns the first row after `from` whose label starts with `typed`, ignoring case, for a configuration or platform name.
    fn row_starting_with(rows: &[ToolbarListRow], typed: &str, from: usize) -> Option<usize> {
        let count = rows.len();
        (1..=count)
            .filter_map(|offset| rows.get((from.saturating_add(offset)).rem_euclid(count.max(1))))
            .find(|row| !row.is_separator && row.is_enabled && row.label.to_lowercase().starts_with(typed))
            .and_then(|row| rows.iter().position(|candidate| ptr::eq(candidate, row)))
    }

    /// Returns the list of choices `kind`, which this opens under its control when it is not open yet (STARTBAR-011). Its rows are read when it opens. Choosing
    /// a row runs the row's command; dismissing the list closes it in the service.
    fn render_choice_list(&mut self, kind: ToolbarListKind, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        if self.choice_list.is_none() {
            let Some(list) = self.service.read(context).active_toolbar_list(context) else { return div().into_any_element() };
            let origin = list.anchor.map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
            // The separator between the profiles and the projects is a line above the first project.
            let line_above = list.rows.iter().position(|row| row.is_separator);
            let choices: Vec<MenuChoice> = list
                .rows
                .into_iter()
                .filter(|row| !row.is_separator)
                .map(|row| MenuChoice { label: row.label, is_checked: row.is_checked, command: row.command, arguments: row.arguments })
                .collect();
            let previous_focus = window.focused(context);
            let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).with_line_above(line_above));
            let subscription = context.subscribe(&popup, move |_, _, event: &MenuPopupEvent, subscriber_context| match event {
                MenuPopupEvent::Dismissed => Self::close(kind, subscriber_context),
            });
            self.choice_list = Some(ChoiceList { kind, popup, focus: window.focused(context), previous_focus, _subscription: subscription });
        }
        self.choice_list.as_ref().map_or_else(|| div().into_any_element(), |list| div().child(list.popup.clone()).into_any_element())
    }

    /// Lets go of the list of choices when the service closed it. A list that was dismissed has given the focus back by itself; one that a command
    /// closed still holds it, and gives it back here.
    fn close_choice_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(list) = self.choice_list.take() else { return };
        if list.focus.is_some_and(|focus| focus.is_focused(window))
            && let Some(previous_focus) = list.previous_focus
        {
            window.focus(&previous_focus, context);
        }
    }

    /// Forgets the list that the overlay drew itself, and gives the focus back that the overlay held for it.
    fn leave_drawn_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.has_focus {
            if let Some(previous) = self.previous_focus.take() {
                window.focus(&previous, context);
            }
            self.has_focus = false;
        }
        self.last_kind = None;
        self.highlight = None;
        self.typed.clear();
    }

    /// Returns the rendered list at the list's place, with its backdrop.
    fn render_list(&mut self, list: &ActiveToolbarList, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> AnyElement {
        let place = list.anchor.map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
        let is_plain = matches!(list.kind, ToolbarListKind::Configuration | ToolbarListKind::Platform | ToolbarListKind::Thread);
        let panel = if is_plain { self.render_plain(list, theme, window, context) } else { self.render_menu(list, theme, window, context) };
        let kind = list.kind;
        let backdrop = popup_backdrop(window, move |_, _, app| {
            Self::run(Self::close_command(kind), &CommandArguments::default(), app);
        });
        let root = div()
            .id("debug-toolbar-list")
            .track_focus(&self.focus_handle)
            .on_key_down(context.listener(Self::press_key))
            .child(backdrop)
            .child(deferred(anchored().position(place).child(panel)).with_priority(2));
        root.into_any_element()
    }

    /// Renders a plain list: that of the configurations or the platforms, which is as wide as its longest row (BUILDCONFIG-004), or that of the threads, which
    /// is as wide as its box (DEBUGRUN-168).
    #[expect(clippy::too_many_lines, reason = "the list is one layout of its sizes, rows and scroll bar")]
    fn render_plain(&mut self, list: &ActiveToolbarList, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let row_height = metrics.toolbar_list_row_height.get();
        let inset = metrics.toolbar_list_text_inset.get();
        let trailing = metrics.toolbar_list_trailing_space.get();
        let longest = list.rows.iter().map(|row| f32::from(text_width(window, theme, &row.label))).fold(0.0_f32, f32::max);
        let chrome = 2.0;
        let width_by_rows = (longest + inset + trailing).max(60.0 - chrome);
        let room = (f32::from(window.viewport_size().height - list.anchor.map_or(px(0.0), |bounds| bounds.bottom())) - metrics.menu_shadow.get())
            .max(row_height + chrome);
        let height = ((row_height * f32::from(u16::try_from(list.rows.len()).unwrap_or(u16::MAX))) + chrome).min(room);
        let (rows, row_theme) = (list.rows.clone(), theme.clone());
        let list_kind = list.kind;
        let base = self.scroll.0.borrow().base_handle.clone();
        let has_scroll_bar = self.scroll_bar.is_needed(&base);
        let bar_width = if has_scroll_bar { ListScrollBar::WIDTH } else { 0.0 };
        let box_width = list.anchor.filter(|_| list.kind == ToolbarListKind::Thread).map(|bounds| f32::from(bounds.size.width));
        let width = box_width.map_or(width_by_rows, |width| width - chrome - bar_width);
        let panel_width = width + chrome + bar_width;
        let items = uniform_list(
            "debug-toolbar-plain-rows",
            rows.len(),
            context.processor(move |this, range: Range<usize>, _window, ctx| {
                range
                    .filter_map(|index| {
                        let row = rows.get(index)?;
                        let element = render_plain_row(index, row, this.highlight == Some(index), inset, width, &row_theme);
                        Some(
                            element
                                .on_click(ctx.listener(move |overlay, _: &gpui::ClickEvent, _, click_context| {
                                    overlay.choose_at(list_kind, index, click_context);
                                    click_context.stop_propagation();
                                }))
                                .on_hover(ctx.listener(move |overlay, hovered: &bool, _, hover_context| {
                                    if *hovered && overlay.highlight != Some(index) {
                                        overlay.highlight = Some(index);
                                        hover_context.notify();
                                    }
                                }))
                                .into_any_element(),
                        )
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .w(px(width))
        .h(px(height - chrome));
        let mut panel = popup_panel(theme)
            .id("debug-toolbar-plain-panel")
            .debug_selector(|| "debug-toolbar-plain-panel".to_owned())
            .relative()
            .w(px(panel_width))
            .h(px(height))
            .pt(px(1.0))
            .text_color(to_color(theme.colors.text_primary))
            .child(items);
        if has_scroll_bar {
            panel = panel.child(self.scroll_bar.render(
                &base.with_rows_of(px(row_height)),
                "debug-toolbar-list-scroll",
                |overlay: &mut Self| &mut overlay.scroll_bar,
                theme,
                context,
            ));
        }
        panel.child(self.scroll_bar.keep_in_step(&base, has_scroll_bar, context)).into_any_element()
    }

    /// Renders a menu-style list: Start's list and the linked browsers list (STARTBAR-021, STARTBAR-031).
    fn render_menu(&mut self, list: &ActiveToolbarList, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let shapes: Vec<MenuRowShape> = list.rows.iter().map(|row| if row.is_separator { MenuRowShape::Separator } else { MenuRowShape::Item }).collect();
        let longest_label =
            list.rows.iter().filter(|row| !row.is_separator).map(|row| f32::from(text_width(window, theme, &row.label))).fold(0.0_f32, f32::max);
        let longest_shortcut =
            list.rows.iter().filter_map(|row| row.shortcut.as_ref()).map(|shortcut| f32::from(text_width(window, theme, shortcut))).fold(0.0_f32, f32::max);
        let geometry = MenuGeometry::new(&shapes, longest_label, longest_shortcut, metrics);
        let mut panel = popup_panel(theme).id("debug-toolbar-menu-list").relative().w(px(geometry.width)).h(px(geometry.height));
        let highlight = self.highlight;
        for (index, (row, top)) in list.rows.iter().zip(geometry.row_tops.iter().copied()).enumerate() {
            if row.is_separator {
                let line_left = geometry.label_left - 4.0 - 1.0;
                panel = panel.child(
                    div()
                        .absolute()
                        .top(px(top - 1.0 + (metrics.menu_separator_height.get() / 2.0).floor()))
                        .left(px(line_left))
                        .w(px(geometry.width - 1.0 - line_left - 4.0 - 1.0))
                        .h(px(1.0))
                        .bg(to_color(theme.colors.separator)),
                );
                continue;
            }
            let kind = list.kind;
            let element = render_menu_row(index, row, top, highlight == Some(index), &geometry, theme, window);
            panel = panel.child(
                element
                    .on_click(context.listener(move |this, _: &gpui::ClickEvent, _, click_context| {
                        this.choose_at(kind, index, click_context);
                        click_context.stop_propagation();
                    }))
                    .on_hover(context.listener(move |this, hovered: &bool, _, hover_context| {
                        if *hovered && this.highlight != Some(index) {
                            this.highlight = Some(index);
                            hover_context.notify();
                        }
                    })),
            );
        }
        panel.into_any_element()
    }
}

/// Returns the character that `event` types, when it is a printable key without control or alt.
fn typed_character(event: &KeyDownEvent) -> Option<char> {
    let modifiers = event.keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    let mut characters = event.keystroke.key.chars();
    let character = characters.next()?;
    (characters.next().is_none() && character.is_alphanumeric()).then(|| character.to_ascii_lowercase())
}

/// Renders one row of a plain list.
fn render_plain_row(index: usize, row: &ToolbarListRow, is_highlighted: bool, inset: f32, width: f32, theme: &Theme) -> gpui::Stateful<Div> {
    let colors = &theme.colors;
    let (fill, border, text): (Hsla, Hsla, Hsla) = if is_highlighted {
        (to_color(colors.highlight_fill), to_color(colors.highlight_border), to_color(colors.text_primary))
    } else {
        (transparent_black(), transparent_black(), to_color(colors.text_primary))
    };
    div()
        .id(ElementId::NamedInteger("debug-list-row".into(), u64::try_from(index).unwrap_or(u64::MAX)))
        .debug_selector(move || format!("debug-list-row-{index}"))
        .relative()
        .w(px(width))
        .h(px(theme.metrics.toolbar_list_row_height.get()))
        .child(div().absolute().top(px(0.0)).left(px(2.0)).right(px(2.0)).bottom(px(0.0)).border_1().border_color(border).bg(fill).flex().items_center())
        .child(
            div()
                .absolute()
                .left(px(inset))
                .right(px(4.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(text)
                .child(row.label.clone()),
        )
}

/// Renders one row of a menu-style list.
#[expect(clippy::too_many_arguments, reason = "drawing one row needs its index, its row, its place, whether it is highlighted, the geometry, theme and window")]
fn render_menu_row(
    index: usize,
    row: &ToolbarListRow,
    top: f32,
    is_highlighted: bool,
    geometry: &MenuGeometry,
    theme: &Theme,
    window: &Window,
) -> gpui::Stateful<Div> {
    let colors = &theme.colors;
    let inner_left = MENU_HIGHLIGHT_INSET - 1.0;
    let inner_width = geometry.width - 2.0 * MENU_HIGHLIGHT_INSET;
    let text_color = match (row.is_implemented, row.is_enabled) {
        (false, _) => colors.not_implemented_text,
        (true, true) => colors.text_secondary,
        (true, false) => colors.text_disabled,
    };
    let mut element = div()
        .id(ElementId::NamedInteger("debug-menu-row".into(), u64::try_from(index).unwrap_or(u64::MAX)))
        .debug_selector(move || format!("debug-menu-row-{index}"))
        .absolute()
        .top(px(top - 1.0))
        .left(px(inner_left))
        .w(px(inner_width))
        .h(px(theme.metrics.menu_row_height.get()))
        .border_1()
        .border_color(transparent_black())
        .text_color(to_color(text_color));
    let top_text = px(2.0);
    let text_at = |left: f32, text: SharedString| div().absolute().left(px(left - inner_left - 2.0)).top(top_text).whitespace_nowrap().child(text);
    let icon_name = if row.is_checked { Some(CHECK_ICON) } else { row.icon };
    if let Some(name) = icon_name {
        let mut glyph = icon(name, window);
        if !row.is_enabled {
            glyph = glyph.opacity(DISABLED_ICON_OPACITY);
        }
        let mut square = div().absolute().left(px(7.0 - inner_left - 1.0 - 1.0)).top(top_text).size(to_pixels(theme.metrics.icon_size)).child(glyph);
        if !row.is_implemented {
            square = square.child(div().absolute().inset_0().bg(to_color(colors.not_implemented_icon_wash)));
        }
        element = element.child(square);
    }
    element = element.child(text_at(geometry.label_left, row.label.clone()));
    if let Some(shortcut) = &row.shortcut {
        element = element.child(text_at(geometry.shortcut_left, shortcut.clone()));
    }
    if row.has_submenu_arrow {
        let arrow = if row.is_implemented {
            div().child(icon("submenu-arrow", window))
        } else {
            let wash = div().absolute().inset_0().bg(to_color(colors.not_implemented_icon_wash));
            div().relative().child(icon("submenu-arrow", window)).child(wash)
        };
        let mut square = div().absolute().right(px((11.0 - 8.0) - MENU_HIGHLIGHT_INSET)).top(top_text).size(to_pixels(theme.metrics.icon_size));
        if !row.is_enabled {
            square = square.opacity(DISABLED_ICON_OPACITY);
        }
        element = element.child(square.child(arrow));
    }
    if is_highlighted {
        element = element.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border)).text_color(to_color(if row.is_implemented {
            colors.text_primary
        } else {
            colors.not_implemented_text
        }));
    }
    element
}

impl Focusable for DebugToolbarOverlay {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DebugToolbarOverlay {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let open = self.service.read(context).open_list;
        if let Some(kind @ (ToolbarListKind::StartupItem | ToolbarListKind::Process | ToolbarListKind::Frame)) = open {
            self.leave_drawn_list(window, context);
            if self.choice_list.as_ref().is_some_and(|list| list.kind != kind) {
                self.close_choice_list(window, context);
            }
            return self.render_choice_list(kind, window, context);
        }
        self.close_choice_list(window, context);
        let list = self.service.read(context).active_toolbar_list(context);
        let Some(list) = list else {
            self.leave_drawn_list(window, context);
            return div().into_any_element();
        };
        if self.last_kind != Some(list.kind) {
            self.last_kind = Some(list.kind);
            self.highlight = list.initial_row;
            self.typed.clear();
            self.scroll = UniformListScrollHandle::new();
        }
        if !self.has_focus {
            self.previous_focus = window.focused(context);
            window.focus(&self.focus_handle, context);
            self.has_focus = true;
        }
        let should_scroll = self.highlight;
        if let Some(index) = should_scroll {
            self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        let body = self.render_list(&list, &theme, window, context);
        let overlay = div().id("debug-toolbar-list-root").track_focus(&self.focus_handle).on_key_down(context.listener(Self::press_key)).child(body);
        overlay.into_any_element()
    }
}

/// Refreshes the main window so that it draws the debug toolbar and its lists anew.
pub(crate) fn refresh(app: &mut App) {
    refresh_main_window_overlays(app);
}
