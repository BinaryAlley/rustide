//! The [`StatusBarItem`] type.

use std::{cell::Cell, fmt, rc::Rc};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Div, ElementId, Global, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    Point, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, px, relative,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, TooltipMemory, icon, menu_rows_state,
    moving_line::{RETURNING_ROUND, returning_left},
    text_measure::text_width,
    to_color,
    toolbar::DISABLED_ICON_OPACITY,
    triangle::triangle,
};

/// The menu a status bar item asked to open above the bar, for the main window to show (GITBAR-012).
#[derive(Debug, Clone)]
pub(crate) struct StatusBarMenuRequestData {
    /// The rows of the menu.
    pub(crate) items: Vec<MenuItem>,
    /// Where the menu's bottom left corner goes: the upper left corner of the item.
    pub(crate) origin: Point<Pixels>,
}

/// What the status bar asks the main window to open, if anything.
#[derive(Debug, Default)]
pub(crate) struct StatusBarMenuRequest {
    /// The menu to open.
    pub(crate) request: Option<StatusBarMenuRequestData>,
}

impl StatusBarMenuRequest {
    /// Takes the menu that the status bar asked to open, if there is one.
    pub(crate) fn take(app: &mut App) -> Option<StatusBarMenuRequestData> {
        app.default_global::<Self>().request.take()
    }
}

impl Global for StatusBarMenuRequest {}

/// Words the rows of the menu of an item.
type MenuRowsReader = Rc<dyn Fn(&App) -> Vec<MenuItem>>;

/// The steps in which a progress bar fills.
const PROGRESS_STEPS: u16 = 10_000;

/// Words the tooltip of an item.
type TooltipReader = Rc<dyn Fn(&App) -> SharedString>;

/// Says whether a status bar item keeps its fill while something it opened is open.
type FillWhileReader = Rc<dyn Fn(&App) -> bool>;

