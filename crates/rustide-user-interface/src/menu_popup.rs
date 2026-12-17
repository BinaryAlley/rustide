//! The [`MenuPopup`] type: a drop-down or context menu, with its open submenus (MENUBAR-008 to MENUBAR-019,
//! CTXMENU-001 to CTXMENU-009).

use gpui::{
    AnyElement, BoxShadow, Context, ElementId, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, point, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_theme::Theme;

use crate::{ActiveTheme, CommandDispatcher, MenuGeometry, MenuRowShape, icon, text_measure::text_width, to_color};

/// The inset of a highlighted row's box from the menu's sides.
const HIGHLIGHT_INSET: f32 = 3.0;

/// The space between the submenu arrow and the menu's right border.
const ARROW_RIGHT: f32 = 11.0;

/// How far a submenu overlaps its parent menu's right border.
const SUBMENU_OVERLAP: f32 = 2.0;

/// The icon's left edge from the menu's left border.
const ICON_LEFT: f32 = 7.0;

/// What a menu popup tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPopupEvent {
    /// The menu closed: a command ran, or the user clicked outside it.
    Dismissed,
}

/// A menu shown over the window at a fixed position, with the submenus the pointer opened. It holds the keyboard
/// focus while open, closes on Esc, and gives the focus back to where it was when it closes.
#[derive(Debug, Clone)]
pub struct MenuPopup {
    /// The rows.
    items: Vec<MenuItem>,
    /// The window position of the menu's top left corner.
    origin: Point<Pixels>,
    /// The row index of the open submenu at each depth.
    open_path: Vec<usize>,
    /// The menu's own focus.
    focus_handle: FocusHandle,
    /// What held the focus before the menu opened.
    previous_focus: Option<FocusHandle>,
}

impl EventEmitter<MenuPopupEvent> for MenuPopup {}

/// One row of a menu, resolved for drawing.
#[derive(Debug, Clone)]
struct ResolvedRow {
    /// What the row does.
    action: RowAction,
    /// The label.
    label: SharedString,
    /// The shortcut text, if any.
    shortcut: Option<SharedString>,
    /// The icon's name, if any.
    icon: Option<&'static str>,
}

/// What clicking a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowAction {
    /// Runs the command.
    Run(CommandId),
    /// Nothing: the row is disabled.
    Disabled,
    /// Opens the submenu at this row's index.
    OpenSubmenu,
    /// Nothing: the row is a separator.
    Separator,
}

impl MenuPopup {
    /// Creates a menu of `items` whose top left corner is at `origin` in `window`, and gives it the focus.
    pub fn new(items: Vec<MenuItem>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let previous_focus = window.focused(context);
        window.focus(&focus_handle, context);
        Self { items, origin, open_path: Vec::new(), focus_handle, previous_focus }
    }

    /// Closes the menu, giving the focus back to what held it before.
    fn dismiss(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(previous_focus) = &self.previous_focus {
            window.focus(previous_focus, context);
        }
        context.emit(MenuPopupEvent::Dismissed);
    }

    /// Returns the rows of the menu at `depth` along the open path, or `None` when no menu is open at that depth.
    fn items_at_depth(&self, depth: usize) -> Option<&[MenuItem]> {
        let mut items = self.items.as_slice();
        for index in self.open_path.iter().take(depth) {
            match items.get(*index) {
                Some(MenuItem::Submenu { items: submenu_items, .. }) if !submenu_items.is_empty() => items = submenu_items,
                Some(MenuItem::Submenu { .. } | MenuItem::Command(_) | MenuItem::DisabledCommand(_) | MenuItem::Separator) | None => return None,
            }
        }
        Some(items)
    }

    /// Closes the menu after `command` was chosen, then runs it.
    fn choose(&self, command: CommandId, window: &mut Window, context: &mut Context<'_, Self>) {
        self.dismiss(window, context);
        let outcome = CommandDispatcher::run(command, &CommandArguments::default(), context);
        tracing::debug!(%command, ?outcome, "menu row chosen");
    }

    /// Opens the submenu at row `index` of the menu at `depth`, closing deeper ones.
    fn hover_row(&mut self, depth: usize, index: usize, opens_submenu: bool, context: &mut Context<'_, Self>) {
        self.open_path.truncate(depth);
        if opens_submenu {
            self.open_path.push(index);
        }
        context.notify();
    }

