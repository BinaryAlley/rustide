//! The [`FindBox`] type: the box over the editor (QUICKFIND-001, QUICKFIND-002).

use std::mem;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseDownEvent, MouseUpEvent, Pixels, SharedString, Subscription, WeakEntity,
    Window, point,
};
use rustide_commands::{CommandArguments, CommandId, Guarded, MenuItem};
use rustide_editor::ZoomLevel;
use rustide_text_search::{SearchOption, TextQuery};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, ExpressionList, ExpressionTarget, MenuPopup, MenuPopupEvent, NewText, RowHighlight, SharedSearch, TextField,
    TextFieldEvent, ToolbarButtonBounds, dialog_text_field_style,
};

use crate::{
    box_choice::BoxChoice,
    box_look::ReplaceLook,
    box_place::BoxPlace,
    document_search::DocumentSearch,
    file_operation::FocusPlace,
    find_commands::{
        CHOICES_ARE_THE_USERS, CLOSE, FIND_ALL, FIND_IN_FILES, FIND_NEXT, FIND_PREVIOUS, QUICK_REPLACE, REPLACE_ALL, REPLACE_IN_FILES, REPLACE_NEXT,
        SET_CHOICE, has_find_in_files, has_replace_in_files,
    },
    ongoing_work::BoxUsed,
    quick_find_settings::box_width,
};

/// The box of one document as it is drawn. What it looks for belongs to [`DocumentSearch`], so that the commands change it without a window; the box draws that
/// and runs the commands.
///
/// The search text or the new text has the focus whenever the box has.
#[derive(Debug)]
pub(crate) struct FindBox {
    /// The search in the document. It holds the box, not the other way round.
    pub(crate) search: WeakEntity<DocumentSearch>,
    /// The search text.
    pub(crate) text: BoxField,
    /// The text that takes the place of the matches. It is kept while its row is not there.
    pub(crate) new_text: BoxField,
    /// The list that is open.
    pub(crate) open_list: Option<BoxList>,
    /// The highlighted row of that list.
    pub(crate) highlight: RowHighlight,
    /// The menu of Find Next while it is open, and the subscription to its events.
    pub(crate) menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The list of expressions while it is open, and the subscription to its events.
    pub(crate) expressions: Option<(Entity<ExpressionList>, Subscription)>,
    /// The drag of the grip that is under way.
    pub(crate) drag: Option<GripDrag>,
    /// Whether the focus was in the box when it was drawn last.
    pub(crate) was_focused: bool,
    /// Whether the focus that comes to the box next is for the new text.
    pub(crate) is_new_text_wanted: bool,
    /// Where the box was drawn last.
    pub(crate) bounds: ToolbarButtonBounds,
    /// Where the arrow of the menu of Find Next was drawn last.
    pub(crate) menu_button_bounds: ToolbarButtonBounds,
    /// Where the button "(a)+" was drawn last.
    pub(crate) expressions_button_bounds: ToolbarButtonBounds,
    /// The subscriptions to the search and the fields.
    _subscriptions: Vec<Subscription>,
}

/// A text that the user types in the box.
#[derive(Debug)]
pub(crate) struct BoxField {
    /// What the text is typed in.
    pub(crate) field: Entity<TextField>,
    /// The text that the search had when the box looked last. The field is given another one only when that changes, so never an older one than was typed.
    known_text: String,
    /// Where it was drawn last, with its border.
    pub(crate) bounds: ToolbarButtonBounds,
}

/// A list that opens from the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxList {
    /// The texts that were searched for before.
    EarlierTexts,
    /// The new texts that were used before.
    EarlierNewTexts,
    /// The places to search.
    Places,
}

impl BoxList {
    /// Returns what the state calls the list.
    const fn name(self) -> &'static str {
        match self {
            Self::EarlierTexts => "earlier-texts",
            Self::EarlierNewTexts => "earlier-new-texts",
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
    /// A new text that was used before.
    NewText(String),
    /// "Replace In Files..." (QUICKFIND-055).
    ReplaceInFiles,
    /// A place to search.
    Place(BoxPlace),
}

/// A drag of the grip that makes the box wider or narrower (QUICKFIND-054).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GripDrag {
    /// Where it began, from the left edge of the window.
    start: Pixels,
    /// How wide the box was then, in logical pixels at 100%.
    width_at_start: f32,
    /// How wide it is now.
    width: f32,
}