/// An item of the status bar: a text, an icon or a progress bar, and what a click on it does.
///
/// A feature makes its items anew each time its [`StatusBarGroup`](crate::StatusBarGroup) is asked, and gives each only what it has:
///
/// - What it shows: [`new`](Self::new), [`from_icon`](Self::from_icon), [`from_progress`](Self::from_progress) or
///   [`from_endless_progress`](Self::from_endless_progress).
/// - A name of its own, which stays while the item changes: [`with_id`](Self::with_id). Without one it is known by its command, otherwise by its position, so
///   an item that has a tooltip or that agents look for should have one.
/// - What a click does: [`with_command`](Self::with_command). The item then gets a fill under the pointer, and is dimmed and does not react to it while the
///   command is disabled. While the command is not implemented, the text and the triangle are red, or the icon of an item without a text (NOTDONE-004); a
///   progress bar has nothing to mark, so it gets no command. An item without a command only shows something.
/// - What it says when the pointer rests on it, also while its command is disabled: [`with_tooltip`](Self::with_tooltip).
/// - How long it stays when the window gets narrower: [`with_priority`](Self::with_priority) or [`always_shown`](Self::always_shown).
#[derive(Clone)]
pub struct StatusBarItem {
    /// The item's identifier, if it has one.
    id: Option<&'static str>,
    /// The icon's name, if the item has one.
    icon: Option<&'static str>,
    /// What stands after the icon, if anything does.
    value: Option<ItemValue>,
    /// Whether a triangle at the end says that the item opens something.
    has_triangle: bool,
    /// Whether the icon has a dot in the warning color.
    has_warning_dot: bool,
    /// What words the tooltip, if the item has one.
    tooltip: Option<TooltipReader>,
    /// What says whether the item keeps its fill while what a click opens is open, if it can.
    fill_while: Option<FillWhileReader>,
    /// The command a click runs, if the item has one.
    command: Option<CommandId>,
    /// How long the item stays where room is short; `None` when it always shows.
    priority: Option<u32>,
    /// The rows of the menu that a click opens above the bar, if it opens one (GITBAR-012).
    menu: Option<MenuRowsReader>,
    /// Where the item was drawn in the last frame, for the menu that opens above it.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl StatusBarItem {
    /// Creates an item that shows `text`, which is one line.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self::with_value(Some(ItemValue::Text(text.into())))
    }

    /// Creates an item that shows only the icon `icon`.
    pub fn from_icon(icon: &'static str) -> Self {
        Self::with_value(None).with_icon(icon)
    }

    /// Creates an item that shows a progress bar, filled by the share that `completed` is of `total` (BUILD-054). It is empty when `total` is 0, and full when
    /// `completed` is more than `total`.
    pub fn from_progress(completed: usize, total: usize) -> Self {
        Self::with_value(Some(ItemValue::Progress { completed, total }))
    }

    /// Creates an item that shows a progress bar for something whose end is not known (RESTORE-010): a part of the bar is filled, and that part moves to the
    /// right end and back again.
    pub fn from_endless_progress() -> Self {
        Self::with_value(Some(ItemValue::EndlessProgress))
    }

    /// Creates an item that shows `value`.
    fn with_value(value: Option<ItemValue>) -> Self {
        Self {
            id: None,
            icon: None,
            value,
            has_triangle: false,
            has_warning_dot: false,
            tooltip: None,
            fill_while: None,
            command: None,
            priority: Some(0),
            menu: None,
            bounds: Rc::new(Cell::new(None)),
        }
    }

    /// Returns the item with the identifier `id`, unique among the items of all features, such as `git.branch`.
    #[must_use]
    pub const fn with_id(mut self, id: &'static str) -> Self {
        self.id = Some(id);
        self
    }

    /// Returns the item with the icon `icon` before its text.
    #[must_use]
    pub const fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Returns the item with a small triangle at its end that points up, which says that a click opens something above the bar (GITBAR-002).
    #[must_use]
    pub const fn with_triangle(mut self) -> Self {
        self.has_triangle = true;
        self
    }

    /// Returns the item with a dot in the warning color on its icon (MCPOPTIONS-017).
    #[must_use]
    pub const fn with_warning_dot(mut self) -> Self {
        self.has_warning_dot = true;
        self
    }

    /// Returns the item with the tooltip that `tooltip` words, of one line or more (GITBAR-006).
    ///
    /// It is asked when the tooltip shows and when the state is read, but not when the status bar is drawn. It answers from what is in memory.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Fn(&App) -> SharedString + 'static) -> Self {
        self.tooltip = Some(Rc::new(tooltip));
        self
    }

    /// Returns the item running `command` when it is clicked.
    #[must_use]
    pub const fn with_command(mut self, command: CommandId) -> Self {
        self.command = Some(command);
        self
    }

    /// Returns the item filled with the hover fill while `is_active` says so, such as while the list that a click on it opens is open (GITBAR-007). It keeps
    /// that fill while the pointer is elsewhere. An item whose command is disabled or missing does not take the fill.
    #[must_use]
    pub fn with_fill_while(mut self, is_active: impl Fn(&App) -> bool + 'static) -> Self {
        self.fill_while = Some(Rc::new(is_active));
        self
    }

    /// Returns the item opening the menu that `rows` names above the bar when it is clicked (GITBAR-012). The item is implemented while one row of
    /// the menu is (NOTDONE-002, NOTDONE-006).
    #[must_use]
    pub fn with_menu(mut self, rows: impl Fn(&App) -> Vec<MenuItem> + 'static) -> Self {
        self.menu = Some(Rc::new(rows));
        self
    }

    /// Returns whether the item is implemented: a menu item while one row of its menu is, any other while its command is (NOTDONE-004, NOTDONE-006).
    fn is_implemented(&self, app: &App) -> bool {
        match &self.menu {
            Some(rows) => CommandDispatcher::is_menu_implemented(app, &rows(app)),
            None => self.command.is_none_or(|command| CommandDispatcher::is_implemented(app, command)),
        }
    }

    /// Returns whether a click on the item does something.
    fn is_enabled(&self, app: &App) -> bool {
        match &self.menu {
            Some(_) => self.is_implemented(app),
            None => self.command.is_none_or(|command| CommandDispatcher::is_enabled(app, command)),
        }
    }

    /// Returns the item with the priority `priority` instead of 0.
    ///
    /// Where room is short, the item with the lowest priority is left out first, at whichever end of the bar it stands, and of two with the same priority the
    /// one further left. Features do not know each other, so they choose from these ranges:
    ///
    /// - 1 to 99 for what informs all the time, such as where the solution stands in Git;
    /// - 100 and more for what belongs to something that runs right now, such as the progress of a build, and more still for what stops it (BUILD-054).
    #[must_use]
    pub const fn with_priority(mut self, priority: u32) -> Self {
        self.priority = Some(priority);
        self
    }

    /// Returns the item as one that is never left out, instead of one with a priority. It is meant for a single icon that the user must not miss, such as the
    /// one that says that agents can work in Rustide (MCPOPTIONS-016).
    #[must_use]
    pub const fn always_shown(mut self) -> Self {
        self.priority = None;
        self
    }

    /// Returns the priority of the item, or `None` when it always shows.
    pub(crate) const fn priority(&self) -> Option<u32> {
        self.priority
    }

    /// Returns what tells the item apart from the others of the status bar: its identifier, otherwise its command, otherwise its `index` among them.
    pub(crate) fn key(&self, index: usize) -> SharedString {
        self.id.or_else(|| self.command.map(CommandId::as_str)).map_or_else(|| index.to_string().into(), SharedString::from)
    }

    /// Returns how wide [`render`](Self::render) draws the item.
    pub(crate) fn width(&self, theme: &Theme, window: &Window) -> Pixels {
        let metrics = &theme.metrics;
        let icon_width = self.icon.map_or(0.0, |_| metrics.icon_size.get());
        let value_width = self.value.as_ref().map_or(0.0, |value| match value {
            // gpui rounds the width of a text up.
            ItemValue::Text(text) => self.gap_before_value(theme) + f32::from(text_width(window, theme, text)).ceil(),
            ItemValue::Progress { .. } | ItemValue::EndlessProgress => self.gap_before_value(theme) + metrics.status_bar_progress_width.get(),
        });
        let triangle_width = if self.has_triangle { metrics.status_bar_triangle_gap.get() + metrics.status_bar_triangle_width.get() } else { 0.0 };
        px(2.0 * metrics.status_bar_item_padding.get() + icon_width + value_width + triangle_width)
    }

    /// Returns the item as state: the `side` of the status bar it stands at, whether it `is_left_out` for lack of room, and what it has of the rest, its
    /// command with whether it is implemented and enabled (NOTDONE-006).
    pub(crate) fn state(&self, side: &str, is_left_out: bool, app: &App) -> Value {
        let (text, progress) = match &self.value {
            Some(ItemValue::Text(text)) => (Some(text.as_ref()), None),
            Some(ItemValue::Progress { completed, total }) => (None, Some(json!({ "completed": completed, "total": total }))),
            Some(ItemValue::EndlessProgress) => (None, Some(json!({ "completed": null, "total": null }))),
            None => (None, None),
        };
        let is_actionable = self.command.is_some() || self.menu.is_some();
        present_fields(json!({
            "id": self.id,
            "side": side,
            "text": text,
            "tooltip": self.tooltip.as_ref().map(|tooltip| tooltip(app).to_string()),
            "command": self.command.map(CommandId::as_str),
            "isImplemented": is_actionable.then(|| self.is_implemented(app)),
            "isEnabled": is_actionable.then(|| self.is_enabled(app)),
            "menu": self.menu.as_ref().map(|rows| menu_rows_state(&rows(app), app)),
            "progress": progress,
            "hasWarningDot": self.has_warning_dot.then_some(true),
            "isLeftOut": is_left_out.then_some(true),
        }))
    }

    /// Returns the item as it is drawn, known by `key`.
    pub(crate) fn render(&self, key: &SharedString, theme: &Theme, window: &mut Window, app: &mut App) -> AnyElement {
        let is_implemented = self.is_implemented(app);
        let is_enabled = self.is_enabled(app);
        let text_color = to_color(if is_implemented { theme.colors.status_bar_text } else { theme.colors.not_implemented_text });
        let mut item = div()
            .id(ElementId::Name(format!("{key}-status-bar-item").into()))
            .debug_selector(|| format!("{key}-status-bar-item"))
            // Without this, a press would move the focus to the main window (FILECMD-005).
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .h_full()
            .px(px(theme.metrics.status_bar_item_padding.get()))
            .whitespace_nowrap()
            .text_color(text_color)
            .opacity(if is_implemented && !is_enabled { DISABLED_ICON_OPACITY } else { 1.0 })
            .children(self.icon.map(|name| self.render_icon(name, is_implemented, key, theme, window)))
            .children(self.value.as_ref().map(|value| value.render(key, theme).ml(px(self.gap_before_value(theme)))));
        if self.has_triangle {
            item = item.child(render_triangle(text_color, is_implemented, key, theme));
        }
        if (self.command.is_some() || self.menu.is_some()) && is_enabled {
            let hover_fill = to_color(theme.colors.status_bar_item_hover_fill);
            if self.fill_while.as_ref().is_some_and(|is_active| is_active(app)) {
                item = item.bg(hover_fill);
            } else {
                item = item.hover(move |style| style.bg(hover_fill));
            }
            if let Some(rows) = self.menu.clone() {
                let bounds = Rc::clone(&self.bounds);
                item = item.on_click(move |_, _, click_app| {
                    let items = rows(click_app);
                    let origin = bounds.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left(), bounds.top()));
                    click_app.default_global::<StatusBarMenuRequest>().request = Some(StatusBarMenuRequestData { items, origin });
                    click_app.refresh_windows();
                });
            } else if let Some(command) = self.command {
                item = item.on_click(move |_, _, click_app| run_clicked(command, click_app));
            }
        }
        let recorded = Rc::clone(&self.bounds);
        item = item.child(canvas(move |bounds, _, _| recorded.set(Some(bounds)), |_, (), _, _| {}).absolute().top_0().left_0().size_full());
        if let Some(text) = self.tooltip.clone() {
            item = TooltipMemory::attach(item, key, move |tooltip_app| text(tooltip_app), false, window, app);
        }
        item.into_any_element()
    }

    /// Returns the space between the icon and what stands after it.
    const fn gap_before_value(&self, theme: &Theme) -> f32 {
        if self.icon.is_some() { theme.metrics.status_bar_item_icon_gap.get() } else { 0.0 }
    }

    /// Returns the icon `name`, with the warning dot at its upper right corner when the item has one. When the item is not `is_implemented` and has no text to
    /// color, the wash covers the icon.
    fn render_icon(&self, name: &str, is_implemented: bool, key: &SharedString, theme: &Theme, window: &Window) -> Div {
        let mut glyph = div().debug_selector(|| format!("{key}-status-bar-icon")).relative().flex_none().child(icon(name, window));
        if self.has_warning_dot {
            let size = px(theme.metrics.status_bar_warning_dot_size.get());
            glyph = glyph.child(div().absolute().top_0().right_0().size(size).rounded_full().bg(to_color(theme.colors.status_bar_warning_dot)));
        }
        if is_implemented || self.value.is_some() { glyph } else { glyph.child(not_implemented_wash(theme)) }
    }
}