    /// Returns the panel of the menu at `depth`, at `origin`, and the origin of its open submenu, if any.
    fn render_panel(
        &self,
        depth: usize,
        origin: Point<Pixels>,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Option<(AnyElement, Option<Point<Pixels>>)> {
        let items = self.items_at_depth(depth)?;
        let rows: Vec<ResolvedRow> = items.iter().map(|item| resolve_row(item, context)).collect();
        let shapes: Vec<MenuRowShape> =
            rows.iter().map(|row| if row.action == RowAction::Separator { MenuRowShape::Separator } else { MenuRowShape::Item }).collect();
        let longest_label = rows.iter().map(|row| f32::from(text_width(window, theme, &row.label))).fold(0.0, f32::max);
        let longest_shortcut =
            rows.iter().filter_map(|row| row.shortcut.as_ref()).map(|shortcut| f32::from(text_width(window, theme, shortcut))).fold(0.0, f32::max);
        let geometry = MenuGeometry::new(&shapes, longest_label, longest_shortcut, &theme.metrics);
        let open_index = self.open_path.get(depth).copied();
        let submenu_origin =
            open_index.and_then(|index| geometry.row_tops.get(index)).map(|top| point(origin.x + px(geometry.width - SUBMENU_OVERLAP), origin.y + px(*top)));
        let colors = &theme.colors;
        let mut panel = div()
            .id(ElementId::Name(format!("menu-{depth}").into()))
            .relative()
            .w(px(geometry.width))
            .h(px(geometry.height))
            .bg(to_color(colors.menu_fill))
            .border_1()
            .border_color(to_color(colors.menu_border))
            .shadow(vec![BoxShadow {
                color: to_color(colors.menu_shadow),
                offset: point(px(theme.metrics.menu_shadow.get() / 2.0), px(theme.metrics.menu_shadow.get() / 2.0)),
                blur_radius: px(theme.metrics.menu_shadow.get() / 2.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation());
        for (index, (row, top)) in rows.iter().zip(geometry.row_tops.iter().copied()).enumerate() {
            let placement = RowPlacement { depth, index, top, is_open: open_index == Some(index) };
            let row_element = if row.action == RowAction::Separator {
                render_separator(top, &geometry, theme)
            } else {
                Self::render_row(&placement, row, &geometry, theme, window, context)
            };
            panel = panel.child(row_element);
        }
        Some((panel.into_any_element(), submenu_origin))
    }

    /// Returns a row with a label, placed as `placement` says.
    fn render_row(
        placement: &RowPlacement,
        row: &ResolvedRow,
        geometry: &MenuGeometry,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> AnyElement {
        let RowPlacement { depth, index, top, is_open } = *placement;
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let inner_left = HIGHLIGHT_INSET - 1.0;
        let inner_width = geometry.width - 2.0 * HIGHLIGHT_INSET;
        let is_enabled = row.action != RowAction::Disabled;
        let text_color = if is_enabled { colors.text_secondary } else { colors.text_disabled };
        let mut element = div()
            .id(ElementId::NamedInteger(format!("menu-{depth}-row").into(), u64::try_from(index).unwrap_or(u64::MAX)))
            .absolute()
            .top(px(top - 1.0))
            .left(px(inner_left))
            .w(px(inner_width))
            .h(px(metrics.menu_row_height.get()))
            .border_1()
            .border_color(transparent_black())
            .text_color(to_color(text_color));
        if let Some(name) = row.icon {
            let mut icon_element = icon(name, window).absolute().left(px(ICON_LEFT - inner_left - 1.0 - 1.0)).top(px(2.0));
            if !is_enabled {
                icon_element = icon_element.opacity(0.35);
            }
            element = element.child(icon_element);
        }
        let text_top = px(2.0);
        element = element.child(div().absolute().left(px(geometry.label_left - inner_left - 2.0)).top(text_top).whitespace_nowrap().child(row.label.clone()));
        if let Some(shortcut) = row.shortcut.clone() {
            element = element.child(div().absolute().left(px(geometry.shortcut_left - inner_left - 2.0)).top(text_top).whitespace_nowrap().child(shortcut));
        }
        if row.action == RowAction::OpenSubmenu {
            element = element.child(
                div().absolute().right(px(ARROW_RIGHT - HIGHLIGHT_INSET - 8.0)).top(px(2.0)).w(px(16.0)).h(px(16.0)).child(icon("submenu-arrow", window)),
            );
        }
        if !is_enabled {
            return element.into_any_element();
        }
        let (fill, border, text) = (to_color(colors.highlight_fill), to_color(colors.highlight_border), to_color(colors.text_primary));
        element = if is_open {
            element.bg(fill).border_color(border).text_color(text)
        } else {
            element.hover(move |style| style.bg(fill).border_color(border).text_color(text))
        };
        let opens_submenu = row.action == RowAction::OpenSubmenu;
        element = element.on_hover(context.listener(move |this, hovered: &bool, _, context| {
            if *hovered {
                this.hover_row(depth, index, opens_submenu, context);
            }
        }));
        if let RowAction::Run(command) = row.action {
            element = element.on_click(context.listener(move |this, _, event_window, event_context| this.choose(command, event_window, event_context)));
        }
        element.into_any_element()
    }
}

/// Where a row goes and how it is drawn.
#[derive(Debug, Clone, Copy)]
struct RowPlacement {
    /// The depth of the row's menu along the open path.
    depth: usize,
    /// The row's index in its menu.
    index: usize,
    /// The row's top, from the menu's top border.
    top: f32,
    /// Whether the row's submenu is open.
    is_open: bool,
}

/// Returns a separator whose slot starts at `top`: a line from the label column to just before the right border.
fn render_separator(top: f32, geometry: &MenuGeometry, theme: &Theme) -> AnyElement {
    let line_left = geometry.label_left - 4.0 - 1.0;
    div()
        .absolute()
        .top(px(top - 1.0 + (theme.metrics.menu_separator_height.get() / 2.0).floor()))
        .left(px(line_left))
        .w(px(geometry.width - 1.0 - line_left - 4.0 - 1.0))
        .h(px(1.0))
        .bg(to_color(theme.colors.separator))
        .into_any_element()
}

/// Returns `item` resolved against the registered commands.
fn resolve_row(item: &MenuItem, app: &gpui::App) -> ResolvedRow {
    match item {
        MenuItem::Command(id) | MenuItem::DisabledCommand(id) => {
            let command = CommandDispatcher::command(app, *id);
            let is_enabled = matches!(item, MenuItem::Command(_));
            ResolvedRow {
                action: if is_enabled { RowAction::Run(*id) } else { RowAction::Disabled },
                label: command.as_ref().map_or_else(|| id.as_str().into(), |command| command.label.into()),
                shortcut: command.as_ref().and_then(|command| command.shortcut).map(SharedString::from),
                icon: command.as_ref().and_then(|command| command.icon),
            }
        }
        MenuItem::Submenu { label, .. } => ResolvedRow { action: RowAction::OpenSubmenu, label: (*label).into(), shortcut: None, icon: None },
        MenuItem::Separator => ResolvedRow { action: RowAction::Separator, label: SharedString::default(), shortcut: None, icon: None },
    }
}

impl Render for MenuPopup {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let viewport = window.viewport_size();
        let backdrop = div()
            .id("menu-backdrop")
            .w(viewport.width)
            .h(viewport.height)
            .occlude()
            .on_mouse_down(MouseButton::Left, context.listener(|this, _, mouse_window, mouse_context| this.dismiss(mouse_window, mouse_context)))
            .on_mouse_down(MouseButton::Right, context.listener(|this, _, mouse_window, mouse_context| this.dismiss(mouse_window, mouse_context)));
        let mut root = div()
            .id("menu-popup")
            .track_focus(&self.focus_handle)
            .on_key_down(context.listener(|this, event: &KeyDownEvent, key_window, key_context| {
                if event.keystroke.key == "escape" {
                    key_context.stop_propagation();
                    this.dismiss(key_window, key_context);
                }
            }))
            .child(deferred(anchored().position(point(px(0.0), px(0.0))).child(backdrop)).with_priority(1));
        let mut origin = Some(self.origin);
        let mut depth = 0;
        while let Some(panel_origin) = origin {
            let Some((panel, submenu_origin)) = self.render_panel(depth, panel_origin, &theme, window, context) else { break };
            root = root.child(deferred(anchored().position(panel_origin).snap_to_window().child(panel)).with_priority(2 + depth));
            origin = submenu_origin;
            depth += 1;
        }
        root
    }
}
