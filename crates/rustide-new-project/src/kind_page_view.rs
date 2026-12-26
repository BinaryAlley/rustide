//! The [`KindPageView`] type.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    App, AppContext as _, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Window, canvas, div,
    prelude::FluentBuilder as _, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, ListCell, ListColumn, ListRows as _, MenuChoice, TextField, TextFieldEvent,
    ToolbarSearchBox, dialog_drop_down_box, dialog_text_field_style, text_width, to_color, to_pixels,
};

use crate::{
    description_widths::DescriptionWidths,
    dialog_commands::{CLEAR_FILTERS, NEXT, SEARCH, SELECT_KIND, SELECT_USED_KIND, SET_FILTER, run_later},
    dialog_form::DialogPage,
    dialog_window::dialog_heading,
    kind_card::{kind_card, used_kind_card},
    kind_filters::KindFilter,
    kind_rows::KindRows,
    new_project_dialog::NewProjectDialog,
    page_part::{OpenList, open_list},
};

/// How much of the dialog's width the part beside the list has at most.
const SIDE_PART: f32 = 0.35;

/// The keys that move the selection of the list while the search box has the focus, which has no use for them.
const KEYS_OF_THE_LIST: [&str; 4] = ["up", "down", "pageup", "pagedown"];

/// What tests find the rows in the list of a filter as, with their index behind it.
const FILTER_ROW_NAME: &str = "project-filter-choice";

/// The first page of the dialog as its window shows it. It changes the dialog only with commands (NEWPROJ-010 to NEWPROJ-017).
#[derive(Debug)]
pub(crate) struct KindPageView {
    /// The dialog.
    dialog: Entity<NewProjectDialog>,
    /// The text in the search box.
    field: Entity<TextField>,
    /// The focus of each filter.
    filter_focuses: [FocusHandle; 3],
    /// The focus of the link that sets everything back.
    clear_focus: FocusHandle,
    /// The list of the kinds.
    list: Entity<ColumnList<KindRows>>,
    /// The focus of that list.
    list_focus: FocusHandle,
    /// The list of the kinds used last. Its rows have the keys of the other list, so that both show the same kind as selected.
    used_list: Entity<ColumnList<KindRows>>,
    /// The focus of that list.
    used_focus: FocusHandle,
    /// The open list of a filter.
    open_filter: Option<OpenList>,
    /// Where each filter was drawn last.
    filter_places: Rc<RefCell<[Bounds<Pixels>; 3]>>,
    /// The kind that was selected when the page was refreshed last, to show another one once it is.
    selected: Option<usize>,
    /// Whether there are kinds used last.
    has_used_kinds: bool,
    /// How wide the descriptions are.
    description_widths: DescriptionWidths,
    /// The subscriptions to the dialog, the lists and the search box.
    _subscriptions: [Subscription; 4],
}