impl fmt::Debug for StatusBarItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StatusBarItem").field("id", &self.id).field("icon", &self.icon).field("value", &self.value).finish_non_exhaustive()
    }
}

/// What a status bar item shows after its icon.
#[derive(Debug, Clone)]
enum ItemValue {
    /// A text.
    Text(SharedString),
    /// A progress bar.
    Progress {
        /// How many are completed.
        completed: usize,
        /// How many there are.
        total: usize,
    },
    /// A progress bar of something whose end is not known.
    EndlessProgress,
}

impl ItemValue {
    /// Returns the value as it is drawn in the item known by `key`.
    fn render(&self, key: &SharedString, theme: &Theme) -> Div {
        match self {
            Self::Text(text) => div().child(text.clone()),
            Self::Progress { completed, total } => {
                let (colors, metrics) = (&theme.colors, &theme.metrics);
                let width = metrics.status_bar_progress_width.get();
                let filled_width = width * share(*completed, *total);
                let filled = (filled_width > 0.0).then(|| div().h_full().w(px(filled_width)).bg(to_color(colors.status_bar_progress_filled)));
                let rest = (filled_width < width).then(|| {
                    let border = to_color(colors.status_bar_progress_border);
                    div().h_full().flex_1().bg(to_color(colors.status_bar_progress_rest)).border_t_1().border_r_1().border_b_1().border_color(border)
                });
                div()
                    .debug_selector(|| format!("{key}-status-bar-progress"))
                    .flex()
                    .flex_row()
                    .w(px(width))
                    .h(px(metrics.status_bar_progress_height.get()))
                    .children(filled)
                    .children(rest)
            }
            Self::EndlessProgress => render_endless_progress(key, theme),
        }
    }
}

