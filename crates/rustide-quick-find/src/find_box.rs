//! The [`FindBox`] type: the box over the editor (QUICKFIND-001, QUICKFIND-002).

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseDownEvent, MouseUpEvent, Pixels, Subscription, WeakEntity, Window, point,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_text_search::SearchOption;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, MenuPopup, MenuPopupEvent, RowHighlight, SharedSearch, TextField, TextFieldEvent, ToolbarButtonBounds,
    dialog_text_field_style,
};

use crate::{
    box_choice::BoxChoice,
    box_look::BoxLook,
    box_place::BoxPlace,
    document_search::DocumentSearch,
    find_commands::{CLOSE, FIND_ALL, FIND_IN_FILES, FIND_NEXT, FIND_PREVIOUS, SET_CHOICE, has_find_in_files},
    quick_find_settings::box_width,
};

/// The box of one document as it is drawn. What it looks for belongs to [`DocumentSearch`], so that the commands change it without a window; the box draws that
/// and runs the commands.
///
/// The search text has the focus whenever the box has.
#[derive(Debug)]
pub(crate) struct FindBox {
    /// The search in the document. It holds the box, not the other way round.
    pub(crate) search: WeakEntity<DocumentSearch>,
    /// The search text.
    pub(crate) field: Entity<TextField>,
    /// The text that the search had when the box looked last. The field is given another one only when that changes, so never an older one than was typed.
    known_text: String,
    /// The list that is open.
    pub(crate) open_list: Option<BoxList>,
    /// The highlighted row of that list.
    pub(crate) highlight: RowHighlight,
    /// The menu of Find Next while it is open, and the subscription to its events.
    pub(crate) menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The drag of the grip that is under way.
    pub(crate) drag: Option<GripDrag>,
    /// Where the box was drawn last.
    pub(crate) bounds: ToolbarButtonBounds,
    /// Where the search text was drawn last.
    pub(crate) text_bounds: ToolbarButtonBounds,
    /// Where the arrow of the menu of Find Next was drawn last.
    pub(crate) menu_button_bounds: ToolbarButtonBounds,
    /// The subscriptions to the search and the field.
    _subscriptions: Vec<Subscription>,
}

/// A list that opens from the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxList {
    /// The texts that were searched for before.
    EarlierTexts,
    /// The places to search.
    Places,
}

impl BoxList {
    /// Returns what the state calls the list.
    const fn name(self) -> &'static str {
        match self {
            Self::EarlierTexts => "earlier-texts",
            Self::Places => "places",
        }
    }
}

/// A row of a list that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ListRow {
    /// A text that was searched for before.
    Text(String),
    /// "Find In Files..." (QUICKFIND-055).
    FindInFiles,
    /// A place to search.
    Place(BoxPlace),
}

/// A drag of the grip that makes the box wider or narrower (QUICKFIND-054).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GripDrag {
    /// Where it began, from the left edge of the window.
    start: Pixels,
    /// How wide the box was then, in logical pixels.
    width_at_start: f32,
    /// How wide it is now.
    width: f32,
}

impl FindBox {
    /// Creates the box of `search` with `text` in it.
    pub(crate) fn new(search: &Entity<DocumentSearch>, text: &str, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new(text, style, field_context));
        let subscriptions = vec![
            context.observe(search, |this, followed, observer_context| this.follow_search(&followed, observer_context)),
            context.subscribe(&field, |_, typed_in, event: &TextFieldEvent, field_context| Self::handle_field_event(&typed_in, event, field_context)),
        ];
        Self {
            search: search.downgrade(),
            field,
            known_text: text.to_owned(),
            open_list: None,
            highlight: RowHighlight::default(),
            menu: None,
            drag: None,
            bounds: ToolbarButtonBounds::default(),
            text_bounds: ToolbarButtonBounds::default(),
            menu_button_bounds: ToolbarButtonBounds::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Puts `text` into the box with all of it selected, so that typing replaces it (QUICKFIND-003).
    pub(crate) fn select_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.show_text(text, context);
        self.field.update(context, TextField::select_all);
    }

    /// Returns how wide the box is where there is room, in logical pixels.
    pub(crate) fn width(&self, app: &App) -> f32 {
        self.drag.map_or_else(|| box_width(app), |drag| drag.width)
    }

