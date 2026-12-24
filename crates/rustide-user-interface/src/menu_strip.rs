//! The [`MenuStrip`] type: the row of top-level menus (MENUBAR-001 to MENUBAR-008), each title marked while nothing in
//! its menu is implemented (NOTDONE-002).

use std::fmt;

use gpui::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, point, px, transparent_black,
};
use rustide_commands::MenuItem;

use crate::{
    ActiveTheme, CommandDispatcher, MenuPopup, MenuPopupEvent, SettingsRegistry, StatusMessage, environment_settings::TITLE_CASE_MENU_BAR,
    text_measure::text_width, to_color,
};

/// One top-level menu of the menu strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopLevelMenu {
    /// The label shown in the strip.
    pub label: &'static str,
    /// The rows of its drop-down.
    pub items: Vec<MenuItem>,
}

impl TopLevelMenu {
    /// Returns the title of the menu as the strip draws it: its label, or its label in capitals when the user has switched the title case of the menu bar
    /// off (OPTENV-021).
    pub(crate) fn title(&self, app: &App) -> SharedString {
        if SettingsRegistry::get(app, &TITLE_CASE_MENU_BAR) { SharedString::new_static(self.label) } else { self.label.to_uppercase().into() }
    }
}

/// Returns the menus of a strip with the rows that they have at the moment.
type MenusReader = fn(&App) -> Vec<TopLevelMenu>;

/// The menu strip with the drop-down that is open, if any. A press on it leaves the focus where it is until a drop-down
/// opens, so that the drop-down gives the focus back to what the user was working in.
pub struct MenuStrip {
    /// The top-level menus, left to right.
    menus: Vec<TopLevelMenu>,
    /// Returns the menus with the rows that they have now, or `None` when they stay as they are.
    reader: Option<MenusReader>,
    /// The index of the open menu, its drop-down and the subscription to its events.
    open_menu: Option<(usize, Entity<MenuPopup>, Subscription)>,
    /// The subscription that draws the titles anew when a setting changes.
    _settings_subscription: Subscription,
}

impl fmt::Debug for MenuStrip {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MenuStrip")
            .field("menus", &self.menus)
            .field("open_menu", &self.open_menu.as_ref().map(|(index, ..)| index))
            .finish_non_exhaustive()
    }
}

impl MenuStrip {
    /// Creates a strip showing `menus`. It writes their titles as the settings say, from now on (OPTENV-021).
    pub fn new(menus: Vec<TopLevelMenu>, context: &mut Context<'_, Self>) -> Self {
        let settings_subscription = context.observe_global::<SettingsRegistry>(|_, settings_context| settings_context.notify());
        Self { menus, reader: None, open_menu: None, _settings_subscription: settings_subscription }
    }

    /// Creates a strip showing the menus that `reader` returns, which it asks again each time a menu opens, because the rows of some depend on where the user
    /// works (DOCK-037).
    pub(crate) fn reading(reader: MenusReader, context: &mut Context<'_, Self>) -> Self {
        Self { reader: Some(reader), ..Self::new(reader(context), context) }
    }

    /// Opens the menu at `index` below its item, whose left edge is at `left`, or closes it when it is already open.
    fn toggle_menu(&mut self, index: usize, left: f32, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.open_menu.take().is_some_and(|(open_index, ..)| open_index == index) {
            context.notify();
            return;
        }
        if let Some(reader) = self.reader {
            self.menus = reader(context);
        }
        let Some(menu) = self.menus.get(index) else { return };
        if menu.items.is_empty() {
            StatusMessage::set(context, format!("The {} menu has no items in Rustide yet.", menu.label));
            context.notify();
            return;
        }
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let item_bottom = (metrics.menu_strip_height.get() - metrics.menu_item_highlight_height.get()) / 2.0 + metrics.menu_item_highlight_height.get() - 1.0;
        let items = menu.items.clone();
        let popup = context.new(|popup_context| MenuPopup::new(items, point(px(left), px(item_bottom)), window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_menu = None;
                context.notify();
            }
        });
        self.open_menu = Some((index, popup, subscription));
        context.notify();
    }
}

impl Render for MenuStrip {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let padding = metrics.menu_item_padding.get();
        let open_index = self.open_menu.as_ref().map(|(index, ..)| *index);
        let mut strip = div()
            .flex()
            .flex_row()
            .items_center()
            .h_full()
            .pl(px(metrics.frame_margin.get()))
            .on_any_mouse_down(|_, strip_window, _| strip_window.prevent_default());
        let mut left = metrics.frame_margin.get();
        for (index, menu) in self.menus.iter().enumerate() {
            let item_left = left;
            let title = menu.title(context);
            let width = f32::from(text_width(window, &theme, &title)) + 2.0 * padding;
            left += width;
            let is_implemented = CommandDispatcher::is_menu_implemented(context, &menu.items);
            let (resting_text, highlighted_text) =
                if is_implemented { (colors.text_secondary, colors.text_primary) } else { (colors.not_implemented_text, colors.not_implemented_text) };
            let (fill, border, text) = (to_color(colors.highlight_fill), to_color(colors.highlight_border), to_color(highlighted_text));
            let mut item = div()
                .id(ElementId::Name(format!("menu-strip-{}", menu.label).into()))
                .debug_selector(|| format!("menu-strip-{}", menu.label))
                .h(px(metrics.menu_item_highlight_height.get()))
                .w(px(width))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(transparent_black())
                .text_color(to_color(resting_text))
                .child(div().debug_selector(|| format!("menu-strip-title-{title}")).child(title))
                .on_click(context.listener(move |this, _, click_window, click_context| this.toggle_menu(index, item_left, click_window, click_context)));
            item = if open_index == Some(index) {
                item.bg(to_color(colors.menu_fill)).border_color(to_color(colors.menu_border)).border_b_0()
            } else {
                item.hover(move |style| style.bg(fill).border_color(border).text_color(text))
            };
            strip = strip.child(item);
        }
        if let Some((_, popup, _)) = &self.open_menu {
            strip = strip.child(popup.clone());
        }
        strip
    }
}