/// Returns the progress bar of the item known by `key` for something whose end is not known: as large as one whose end is known, with a filled part that moves
/// and is always wholly there.
fn render_endless_progress(key: &SharedString, theme: &Theme) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let part_share = metrics.search_progress_width_fraction;
    let rest = div().absolute().inset_0().bg(to_color(colors.status_bar_progress_rest)).border_1().border_color(to_color(colors.status_bar_progress_border));
    let part = div().absolute().top_0().h_full().w(relative(part_share)).bg(to_color(colors.status_bar_progress_filled)).with_animation(
        ElementId::Name(format!("{key}-status-bar-progress-part").into()),
        Animation::new(RETURNING_ROUND).repeat(),
        move |moving, progress| moving.left(relative(returning_left(progress, part_share))),
    );
    div()
        .debug_selector(|| format!("{key}-status-bar-progress"))
        .relative()
        .w(px(metrics.status_bar_progress_width.get()))
        .h(px(metrics.status_bar_progress_height.get()))
        .child(rest)
        .child(part)
}

/// Runs `command` after a click on the status bar.
pub(crate) fn run_clicked(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "status bar clicked");
}

/// Returns the JSON object `state` without the fields that are null.
pub(crate) fn present_fields(mut state: Value) -> Value {
    if let Some(fields) = state.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
    }
    state
}