impl KindPageView {
    /// Creates the page of `dialog`, with the focus in the search box, so that one can type at once (NEWPROJ-105).
    pub(crate) fn new(dialog: Entity<NewProjectDialog>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context).for_user_only());
        window.focus(&field.focus_handle(context), context);
        let list_focus = context.focus_handle();
        let (selecting, focus) = (dialog.clone(), list_focus.clone());
        let used_focus = context.focus_handle();
        let (used_selecting, used_list_focus) = (dialog.clone(), used_focus.clone());
        let theme = ActiveTheme::of(context);
        let (row_height, used_row_height) = (theme.metrics.project_kind_row_height, theme.metrics.project_used_kind_row_height);
        let used_list = context.new(|_| {
            ColumnList::new("used-project-kinds", list_content(), KindRows::default(), move |app| used_selecting.read(app).selection(), used_list_focus)
                .with_cards(used_kind_card)
                .with_row_height(used_row_height)
        });
        let list = context.new(|_| {
            ColumnList::new("project-kinds", list_content(), KindRows::default(), move |app| selecting.read(app).selection(), focus)
                .with_cards(kind_card)
                .with_row_height(row_height)
        });
        let subscriptions = [
            context.observe(&dialog, |this, _, dialog_context| this.refresh(dialog_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<usize>, list_context| this.handle_list_event(*event, SELECT_KIND, list_context)),
            context.subscribe(&used_list, |this, _, event: &ColumnListEvent<usize>, used_context| {
                this.handle_list_event(*event, SELECT_USED_KIND, used_context);
            }),
            context.subscribe(&field, |this, _, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.take_typed_text(field_context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let mut view = Self {
            dialog,
            field,
            filter_focuses: [(); 3].map(|()| context.focus_handle()),
            clear_focus: context.focus_handle(),
            list,
            list_focus,
            used_list,
            used_focus,
            open_filter: None,
            filter_places: Rc::default(),
            selected: None,
            has_used_kinds: false,
            description_widths: DescriptionWidths::default(),
            _subscriptions: subscriptions,
        };
        view.refresh(context);
        view
    }

    /// Returns the focus of the search box.
    pub(crate) fn search_focus(&self, app: &App) -> FocusHandle {
        self.field.focus_handle(app)
    }

    /// Returns the focus of the list, or that of the search box while a sentence stands in the place of the list (NEWPROJ-116).
    pub(crate) fn list_focus(&self, app: &App) -> FocusHandle {
        if self.has_list(app) { self.list_focus.clone() } else { self.search_focus(app) }
    }

    /// Returns the focus of each control that is drawn, in the order of Tab.
    pub(crate) fn controls(&self, app: &App) -> Vec<FocusHandle> {
        let filters = self.filter_focuses.iter().cloned();
        let list = self.has_list(app).then(|| self.list_focus.clone());
        let used = self.has_used_kinds.then(|| self.used_focus.clone());
        [self.search_focus(app), self.clear_focus.clone()].into_iter().chain(filters).chain(list).chain(used).collect()
    }

    /// Returns whether the list is drawn, and no sentence in its place.
    fn has_list(&self, app: &App) -> bool {
        self.dialog.read(app).form().is_some_and(|form| form.kinds.message().is_none())
    }

    /// Gives the search box the focus (NEWPROJ-014). An open list closes, since the focus leaves it (NEWPROJ-116).
    pub(crate) fn focus_search(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.open_filter = None;
        window.focus(&self.search_focus(context), context);
        context.notify();
    }

    /// Returns whether the list of a filter is open, which gets the keys then.
    pub(crate) const fn has_open_list(&self) -> bool {
        self.open_filter.is_some()
    }

    /// Does what the key of `event` says to the control that has the focus, and returns whether it says something to it.
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let (key, is_plain) = (event.keystroke.key.as_str(), !event.keystroke.modifiers.modified());
        if self.clear_focus.is_focused(window) && is_plain && ["space", "enter"].contains(&key) {
            self.clear(window, context);
            return true;
        }
        let focused_filter = KindFilter::ALL.into_iter().zip(&self.filter_focuses).find(|(_, focus)| focus.is_focused(window));
        if let Some((filter, _)) = focused_filter {
            let is_opening = is_plain && ["space", "down"].contains(&key);
            if is_opening {
                self.show_choices(filter, window, context);
            }
            return is_opening;
        }
        let is_searching = self.search_focus(context).is_focused(window) && is_plain && KEYS_OF_THE_LIST.contains(&key);
        // Enter goes on, from wherever the focus is.
        if key != "enter" && self.used_focus.is_focused(window) {
            return self.used_list.update(context, |list, list_context| list.key_down(event, list_context));
        }
        let is_for_list = key != "enter" && (self.list_focus.is_focused(window) || is_searching);
        is_for_list && self.list.update(context, |list, list_context| list.key_down(event, list_context))
    }

    /// Shows the dialog as it is now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let dialog = self.dialog.read(context);
        if !dialog.is_on(DialogPage::Kind) {
            self.open_filter = None;
        }
        let Some(form) = dialog.form() else { return };
        let (rows, searched, used) = (form.kinds.rows().clone(), form.kinds.search_text().to_owned(), dialog.used_kinds(context));
        let selected = dialog.selection().current_selected(&rows);
        let moved_to = selected.filter(|_| selected != self.selected);
        self.selected = selected;
        self.has_used_kinds = used.row_count() > 0;
        self.used_list.update(context, |list, list_context| {
            let is_among_them = moved_to.filter(|key| used.position(*key).is_some());
            list.set_rows(used, None, list_context);
            if let Some(key) = is_among_them {
                list.scroll_to(key, list_context);
            }
        });
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, None, list_context);
            if let Some(key) = moved_to {
                list.scroll_to(key, list_context);
            }
        });
        self.field.update(context, |field, field_context| {
            if field.text() != searched {
                field.set_text(&searched, field_context);
            }
        });
    }

    /// Searches for what was typed.
    fn take_typed_text(&self, context: &mut Context<'_, Self>) {
        let text = self.field.read(context).text().to_owned();
        if self.dialog.read(context).form().is_some_and(|form| form.kinds.search_text() != text) {
            run_later(SEARCH, CommandArguments::default().with("text", text), context);
        }
    }

    /// Runs the commands that the mouse and the keys in a list stand for, whose kinds the command `selecting` selects.
    fn handle_list_event(&self, event: ColumnListEvent<usize>, selecting: CommandId, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => self.select(key, selecting, context),
            ColumnListEvent::Activated(key) => {
                self.select(key, selecting, context);
                run_later(NEXT, CommandArguments::default(), context);
            }
            ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Selects the kind with the key `key` with the command `selecting`.
    fn select(&self, key: usize, selecting: CommandId, context: &mut Context<'_, Self>) {
        let form = self.dialog.read(context).form();
        if let Some(row) = form.and_then(|form| form.kinds.rows().row(key)) {
            let named = CommandArguments::default().with("kind", row.name.kind.clone());
            let of_language = row.name.language.iter().fold(named, |known, language| known.with("language", language.clone()));
            let arguments = of_language.with("group", row.kind.group.clone());
            run_later(selecting, arguments, context);
        }
    }

    /// Sets the search and the filters back, with the focus in the search box (NEWPROJ-015).
    fn clear(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        window.focus(&self.search_focus(context), context);
        run_later(CLEAR_FILTERS, CommandArguments::default(), context);
    }

    /// Opens the list with the values of `filter` below it.
    fn show_choices(&mut self, filter: KindFilter, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(form) = self.dialog.read(context).form() else { return };
        let chosen = form.kinds.filters().value(filter);
        let choice = |label: String, value: Option<&str>| {
            let named = CommandArguments::default().with("filter", filter.word());
            let arguments = value.into_iter().fold(named, |known, text| known.with("value", text));
            MenuChoice { label: label.into(), is_checked: chosen == value, command: SET_FILTER, arguments }
        };
        let values = form.kinds.rows().values(filter);
        let choices: Vec<MenuChoice> = [choice(filter.all_text().to_owned(), None)]
            .into_iter()
            .chain(values.iter().map(|value| choice(filter.text_of(value).to_owned(), Some(value.as_str()))))
            .collect();
        let place = KindFilter::ALL.into_iter().zip(*self.filter_places.borrow()).find(|(other, _)| *other == filter).map(|(_, bounds)| bounds);
        let Some(place) = place else { return };
        self.open_filter = Some(open_list(choices, (place, FILTER_ROW_NAME), |this: &mut Self| this.open_filter = None, window, context));
    }

    /// Returns the box of `filter`, which has the place `index` among them. It has neither a fill nor a border until it has the focus.
    fn render_filter(&self, (index, filter): (usize, KindFilter), theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let form = self.dialog.read(context).form();
        let value = form.and_then(|form| form.kinds.filters().value(filter)).map_or_else(|| filter.all_text(), |value| filter.text_of(value));
        let text = SharedString::from(value.to_owned());
        let places = Rc::clone(&self.filter_places);
        let note_place = move |bounds, _: &mut Window, _: &mut App| {
            if let Some(place) = places.borrow_mut().get_mut(index) {
                *place = bounds;
            }
        };
        let focus = self.filter_focuses.get(index).cloned();
        let is_focused = focus.as_ref().is_some_and(|handle| handle.is_focused(window));
        let border = if is_focused { to_color(theme.colors.search_box_focused_border) } else { transparent_black() };
        let shown = dialog_drop_down_box(text, true, window, context)
            .debug_selector(move || format!("project-filter-{}", filter.word()))
            .bg(transparent_black())
            .border_color(border)
            .child(canvas(note_place, |_, (), _, _| {}).absolute().inset_0());
        div()
            .w(to_pixels(theme.metrics.project_dialog_filter_width))
            .flex_shrink(1.0)
            .min_w_0()
            .when_some(focus, |place, handle| place.track_focus(&handle))
            .child(shown)
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, _, press_window, press_context| {
                    // The list takes the focus from the filter, which gets it back when the list closes.
                    if let Some(handle) = this.filter_focuses.get(index) {
                        press_window.focus(handle, press_context);
                    }
                    press_window.prevent_default();
                    this.show_choices(filter, press_window, press_context);
                }),
            )
    }

    /// Returns what is above the list: the search box with the link beside it, and the filters.
    fn render_top(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.project_dialog_filter_gap);
        let search_box = ToolbarSearchBox::new(SEARCH, "Search for templates (Alt+S)", metrics.project_dialog_search_width)
            .with_field(self.field.clone())
            .with_cross()
            .in_its_place();
        let is_focused = self.clear_focus.is_focused(window);
        let clear = div()
            .id(ElementId::Name("project-clear".into()))
            .debug_selector(|| "project-clear".to_owned())
            .track_focus(&self.clear_focus)
            .flex_none()
            .cursor_pointer()
            .text_color(to_color(theme.colors.link_text))
            .hover(Styled::underline)
            .when(is_focused, Styled::underline)
            .on_click(context.listener(|this, _, click_window, click_context| this.clear(click_window, click_context)))
            .child("Clear all");
        let filters = KindFilter::ALL.into_iter().enumerate().map(|filter| self.render_filter(filter, theme, window, context));
        let width = to_pixels(metrics.project_dialog_filter_width) * 3.0 + gap * 2.0;
        div()
            .flex_none()
            .pt(to_pixels(metrics.project_dialog_search_top))
            .pb(gap)
            .max_w(width)
            .flex()
            .flex_col()
            .gap(gap)
            .child(div().flex().items_center().justify_between().gap(gap).child(search_box).child(clear))
            .child(div().flex().gap(gap).children(filters))
    }

    /// Returns the list, or the text in its place with a thin line below it (NEWPROJ-016, NEWPROJ-046).
    fn render_list(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let message = self.dialog.read(context).form().and_then(|form| form.kinds.message());
        let place = div().flex_1().min_h_0().w_full().bg(to_color(theme.colors.card_list_fill));
        match message {
            Some(message) => {
                let gap = to_pixels(theme.metrics.project_kind_label_gap);
                let line = div().w_full().py(gap).border_b_1().border_color(to_color(theme.colors.text_dim));
                place.child(line.debug_selector(|| "project-kinds-message".to_owned()).child(message.text().to_owned()))
            }
            None => place.track_focus(&self.list_focus).child(self.list.clone()),
        }
    }
}

