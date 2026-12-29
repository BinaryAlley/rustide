//! The [`HangingMenu`] and [`MenuButtons`] types.

use gpui::{AppContext as _, Context, Entity, Subscription, Window, point};
use rustide_commands::{CommandArguments, MenuItem};
use rustide_user_interface::{MenuPopup, MenuPopupEvent, ToolbarButtonBounds};

use crate::{memory_analysis::MemoryAnalysis, profiler_commands::run_later, table_menu::TableMenu, view_commands::CLOSE_MENU};

/// The menu that hangs from one of the buttons of a view, as it is drawn. Which one is open is known to the [`MemoryAnalysis`], and this follows it.
#[derive(Default)]
pub(crate) struct HangingMenu {
    /// Where the buttons were drawn.
    pub(crate) buttons: MenuButtons,
    /// The open menu with the subscription to its events.
    open: Option<(TableMenu, Entity<MenuPopup>, Subscription)>,
    /// Whether one more frame was asked for because the button of the menu had not been drawn yet.
    has_asked_for_frame: bool,
}

/// Where the buttons were drawn from which menus hang.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuButtons {
    /// The one with the groupings.
    grouping: ToolbarButtonBounds,
    /// The one with the kinds of types.
    kinds: ToolbarButtonBounds,
    /// The one that takes a snapshot.
    taking: ToolbarButtonBounds,
}

impl MenuButtons {
    /// Returns the button of `menu`.
    pub(crate) const fn button(&self, menu: TableMenu) -> &ToolbarButtonBounds {
        match menu {
            TableMenu::Grouping => &self.grouping,
            TableMenu::Kinds => &self.kinds,
            TableMenu::Taking => &self.taking,
        }
    }
}

impl HangingMenu {
    /// Opens or closes the menu so that it is `wanted`, with its rows. `place` says where the view keeps this, and `analysis` is what the view shows.
    pub(crate) fn follow<View: 'static>(
        &mut self,
        wanted: Option<(TableMenu, Vec<MenuItem>)>,
        (place, analysis): (fn(&mut View) -> &mut Self, &Entity<MemoryAnalysis>),
        window: &mut Window,
        context: &mut Context<'_, View>,
    ) {
        if self.open.as_ref().map(|(menu, ..)| *menu) == wanted.as_ref().map(|(menu, _)| *menu) {
            return;
        }
        self.open = None;
        let Some((menu, items)) = wanted else {
            self.has_asked_for_frame = false;
            return;
        };
        let Some(bounds) = self.buttons.button(menu).get() else {
            // The button has a place only after it was drawn, which it is in this frame.
            if !self.has_asked_for_frame {
                self.has_asked_for_frame = true;
                context.on_next_frame(window, |_, _, frame_context| frame_context.notify());
            }
            return;
        };
        let position = point(bounds.left(), bounds.bottom());
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let shown = analysis.clone();
        let subscription = context.subscribe(&popup, move |view, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                if place(view).open.take().is_some() && shown.read(popup_context).menu.is_some() {
                    run_later(CLOSE_MENU, CommandArguments::default(), popup_context);
                }
            }
        });
        self.open = Some((menu, popup, subscription));
    }

    /// Returns the open menu to be drawn.
    pub(crate) fn popup(&self) -> Option<Entity<MenuPopup>> {
        self.open.as_ref().map(|(_, popup, _)| popup.clone())
    }
}
