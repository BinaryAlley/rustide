//! The [`GoToWindow`] type.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, KeyDownEvent, Pixels, ScrollHandle, ScrollStrategy, Size, Subscription, UniformListScrollHandle,
    Window, point, px, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogError, DialogGiveUp, DialogPlace, ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent, ModalDialog, TextField,
    TextFieldEvent, ToolbarButtonBounds, dialog_text_field_style, to_pixels,
};

use crate::{
    GoToAll,
    box_place::BoxPlace,
    go_to_commands::{CLOSE, GO, SELECT_NEXT, SELECT_PREVIOUS, SET_SCOPE, SET_TEXT},
    search_scope::SearchScope,
};

/// The heading of the box.
pub(crate) const HEADING: &str = "Code Search";

/// The box of Go To All as a person sees it (GOTOALL-002). It only draws what [`GoToAll`] holds, and turns keys and clicks into commands.
pub(crate) struct GoToWindow {
    /// What the box shows.
    pub(crate) feature: Entity<GoToAll>,
    /// The text field.
    pub(crate) field: Entity<TextField>,
    /// How often the text was set when the field took it over last.
    taken_set_count: u64,
    /// The selected row when the list scrolled to it last, with the number of rows.
    scrolled_to: Option<usize>,
    /// The scroll position of the results.
    pub(crate) scroll: UniformListScrollHandle,
    /// The scroll bar of the results.
    pub(crate) scroll_bar: ListScrollBar,
    /// Where the button of the scope is, from which its menu hangs.
    pub(crate) scope_button: ToolbarButtonBounds,
    /// The menu of the scope, while it is open.
    pub(crate) scope_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Closes the box.
    pub(crate) give_up: DialogGiveUp,
    /// Follow the box, the field and the place of the window.
    _subscriptions: [Subscription; 3],
}

impl GoToWindow {
    /// Returns the smallest size of the box.
    pub(crate) fn smallest_size(app: &App) -> Size<Pixels> {
        let metrics = ActiveTheme::of(app).metrics;
        size(to_pixels(metrics.go_to_all_smallest_width), to_pixels(metrics.go_to_all_smallest_height))
    }

    /// Opens the box of `feature` at `place`, no smaller than `smallest`. Without a main window there is none.
    ///
    /// # Errors
    ///
    /// Returns why no dialog can be opened now.
    pub(crate) fn open(feature: &Entity<GoToAll>, place: DialogPlace, smallest: Size<Pixels>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let give_up: DialogGiveUp = Rc::new(|close_app| run(CLOSE, &CommandArguments::default(), close_app));
        let (shown, closes) = (feature.clone(), Rc::clone(&give_up));
        ModalDialog::open_beside_work(app, HEADING.into(), give_up, smallest, place, move |window, context| Self::new(shown, closes, window, context))
    }