impl KindPageView {
    /// Returns what is beside the list: the heading, and below it the kinds used last or a sentence that says what will stand there (NEWPROJ-010, NEWPROJ-112).
    fn render_side(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let dialog = self.dialog.read(context);
        let heading = dialog.form().map_or("", |form| form.heading());
        let is_listing = dialog.form().is_some_and(|form| form.kinds.is_listing());
        let place = div().flex_1().min_h_0().w_full();
        let used = if self.has_used_kinds {
            place.track_focus(&self.used_focus).child(self.used_list.clone())
        } else {
            let sentence = "The kinds of projects that you have used stand here.";
            let message = div().debug_selector(|| "used-project-kinds-message".to_owned()).text_color(to_color(theme.colors.text_dim)).child(sentence);
            place.when(!is_listing, |empty| empty.child(message))
        };
        div().h_full().flex().flex_col().gap(to_pixels(theme.metrics.project_dialog_filter_gap)).child(dialog_heading(heading, theme)).child(used)
    }
}

impl Render for KindPageView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let margin = to_pixels(metrics.project_dialog_margin);
        let side_width = side_width(window, metrics);
        let list_width = window.viewport_size().width - margin * 3.0 - side_width;
        let rows = self.dialog.read(context).form().map_or_default(|form| form.kinds.rows().clone());
        let font = (theme.fonts.user_interface_family, to_pixels(theme.fonts.user_interface_size));
        let widest = self.description_widths.widest(&rows, font, |text| text_width(window, &theme, text));
        let row_height = if widest > description_room(list_width, metrics) { metrics.project_kind_tall_row_height } else { metrics.project_kind_row_height };
        self.list.update(context, |list, list_context| list.set_row_height(row_height, list_context));
        let main_part = div().flex_1().min_w_0().flex().flex_col().child(self.render_top(&theme, window, context)).child(self.render_list(&theme, context));
        div()
            .size_full()
            .flex()
            .gap(margin)
            .child(self.render_side(&theme, context).flex_none().w(side_width))
            .child(main_part)
            .children(self.open_filter.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Returns how wide the part beside the list is in `window`. In a narrow one the list keeps the larger share.
fn side_width(window: &Window, metrics: &ThemeMetrics) -> Pixels {
    (window.viewport_size().width * SIDE_PART).min(to_pixels(metrics.project_dialog_side_width))
}

/// Returns how much room the description of a kind has in one line of a list that is `list_width` wide. When one needs more, all rows are higher, so that only
/// those in view are ever drawn.
fn description_room(list_width: Pixels, metrics: &ThemeMetrics) -> Pixels {
    // One margin behind the text, and as much for the scroll bar.
    list_width - to_pixels(metrics.project_kind_text_left) - to_pixels(metrics.project_dialog_margin) * 2.0
}

/// Returns what the list has of each kind as text. What a person sees is drawn by [`kind_card`].
fn list_content() -> ColumnListContent<KindRows> {
    ColumnListContent {
        columns: vec![ListColumn { id: "name", heading: "Name", width: ColumnWidth::Rest, has_tooltip: false }],
        cells: |rows, position| rows.row_at(position).map(|row| ListCell::text(&row.kind.name)).into_iter().collect(),
        full_text: |_, _, _| None,
    }
}