impl BoxField {
    /// Creates the field with `text` in it. What is there is the user's, as is the command that takes it over (QUICKFIND-044).
    fn new(text: &str, context: &mut Context<'_, FindBox>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new(text, style, field_context).changed_by_user_only(CHOICES_ARE_THE_USERS));
        Self { field, known_text: text.to_owned(), bounds: ToolbarButtonBounds::default() }
    }

    /// Puts `text`, which the search has now, into the field, unless it is there already.
    fn show(&mut self, text: &str, context: &mut Context<'_, FindBox>) {
        text.clone_into(&mut self.known_text);
        if self.field.read(context).text() != text {
            self.field.update(context, |field, field_context| field.set_text(text, field_context));
        }
    }

    /// Takes over `text`, which the search has now, after something else than the box changed it.
    fn follow(&mut self, text: &str, context: &mut Context<'_, FindBox>) {
        if text != self.known_text {
            self.show(text, context);
        }
    }

    /// Returns whether the keyboard focus is in the field.
    pub(crate) fn is_focused(&self, window: &Window, app: &App) -> bool {
        self.field.focus_handle(app).is_focused(window)
    }
}

impl FindBox {
    /// Creates the box of `search` with the text of `query` and the new text `new_text` in it.
    pub(crate) fn new(search: &Entity<DocumentSearch>, (query, new_text): (&Guarded<TextQuery>, &str), context: &mut Context<'_, Self>) -> Self {
        let (text, new_text) = (BoxField::new(&query.unguarded().text, context), BoxField::new(new_text, context));
        text.field.update(context, |field, _| field.set_reading_needs(query.needs()));
        let mut subscriptions = vec![context.observe(search, |this, followed, observer_context| this.follow_search(&followed, observer_context))];
        for (typed_in, choice) in [(&text, BoxChoice::TEXT), (&new_text, BoxChoice::NEW_TEXT)] {
            subscriptions.push(context.subscribe(&typed_in.field, move |_, field, event: &TextFieldEvent, field_context| {
                Self::handle_field_event(choice, &field, event, field_context);
            }));
        }
        Self {
            search: search.downgrade(),
            text,
            new_text,
            open_list: None,
            highlight: RowHighlight::default(),
            menu: None,
            expressions: None,
            was_focused: false,
            is_new_text_wanted: false,
            drag: None,
            bounds: ToolbarButtonBounds::default(),
            menu_button_bounds: ToolbarButtonBounds::default(),
            expressions_button_bounds: ToolbarButtonBounds::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Puts the text of `query` into the box with all of it selected, so that typing replaces it (QUICKFIND-003).
    pub(crate) fn select_text(&mut self, query: &Guarded<TextQuery>, context: &mut Context<'_, Self>) {
        self.text.show(&query.unguarded().text, context);
        self.text.field.update(context, |field, field_context| {
            field.set_reading_needs(query.needs());
            field.select_all(field_context);
        });
    }

    /// Returns how large the box is drawn: as the text that it lies over (QUICKFIND-039).
    pub(crate) fn zoom(&self, app: &App) -> ZoomLevel {
        self.search.upgrade().map_or_default(|search| search.read(app).zoom(app))
    }

    /// Returns how wide the box is at 100% where there is room, in logical pixels.
    pub(crate) fn width(&self, app: &App) -> f32 {
        self.drag.map_or_else(|| box_width(app), |drag| drag.width)
    }

    /// Returns what the state calls the list or the menu that is open (QUICKFIND-056).
    pub(crate) fn open_list_name(&self, app: &App) -> Option<&'static str> {
        match self.listed_expressions(app) {
            Some(ExpressionTarget::Text) => Some("text-expressions"),
            Some(ExpressionTarget::NewText) => Some("new-text-expressions"),
            None if self.menu.is_some() => Some("find-next"),
            None => self.open_list.map(BoxList::name),
        }
    }

    /// Opens `list`, or closes it when it is open.
    pub(crate) fn toggle_list(&mut self, list: BoxList, context: &mut Context<'_, Self>) {
        self.open_list = if self.open_list == Some(list) { None } else { Some(list) };
        self.highlight = match list {
            BoxList::EarlierTexts | BoxList::EarlierNewTexts => RowHighlight::default(),
            BoxList::Places => {
                let present = ListRow::Place(self.place(context));
                RowHighlight::starting_at(self.rows_of(list, context).iter().position(|row| *row == present))
            }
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
            BoxList::EarlierNewTexts => {
                let earlier = NewText::earlier_texts(app);
                earlier.texts().iter().cloned().map(ListRow::NewText).chain(has_replace_in_files(app).then_some(ListRow::ReplaceInFiles)).collect()
            }
            BoxList::Places => {
                let places = self.search.upgrade().map_or_default(|search| search.read(app).offered_places(app));
                places.into_iter().map(ListRow::Place).collect()
            }
        }
    }

    /// Returns what the box calls `place`.
    pub(crate) fn place_label(&self, place: BoxPlace, app: &App) -> SharedString {
        self.search.upgrade().map_or_else(|| place.label().into(), |search| search.read(app).place_label(place, app))
    }

    /// Takes the row `chosen` of the open list, which closes.
    pub(crate) fn choose_row(&mut self, chosen: ListRow, context: &mut Context<'_, Self>) {
        self.close_list(context);
        match chosen {
            ListRow::Text(text) => set_choice_later(BoxChoice::TEXT, text, context),
            ListRow::FindInFiles => run_later(FIND_IN_FILES, context),
            ListRow::NewText(text) => set_choice_later(BoxChoice::NEW_TEXT, text, context),
            ListRow::ReplaceInFiles => run_later(REPLACE_IN_FILES, context),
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
        let Some((button, text)) = self.menu_button_bounds.get().zip(self.text.bounds.get()) else { return };
        let row = |command| if CommandDispatcher::is_enabled(context, command) { MenuItem::Command(command) } else { MenuItem::DisabledCommand(command) };
        let rows = [FIND_NEXT, FIND_PREVIOUS, FIND_ALL].map(row).to_vec();
        let popup = context.new(|menu_context| MenuPopup::new(rows, point(button.left(), text.bottom()), window, menu_context));
        let zoom = self.zoom(context);
        popup.update(context, |menu, menu_context| menu.set_zoom(zoom, menu_context));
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
    /// menu or list of expressions has the focus itself and handles its keys. The keys that replace do nothing without the row for the new text, not even in
    /// the menu bar (QUICKFIND-023).
    pub(crate) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.menu.is_some() || self.expressions.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if self.open_list.is_some() && event.keystroke.key == "tab" && (!modifiers.modified() || (modifiers.shift && modifiers.number_of_modifiers() == 1)) {
            // It would leave the list open without its text (FINDFILES-084).
            context.stop_propagation();
            return;
        }
        let is_in_new_text = self.new_text.is_focused(window, context);
        let list = if is_in_new_text { BoxList::EarlierNewTexts } else { BoxList::EarlierTexts };
        if !modifiers.modified() && self.list_key_down(event.keystroke.key.as_str(), list, context) {
            context.stop_propagation();
            return;
        }
        let only = |is_held: bool| is_held && modifiers.number_of_modifiers() == 1;
        let (is_plain, is_shift, is_alt) = (!modifiers.modified(), only(modifiers.shift), only(modifiers.alt));
        match event.keystroke.key.as_str() {
            "escape" if is_plain => run_later(CLOSE, context),
            "enter" if is_plain => run_later(if is_in_new_text { REPLACE_NEXT } else { FIND_NEXT }, context),
            "enter" if is_shift => run_later(FIND_PREVIOUS, context),
            "tab" if (is_plain || is_shift) && self.is_replace_shown(context) && self.can_replace(context) => {
                let other = if is_in_new_text { &self.text } else { &self.new_text };
                window.focus(&other.field.focus_handle(context), context);
            }
            "v" if is_alt => {
                if self.is_replace_shown(context) {
                    self.switch_preserve_case(context);
                }
            }
            "r" | "a" if is_alt => {
                if self.is_replace_shown(context) {
                    run_later(if event.keystroke.key == "r" { REPLACE_NEXT } else { REPLACE_ALL }, context);
                }
            }
            "c" if is_alt => self.switch_option(SearchOption::MatchCase, context),
            "w" if is_alt => self.switch_option(SearchOption::MatchWholeWord, context),
            "e" if is_alt => self.switch_option(SearchOption::UseRegularExpressions, context),
            _ => return,
        }
        context.stop_propagation();
    }

    /// Handles `key` for the lists (QUICKFIND-056): Down opens `list_of_field`, that of the text with the focus. In an open list Up and Down go from row to
    /// row, Enter takes the row, and Esc closes the list. Enter without a row closes it too and goes on as without a list. Returns whether the key has done its
    /// work.
    fn list_key_down(&mut self, key: &str, list_of_field: BoxList, context: &mut Context<'_, Self>) -> bool {
        let Some(list) = self.open_list else {
            let opens = key == "down";
            if opens {
                self.toggle_list(list_of_field, context);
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

    /// Gives the focus to the search text after a press on anything in the box that does not take it itself, unless the new text has it. In the small form it
    /// stays in the text below (QUICKFIND-037), which gets no press.
    pub(crate) fn pressed(&mut self, _: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !window.default_prevented() {
            if self.incremental_found(context).is_none() && !self.new_text.is_focused(window, context) {
                window.focus(&self.text.field.focus_handle(context), context);
            }
            window.prevent_default();
        }
        context.stop_propagation();
    }

    /// Returns which place `field` is, which has the focus.
    pub(crate) fn focus_place(&self, field: &Entity<TextField>) -> FocusPlace {
        if *field == self.text.field {
            FocusPlace::SearchText
        } else if *field == self.new_text.field {
            FocusPlace::NewText
        } else {
            FocusPlace::Elsewhere
        }
    }

    /// Gives the focus on to the new text when it has come to the box for that (QUICKFIND-035). The text below can only give it to the search text.
    pub(crate) fn pass_focus_on(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.is_new_text_wanted && self.text.is_focused(window, context) {
            self.is_new_text_wanted = false;
            if !self.can_replace(context) {
                return;
            }
            window.focus(&self.new_text.field.focus_handle(context), context);
        }
    }

    /// Takes note of whether the box `is_focused`, which it was drawn with. With the focus it is the one whose number the status bar shows (QUICKFIND-013).
    pub(crate) fn follow_focus(&mut self, is_focused: bool, context: &mut Context<'_, Self>) {
        if mem::replace(&mut self.was_focused, is_focused) || !is_focused {
            return;
        }
        let search = self.search.clone();
        context.defer(move |app| {
            if search.update(app, |_, search_context| search_context.emit(BoxUsed)).is_err() {
                tracing::debug!("a box got the focus after its search was gone");
            }
        });
    }

    /// Returns where the box looks.
    pub(crate) fn place(&self, app: &App) -> BoxPlace {
        self.search.upgrade().and_then(|search| search.read(app).place()).unwrap_or(BoxPlace::CurrentDocument)
    }

    /// Returns whether the box has the row for the new text.
    pub(crate) fn is_replace_shown(&self, app: &App) -> bool {
        self.replace_look(app).is_some_and(|look| look.is_shown)
    }

    /// Returns whether the text can be changed. That of a tool window cannot, so there the new text is disabled (QUICKFIND-036).
    pub(crate) fn can_replace(&self, app: &App) -> bool {
        self.search.upgrade().is_some_and(|search| search.read(app).text.path().is_some())
    }

    /// Returns what the search has for replacing.
    pub(crate) fn replace_look(&self, app: &App) -> Option<ReplaceLook> {
        self.search.upgrade()?.read(app).replace_look(app)
    }

    /// Returns whether the incremental search that runs finds its text, or `None` when none runs. While one does, the box has its small form.
    pub(crate) fn incremental_found(&self, app: &App) -> Option<bool> {
        self.search.upgrade()?.read(app).finds_incrementally(app)
    }

    /// Switches between the form with the row for the new text and the one without (QUICKFIND-001). A focus in that row goes to the search text with it. From
    /// the small form it goes to the one with the row.
    pub(crate) fn switch_replace(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.incremental_found(context).is_some() {
            run_later(QUICK_REPLACE, context);
            return;
        }
        let is_shown = self.is_replace_shown(context);
        if is_shown && self.new_text.is_focused(window, context) {
            window.focus(&self.text.field.focus_handle(context), context);
        }
        set_choice_later(BoxChoice::IS_REPLACE_SHOWN, (!is_shown).to_string(), context);
    }

    /// Switches Preserve case on or off.
    pub(crate) fn switch_preserve_case(&self, context: &mut Context<'_, Self>) {
        let Some(look) = self.replace_look(context) else { return };
        set_choice_later(BoxChoice::PRESERVE_CASE, (!look.new_text.should_preserve_case).to_string(), context);
    }

    /// Switches `option` on or off.
    pub(crate) fn switch_option(&self, option: SearchOption, context: &mut Context<'_, Self>) {
        let Some(search) = self.search.upgrade() else { return };
        let Some(is_on) = search.read(context).box_query().map(|query| query.unguarded().is_on(option)) else { return };
        set_choice_later(option.name(), (!is_on).to_string(), context);
    }

    /// Begins to drag the grip.
    pub(crate) fn start_drag(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let Some(bounds) = self.bounds.get() else { return };
        let width = f32::from(bounds.size.width) / self.zoom(context).factor();
        self.drag = Some(GripDrag { start: event.position.x, width_at_start: width, width });
        context.notify();
    }

    /// Makes the box as wide as the grip at `position`, from the left edge of the window, says. How wide it can be is seen when it is drawn.
    pub(crate) fn drag_to(&mut self, position: Pixels, context: &mut Context<'_, Self>) {
        let (narrowest, factor) = (ActiveTheme::of(context).metrics.find_box_width.get(), self.zoom(context).factor());
        if let Some(drag) = &mut self.drag {
            drag.width = (drag.width_at_start + f32::from(drag.start - position) / factor).max(narrowest);
            context.notify();
        }
    }

    /// Ends the drag of the grip and keeps the width that the box was drawn with, which is never more than there is room for.
    pub(crate) fn end_drag(&mut self, _: &MouseUpEvent, context: &mut Context<'_, Self>) {
        let Some(drag) = self.drag.take() else { return };
        let drawn = self.bounds.get().map_or(drag.width, |bounds| f32::from(bounds.size.width) / self.zoom(context).factor());
        if (drag.width - drag.width_at_start).abs() > f32::EPSILON {
            set_choice_later(BoxChoice::WIDTH, drag.width.min(drawn).to_string(), context);
        }
        context.notify();
    }

    /// Shows what the search looks for now, after something else than the box changed it.
    fn follow_search(&mut self, search: &Entity<DocumentSearch>, context: &mut Context<'_, Self>) {
        let followed = search.read(context);
        if let Some((query, look)) = followed.box_query().cloned().zip(followed.replace_look(context)) {
            self.text.follow(&query.unguarded().text, context);
            self.text.field.update(context, |field, _| field.set_reading_needs(query.needs()));
            self.new_text.follow(&look.new_text.text, context);
        }
        self.withdraw_expressions(context);
        context.notify();
    }

    /// Makes what the user typed in `field` the choice `name` of the box, by the command that does so (AGENTS.md rule 22). The keys that the other events stand
    /// for do not come to the field.
    fn handle_field_event(name: &'static str, field: &Entity<TextField>, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => set_choice_later(name, field.read(context).text().to_owned(), context),
            TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
        }
    }
}

impl Focusable for FindBox {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.text.field.focus_handle(app)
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