    /// Creates the view of the box, whose field has the focus and its text selected.
    fn new(feature: Entity<GoToAll>, give_up: DialogGiveUp, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(&feature, |this, _, observer_context| this.follow(observer_context)),
            context.subscribe(&field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => {
                    let arguments = CommandArguments::default().with("text", field.read(field_context).text()).with("isTyped", "true");
                    run(SET_TEXT, &arguments, field_context);
                    this.guard_field(field_context);
                }
                // Enter and Esc are taken before the field sees them.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe_window_bounds(window, |_, moved_window, moved_context| {
                if let Some(place) = ModalDialog::place_of(moved_window, moved_context) {
                    BoxPlace::keep(place, moved_context);
                }
            }),
        ];
        window.focus(&field.focus_handle(context), context);
        let mut this = Self {
            feature,
            field,
            taken_set_count: 0,
            scrolled_to: None,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            scope_button: ToolbarButtonBounds::default(),
            scope_menu: None,
            give_up,
            _subscriptions: subscriptions,
        };
        this.take_text(context);
        this
    }

    /// Follows what the box holds: takes over a text that was not typed here, and keeps the selected row in view.
    fn follow(&mut self, context: &mut Context<'_, Self>) {
        let Some((set_count, selected)) = self.feature.read(context).session.as_ref().map(|session| (session.set_count, session.selected)) else { return };
        if set_count != self.taken_set_count {
            self.take_text(context);
        }
        if self.scrolled_to != Some(selected) {
            self.scroll.scroll_to_item(selected, ScrollStrategy::Nearest);
            self.scrolled_to = Some(selected);
        }
        context.notify();
    }

    /// Takes the text of the box over into the field and selects what is behind the prefix (GOTOALL-004, GOTOALL-006).
    fn take_text(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.feature.read(context).session.as_ref() else { return };
        let (typed, start, set_count) = (session.typed.clone(), session.query().text_start(), session.set_count);
        self.taken_set_count = set_count;
        self.field.update(context, |field, field_context| {
            field.set_reading_needs(typed.needs());
            field.set_text(typed.unguarded(), field_context);
            field.select_range(start..typed.unguarded().len(), field_context);
        });
    }

    /// Lets the field be as guarded as the text of the box.
    fn guard_field(&self, context: &mut Context<'_, Self>) {
        let needs = self.feature.read(context).session.as_ref().map(|session| session.typed.needs().clone()).unwrap_or_default();
        self.field.update(context, |field, _| field.set_reading_needs(&needs));
    }

    /// Does what a key means in the box, before the field gets it (GOTOALL-006, GOTOALL-014, GOTOALL-016, GOTOALL-017).
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if self.scope_menu.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if modifiers.secondary(context) && !modifiers.alt && !modifiers.shift && key == "a" {
            let start = self.feature.read(context).session.as_ref().map_or(0, |session| session.query().text_start());
            self.field.update(context, |field, field_context| field.select_range(start..field.text().len(), field_context));
            context.stop_propagation();
            return;
        }
        if modifiers.modified() {
            return;
        }
        let page = self.rows_in_view(context).to_string();
        let one = CommandArguments::default();
        let by_page = CommandArguments::default().with("count", page);
        match key {
            // The key that opened the box can still be held down.
            "escape" if !event.is_held => run(CLOSE, &one, context),
            "enter" if !event.is_held => run(GO, &one, context),
            "escape" | "enter" => {}
            "down" => run(SELECT_NEXT, &one, context),
            "up" => run(SELECT_PREVIOUS, &one, context),
            "pagedown" => run(SELECT_NEXT, &by_page, context),
            "pageup" => run(SELECT_PREVIOUS, &by_page, context),
            _ => return,
        }
        context.stop_propagation();
    }

    /// Returns how many whole rows are in view, at least one.
    fn rows_in_view(&self, app: &App) -> usize {
        let height = self.scroll_handle().bounds().size.height;
        let row_height = to_pixels(ActiveTheme::of(app).metrics.go_to_all_row_height);
        let (mut count, mut filled) = (0_usize, row_height);
        while filled <= height {
            count = count.saturating_add(1);
            filled += row_height;
        }
        count.max(1)
    }

    /// Returns what scrolls the results.
    pub(crate) fn scroll_handle(&self) -> ScrollHandle {
        self.scroll.0.borrow().base_handle.clone()
    }

    /// Opens the menu of the scope below its button (GOTOALL-007).
    pub(crate) fn open_scope_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(session) = self.feature.read(context).session.as_ref() else { return };
        let current = session.choices.scope(session.query().filter);
        let choices = SearchScope::ALL.map(|scope| MenuChoice {
            label: scope.label().into(),
            is_checked: scope == current,
            command: SET_SCOPE,
            arguments: CommandArguments::default().with("scope", scope.name()),
        });
        let origin = self.scope_button.get().map_or_else(|| point(px(0.0), px(0.0)), |drawn| point(drawn.left(), drawn.bottom()));
        let menu = context.new(|menu_context| MenuPopup::with_choices(choices.to_vec(), origin, window, menu_context));
        let subscription = context.subscribe(&menu, |this, _, event: &MenuPopupEvent, menu_context| match event {
            MenuPopupEvent::Dismissed => {
                this.scope_menu = None;
                menu_context.notify();
            }
        });
        self.scope_menu = Some((menu, subscription));
        context.notify();
    }
}

/// Runs `command` for a key or a click in the box.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    if let CommandOutcome::Failed { message } = CommandDispatcher::run(command, arguments, app) {
        tracing::debug!(%command, message, "Go To All");
    }
}