/// Returns the share that `completed` is of `total`, from 0 to 1.
fn share(completed: usize, total: usize) -> f32 {
    let steps = completed.min(total) as u128 * u128::from(PROGRESS_STEPS) / (total as u128).max(1);
    f32::from(u16::try_from(steps).unwrap_or(PROGRESS_STEPS)) / f32::from(PROGRESS_STEPS)
}

/// Returns the triangle at the end of an item, in `color`. When the item is not `is_implemented`, the wash fills the box of the triangle
/// (NOTDONE-004).
fn render_triangle(color: Hsla, is_implemented: bool, key: &SharedString, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let shape = triangle(|bounds| [bounds.bottom_left(), point(bounds.center().x, bounds.top()), bounds.bottom_right()], color);
    div()
        .debug_selector(|| format!("{key}-status-bar-triangle"))
        .relative()
        .flex_none()
        .ml(px(metrics.status_bar_triangle_gap.get()))
        .w(px(metrics.status_bar_triangle_width.get()))
        .h(px(metrics.status_bar_triangle_height.get()))
        // The triangle has the wash's own red, unlike an icon, so it is drawn over the wash.
        .children((!is_implemented).then(|| not_implemented_wash(theme)))
        .child(shape.size_full())
}

/// Returns the wash that marks what holds it as not implemented (THEMEDARK-109).
fn not_implemented_wash(theme: &Theme) -> Div {
    div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash))
}