    /// Returns what the state calls the list or the menu that is open (QUICKFIND-056).
    pub(crate) fn open_list_name(&self) -> Option<&'static str> {
        if self.menu.is_some() { Some("find-next") } else { self.open_list.map(BoxList::name) }
    }

    /// Opens `list`, or closes it when it is open.
    pub(crate) fn toggle_list(&mut self, list: BoxList, context: &mut Context<'_, Self>) {
        self.open_list = if self.open_list == Some(list) { None } else { Some(list) };
        self.highlight = match list {
            BoxList::EarlierTexts => RowHighlight::default(),
            BoxList::Places => RowHighlight::starting_at(self.rows_of(list, context).iter().position(|row| *row == ListRow::Place(BoxLook::place()))),
        };
        context.notify();
    }

    /// Returns the rows of `list` that can be chosen, from top to bottom.
    pub(crate) fn rows_of(&self, list: BoxList, app: &App) -> Vec<ListRow> {
        match list {
            BoxList::EarlierTexts => {
                let earlier = SharedSearch::earlier_texts(app);
                earlier.texts().iter().cloned().map(ListRow::Text).chain(has_find_in_files(app).then_some(ListRow::FindInFiles)).collect()
            }
            BoxList::Places => {
                let has_lines_selected = self.search.upgrade().is_some_and(|search| search.read(app).has_lines_selected(app));
                BoxPlace::available(has_lines_selected, app).map(ListRow::Place).collect()
            }
        }
    }

    /// Takes the row `chosen` of the open list, which closes.
    pub(crate) fn choose_row(&mut self, chosen: ListRow, context: &mut Context<'_, Self>) {
        self.close_list(context);
        match chosen {
            ListRow::Text(text) => set_choice_later(BoxChoice::TEXT, text, context),
            ListRow::FindInFiles => run_later(FIND_IN_FILES, context),
            ListRow::Place(place) => set_choice_later(BoxChoice::PLACE, place.name().to_owned(), context),
        }
    }

    /// Takes note that the pointer came to the row `index` of the open list, or left it when not `is_inside`.
    pub(crate) fn point_to_row(&mut self, index: usize, is_inside: bool, context: &mut Context<'_, Self>) {
        self.highlight.point_to(index, is_inside);
        context.notify();
    }

    /// Closes the open list.
    pub(crate) fn close_list(&mut self, context: &mut Context<'_, Self>) {
        self.open_list = None;
        context.notify();
    }

    /// Opens the menu of Find Next, which begins at its arrow and below the first row (QUICKFIND-052).
    pub(crate) fn open_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((button, text)) = self.menu_button_bounds.get().zip(self.text_bounds.get()) else { return };
        let row = |command| if CommandDispatcher::is_enabled(context, command) { MenuItem::Command(command) } else { MenuItem::DisabledCommand(command) };
        let rows = [FIND_NEXT, FIND_PREVIOUS, FIND_ALL].map(row).to_vec();
        let popup = context.new(|menu_context| MenuPopup::new(rows, point(button.left(), text.bottom()), window, menu_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, menu_context| match event {
            MenuPopupEvent::Dismissed => {
                this.menu = None;
                menu_context.notify();
            }
        });
        self.open_list = None;
        self.menu = Some((popup, subscription));
        context.notify();
    }

    /// Handles a key before the field gets it (QUICKFIND-004, QUICKFIND-008, QUICKFIND-011). The field would give the focus away after Enter and Esc. An open
    /// menu has the focus itself and handles its keys.
    pub(crate) fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        if self.menu.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if !modifiers.modified() && self.list_key_down(event.keystroke.key.as_str(), context) {
            context.stop_propagation();
            return;
        }
        let only = |is_held: bool| is_held && modifiers.number_of_modifiers() == 1;
        let (is_plain, is_shift, is_alt) = (!modifiers.modified(), only(modifiers.shift), only(modifiers.alt));
        match event.keystroke.key.as_str() {
            "escape" if is_plain => run_later(CLOSE, context),
            "enter" if is_plain => run_later(FIND_NEXT, context),
            "enter" if is_shift => run_later(FIND_PREVIOUS, context),
            "c" if is_alt => self.switch_option(SearchOption::MatchCase, context),
            "w" if is_alt => self.switch_option(SearchOption::MatchWholeWord, context),
            "e" if is_alt => self.switch_option(SearchOption::UseRegularExpressions, context),
            _ => return,
        }
        context.stop_propagation();
    }

    /// Handles `key` for the lists (QUICKFIND-056): Down opens that of the earlier texts. In an open list Up and Down go from row to row, Enter takes the row,
    /// and Esc closes the list. Enter without a row closes it too and goes on as without a list. Returns whether the key has done its work.
    fn list_key_down(&mut self, key: &str, context: &mut Context<'_, Self>) -> bool {
        let Some(list) = self.open_list else {
            let opens = key == "down";
            if opens {
                self.toggle_list(BoxList::EarlierTexts, context);
            }
            return opens;
        };
        let mut rows = self.rows_of(list, context);
        match key {
            "escape" => self.close_list(context),
            "enter" => {
                let Some(row) = self.highlight.row().filter(|row| *row < rows.len()) else {
                    self.close_list(context);
                    return false;
                };
                self.choose_row(rows.swap_remove(row), context);
            }
            other => {
                context.notify();
                return self.highlight.press(other, rows.len(), |_| true);
            }
        }
        true
    }

    /// Gives the focus to the search text after a press on anything in the box that does not take it itself. The text below gets no press.
    pub(crate) fn pressed(&mut self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !window.default_prevented() {
            window.focus(&self.field.focus_handle(context), context);
            window.prevent_default();
        }
        context.stop_propagation();
    }

    /// Switches `option` on or off.
    pub(crate) fn switch_option(&self, option: SearchOption, context: &mut Context<'_, Self>) {
        let Some(search) = self.search.upgrade() else { return };
        let Some(is_on) = search.read(context).box_query().map(|query| query.is_on(option)) else { return };
        set_choice_later(option.name(), (!is_on).to_string(), context);
    }

    /// Begins to drag the grip.
    pub(crate) fn start_drag(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let Some(bounds) = self.bounds.get() else { return };
        let width = f32::from(bounds.size.width);
        self.drag = Some(GripDrag { start: event.position.x, width_at_start: width, width });
        context.notify();
    }

    /// Makes the box as wide as the grip at `position`, from the left edge of the window, says. How wide it can be is seen when it is drawn.
    pub(crate) fn drag_to(&mut self, position: Pixels, context: &mut Context<'_, Self>) {
        let narrowest = ActiveTheme::of(context).metrics.find_box_width.get();
        if let Some(drag) = &mut self.drag {
            drag.width = (drag.width_at_start + f32::from(drag.start - position)).max(narrowest);
            context.notify();
        }
    }

    /// Ends the drag of the grip and keeps the width that the box was drawn with, which is never more than there is room for.
    pub(crate) fn end_drag(&mut self, _: &MouseUpEvent, context: &mut Context<'_, Self>) {
        let Some(drag) = self.drag.take() else { return };
        let drawn = self.bounds.get().map_or(drag.width, |bounds| f32::from(bounds.size.width));
        if (drag.width - drag.width_at_start).abs() > f32::EPSILON {
            set_choice_later(BoxChoice::WIDTH, drag.width.min(drawn).to_string(), context);
        }
        context.notify();
    }

    /// Shows what the search looks for now, after something else than the box changed it.
    fn follow_search(&mut self, search: &Entity<DocumentSearch>, context: &mut Context<'_, Self>) {
        let text = search.read(context).box_query().map(|query| query.text.clone());
        if let Some(changed) = text.filter(|text| *text != self.known_text) {
            self.show_text(&changed, context);
        }
        context.notify();
    }

    /// Puts `text`, which the search has now, into the field, unless it is there already.
    fn show_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        text.clone_into(&mut self.known_text);
        if self.field.read(context).text() != text {
            self.field.update(context, |field, field_context| field.set_text(text, field_context));
        }
    }

    /// Looks for what the user typed, by the command that does so (AGENTS.md rule 22). The keys that the other events stand for do not come to the field.
    fn handle_field_event(field: &Entity<TextField>, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => set_choice_later(BoxChoice::TEXT, field.read(context).text().to_owned(), context),
            TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
        }
    }
}

impl Focusable for FindBox {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.field.focus_handle(app)
    }
}

/// Runs `command` without arguments, as a control of the box does.
pub(crate) fn run(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "Quick Find");
}

/// Changes the choice `name` to `value` by its command, after the current update, because that changes the box.
pub(crate) fn set_choice_later(name: &'static str, value: String, context: &mut Context<'_, FindBox>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(SET_CHOICE, &CommandArguments::default().with("choice", name).with("value", value), app);
        tracing::debug!(name, ?outcome, "Quick Find");
    });
}

/// Runs `command` after the current update, because it changes the box.
fn run_later(command: CommandId, context: &mut Context<'_, FindBox>) {
    context.defer(move |app| run(command, app));
}
