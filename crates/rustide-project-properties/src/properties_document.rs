//! The [`PropertiesDocument`] view.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas,
    div, point, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, MenuCommandRow, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentView, KeyboardLoss, ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent, StatusMessage, TextField, TextFieldEvent,
    UndoDirection, dialog_text_field_style, icon, is_context_menu_key, move_focus, scroll_into_view, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    navigation_view::render_navigation,
    page_content::{CellPlace, PropertyCell, ShownRow},
    properties_commands::{OPEN_PROJECT_FILE, RESET, SEARCH, SET, UNIFY, VARY},
    properties_page::PropertiesPage,
    property_row::{PropertyRow, RowControl},
    row_view::RowRenderer,
    usings_table::UsingsTable,
};

/// What the empty search box says.
const SEARCH_EXAMPLE: &str = "Search properties";

/// A control of the page: the value of a row.
pub(crate) type ControlKey = (&'static str, CellPlace);

/// Where each control was drawn last.
pub(crate) type ControlPlaces = Rc<RefCell<HashMap<ControlKey, Bounds<Pixels>>>>;

/// How far below the beginning of the settings each section stands, by the names of its category and its own.
type SectionPlaces = Rc<RefCell<HashMap<SectionName, Pixels>>>;

/// The names of a category and of a section in it.
pub(crate) type SectionName = (&'static str, &'static str);

/// The box in which a value is typed.
struct TypedValue {
    /// The box.
    field: Entity<TextField>,
    /// Tells when the user leaves it.
    loss: KeyboardLoss,
    /// What the view hears of it.
    _subscription: Subscription,
}

/// The page with the properties of a project in the tabs of the editor (PROJPROP-002). What it shows belongs to its [`PropertiesPage`].
pub(crate) struct PropertiesDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// The name of the project.
    title: SharedString,
    /// What is shown.
    page: Entity<PropertiesPage>,
    /// The page itself, which has the focus when it opens.
    focus: FocusHandle,
    /// The search box.
    search: Entity<TextField>,
    /// The boxes in which values are typed.
    fields: HashMap<ControlKey, TypedValue>,
    /// The focus of the lists and check boxes.
    focuses: HashMap<ControlKey, FocusHandle>,
    /// The table of the global usings, whose controls are its own.
    usings: Entity<UsingsTable>,
    /// Where the controls are.
    places: ControlPlaces,
    /// How far the settings are scrolled.
    scroll: ScrollHandle,
    /// Their scroll bar.
    scroll_bar: ListScrollBar,
    /// Where the sections are.
    sections: SectionPlaces,
    /// The number of the last request to scroll that was followed.
    followed_request: u64,
    /// The section of the row in the navigation that was clicked last, and whether that was the row of its category (PROJPROP-004).
    clicked: Option<(SectionName, bool)>,
    /// The open list or menu.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// The names of the changes that can be taken back, and of those that can be made again, the next one last (PROJPROP-031).
    steps: [Vec<SharedString>; 2],
    /// Grows with each change of these.
    step_version: u64,
    /// What the view follows.
    _subscriptions: [Subscription; 3],
}

impl PropertiesDocument {
    /// Creates the view of `page`.
    pub(crate) fn new(page: &Entity<PropertiesPage>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let search = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.subscribe(&search, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => {
                    let text = field.read(field_context).text().to_owned();
                    this.run(SEARCH, CommandArguments::default().with("text", text), field_context);
                }
                TextFieldEvent::Submitted(_) => {}
                TextFieldEvent::Cancelled => this.run(SEARCH, CommandArguments::default(), field_context),
            }),
            context.observe(page, |this, observed, page_context| {
                let shown = observed.read(page_context);
                // The document well asks for the steps without a way to the page.
                this.steps = [UndoDirection::Undo, UndoDirection::Redo].map(|direction| {
                    let free = shown.step_count(direction);
                    shown.steps(direction).iter().take(free).map(|step| step.name.clone()).collect()
                });
                this.step_version = shown.step_version();
                page_context.notify();
            }),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
        ];
        let usings = context.new(|table_context| UsingsTable::new(page, table_context));
        let shown = page.read(context);
        Self {
            path: shown.place().id.clone(),
            title: shown.title().into(),
            page: page.clone(),
            focus: context.focus_handle(),
            search,
            fields: HashMap::new(),
            focuses: HashMap::new(),
            usings,
            places: ControlPlaces::default(),
            scroll: ScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            sections: SectionPlaces::default(),
            followed_request: 0,
            clicked: None,
            popup: None,
            steps: [Vec::new(), Vec::new()],
            step_version: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Returns what is shown.
    pub(crate) const fn page(&self) -> &Entity<PropertiesPage> {
        &self.page
    }

    /// Returns the table of the global usings.
    pub(crate) const fn usings(&self) -> &Entity<UsingsTable> {
        &self.usings
    }

    /// Returns where the controls are noted.
    pub(crate) const fn places(&self) -> &ControlPlaces {
        &self.places
    }

    /// Returns the box in which the value `key` is typed.
    pub(crate) fn field(&self, key: &ControlKey) -> Option<&Entity<TextField>> {
        self.fields.get(key).map(|typed| &typed.field)
    }

    /// Returns the focus of the control `key`.
    pub(crate) fn control_focus(&self, key: &ControlKey, app: &App) -> Option<FocusHandle> {
        self.fields.get(key).map(|typed| typed.field.focus_handle(app)).or_else(|| self.focuses.get(key).cloned())
    }

    /// Runs `command` on this page with `arguments`, and says in the status bar why it does not work.
    pub(crate) fn run(&self, command: CommandId, arguments: CommandArguments, context: &mut Context<'_, Self>) {
        let project = self.page.read(context).place().project.to_string_lossy().into_owned();
        // The page may be changed by the event that this is a part of, so it runs afterwards.
        context.defer(move |app| run_on_page(command, &arguments.with("project", project), app));
    }

    /// Remembers that the row of `section` in the navigation was clicked, or that of its category when `is_category`.
    pub(crate) fn note_click(&mut self, section: SectionName, is_category: bool, context: &mut Context<'_, Self>) {
        self.clicked = Some((section, is_category));
        context.notify();
    }

    /// Makes a box for each value that is typed, and a focus for each other control, and lets the boxes follow the page (PROJPROP-035).
    fn follow_page(&mut self, rows: &[ShownRow], window: &mut Window, context: &mut Context<'_, Self>) {
        let search = self.page.read(context).query().to_owned();
        if self.search.read(context).text() != search {
            self.search.update(context, |field, field_context| field.set_text(&search, field_context));
        }
        for shown in rows {
            for cell in &shown.cells {
                let key = (shown.row.id, cell.place.clone());
                if !is_typed(shown.row) {
                    self.focuses.entry(key).or_insert_with(|| context.focus_handle());
                    continue;
                }
                let typed = self.fields.entry(key.clone()).or_insert_with(|| Self::typed_value(shown.row, cell, context));
                let (row, left_place, focus) = (shown.row, cell.place.clone(), typed.field.focus_handle(context));
                typed.loss.follow(&focus, window, context, move |this, left_context| {
                    this.page.update(left_context, |page, page_context| page.accept(row.id, &left_place, page_context));
                });
                self.follow_value(shown, cell, &key, context);
            }
        }
    }

    /// Shows the value `cell` of `shown` in its box, unless the user is typing there.
    fn follow_value(&self, shown: &ShownRow, cell: &PropertyCell, key: &ControlKey, context: &mut Context<'_, Self>) {
        let Some(typed) = self.fields.get(key) else { return };
        let page = self.page.read(context);
        // While a change is written, the page still has the value before.
        let wanted = match page.typed(shown.row, &cell.place) {
            Some(text) => text.to_owned(),
            None if page.is_busy() => return,
            None => box_text(shown.row, cell),
        };
        let is_enabled = shown.lock.is_none();
        let field = typed.field.read(context);
        if field.text() != wanted || field.is_enabled() != is_enabled {
            typed.field.update(context, |changed, field_context| {
                changed.set_enabled(is_enabled, field_context);
                if changed.text() != wanted {
                    changed.set_text(&wanted, field_context);
                }
            });
        }
    }

    /// Returns a box for the value `cell` of `row` (PROJPROP-030).
    fn typed_value(row: &'static PropertyRow, cell: &PropertyCell, context: &mut Context<'_, Self>) -> TypedValue {
        let style = dialog_text_field_style(context);
        let text = box_text(row, cell);
        let has_several_lines = row.control == RowControl::SeveralLines;
        let field = context.new(|field_context| {
            let field =
                if has_several_lines { TextField::with_several_lines(&text, style, field_context) } else { TextField::new(&text, style, field_context) };
            field.keeping_focus()
        });
        let place = cell.place.clone();
        let changed = context.subscribe(&field, move |this, changed_field, event: &TextFieldEvent, field_context| {
            let typed = changed_field.read(field_context).text().to_owned();
            this.page.update(field_context, |page, page_context| match event {
                TextFieldEvent::Changed => page.note_typed(row, place.clone(), typed),
                TextFieldEvent::Submitted(_) => page.accept(row.id, &place, page_context),
                TextFieldEvent::Cancelled => {
                    page.forget_typed(row, &place);
                    page_context.notify();
                }
            });
        });
        TypedValue { field, loss: KeyboardLoss::default(), _subscription: changed }
    }

    /// Returns the section at the top of the settings now (PROJPROP-004).
    fn section_at_top(&self, rows: &[ShownRow]) -> Option<SectionName> {
        let scrolled = -self.scroll.offset().y;
        let sections = self.sections.borrow();
        let is_above = |name: &SectionName| sections.get(name).is_some_and(|top| *top <= scrolled + px(1.0));
        section_names(rows).into_iter().rev().find(is_above).or_else(|| section_names(rows).first().copied())
    }

    /// Scrolls to the section that the page was asked for last, once it is known where it is.
    fn follow_request(&mut self, rows: &[ShownRow], window: &Window, context: &Context<'_, Self>) {
        let Some(request) = self.page.read(context).section().filter(|request| request.number > self.followed_request) else { return };
        let name = (request.category, request.section);
        let top = if section_names(rows).first() == Some(&name) { Some(px(0.0)) } else { self.sections.borrow().get(&name).copied() };
        if let Some(top) = top {
            self.scroll.set_offset(point(self.scroll.offset().x, -top));
            self.followed_request = request.number;
        } else {
            // It is laid out now for the first time.
            let view = context.weak_entity();
            window.on_next_frame(move |_, frame_app| {
                if view.update(frame_app, |_, view_context| view_context.notify()).is_err() {
                    tracing::debug!("the page is gone");
                }
            });
        }
    }

    /// Opens the list of the value `key` below its box, with the entry that holds marked.
    pub(crate) fn open_list(&mut self, key: &ControlKey, window: &mut Window, context: &mut Context<'_, Self>) {
        let page = self.page.read(context);
        let Ok(shown) = page.row(key.0) else { return };
        let Some(cell) = shown.cell(&key.1).filter(|_| shown.lock.is_none()) else { return };
        let value = if cell.effective().is_empty() { shown.row.when_empty.unwrap_or_default() } else { cell.effective() };
        let project = page.place().project.to_string_lossy().into_owned();
        let choices: Vec<MenuChoice> = page
            .choices(shown.row)
            .into_iter()
            .map(|(choice, label)| MenuChoice {
                label: label.into(),
                is_checked: choice.eq_ignore_ascii_case(value),
                command: SET,
                arguments: value_arguments(key).with("value", choice).with("project", project.clone()),
            })
            .collect();
        let Some(place) = self.places.borrow().get(key).copied() else { return };
        let origin = point(place.left(), place.bottom());
        let popup =
            context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(place.size.width, "project-property-choice"));
        self.show_popup(popup, context);
    }

    /// Opens the menu of the row `id` at `origin` (PROJPROP-024).
    pub(crate) fn open_menu(&mut self, id: &str, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let page = self.page.read(context);
        let Ok(shown) = page.row(id) else { return };
        let items = gear_menu(shown, &page.place().project.to_string_lossy());
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        self.show_popup(popup, context);
    }

    /// Shows `popup` until it closes.
    fn show_popup(&mut self, popup: Entity<MenuPopup>, context: &mut Context<'_, Self>) {
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.popup = None;
                popup_context.notify();
            }
        });
        self.popup = Some((popup, subscription));
        context.notify();
    }

    /// Returns every control of the page in the order of Tab: the search box first. That and those of the table of global usings have no key.
    fn controls(&self, app: &App) -> Vec<(Option<ControlKey>, FocusHandle)> {
        let mut controls = vec![(None, self.search.focus_handle(app))];
        for shown in self.page.read(app).shown_rows().filter(|shown| shown.lock.is_none()) {
            if shown.row.control == RowControl::Usings {
                controls.extend(self.usings.read(app).focus_handles(app).into_iter().map(|focus| (None, focus)));
                continue;
            }
            let keys = shown.cells.iter().map(|cell| (shown.row.id, cell.place.clone()));
            controls.extend(keys.filter_map(|key| self.control_focus(&key, app).map(|focus| (Some(key), focus))));
        }
        controls
    }

    /// Does what the key of `event` says to the page: Tab goes on to the next control, the keys of a control change it, and the menu key opens the menu of the
    /// row (PROJPROP-023, PROJPROP-024). An open list keeps its own keys.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.popup.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let controls = self.controls(context);
        let focused = controls.iter().find(|(_, focus)| focus.is_focused(window)).and_then(|(key, _)| key.clone());
        if event.keystroke.key == "tab" && !modifiers.control && !modifiers.alt && !modifiers.platform {
            let handles: Vec<FocusHandle> = controls.iter().map(|(_, focus)| focus.clone()).collect();
            move_focus(&handles, !modifiers.shift, window, context);
            let next = controls.into_iter().find(|(_, focus)| focus.is_focused(window)).and_then(|(key, _)| key);
            let of_row = next.and_then(|key| self.places.borrow().get(&key).copied());
            if let Some(place) = of_row.or_else(|| self.usings.read(context).focused_place(window, context)) {
                scroll_into_view(&self.scroll, place);
            }
            context.notify();
            context.stop_propagation();
            return;
        }
        let Some(key) = focused else { return };
        if is_context_menu_key(&event.keystroke) {
            let origin = self.places.borrow().get(&key).map(Bounds::bottom_left);
            if let Some(origin) = origin {
                self.open_menu(key.0, origin, window, context);
                context.stop_propagation();
            }
            return;
        }
        if self.press_control(&key, event, window, context) {
            context.stop_propagation();
        }
    }

    /// Does what the key of `event` says to the control `key`, and returns whether it says anything there.
    fn press_control(&mut self, key: &ControlKey, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let page = self.page.read(context);
        let Ok(shown) = page.row(key.0) else { return false };
        let pressed = event.keystroke.key.as_str();
        match shown.row.control {
            RowControl::List(_) | RowControl::StartupObjects if matches!(pressed, "space" | "enter" | "down" | "f4") => self.open_list(key, window, context),
            RowControl::Check { .. } if pressed == "space" => {
                let is_on = shown.cell(&key.1).is_some_and(|cell| is_checked(shown.row, cell));
                self.run(SET, value_arguments(key).with("value", (!is_on).to_string()), context);
            }
            // The box with one line tells of Esc itself.
            RowControl::SeveralLines if pressed == "escape" => {
                let row = shown.row;
                self.page.update(context, |changed, page_context| {
                    changed.forget_typed(row, &key.1);
                    page_context.notify();
                });
            }
            RowControl::List(_)
            | RowControl::StartupObjects
            | RowControl::Check { .. }
            | RowControl::SeveralLines
            | RowControl::Text
            | RowControl::Browse(_)
            | RowControl::Symbols
            | RowControl::Usings => return false,
        }
        true
    }

    /// Returns the search box, over the whole width (PROJPROP-002). Its magnifier is a cross while there is a text, which ends the search (PROJPROP-011).
    fn render_search(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_searching = !self.page.read(context).query().is_empty();
        let is_focused = self.search.focus_handle(context).is_focused(window);
        let border = if is_focused { colors.focus_outline } else { colors.project_properties_box_border };
        let example = (!is_searching)
            .then(|| div().absolute().left(to_pixels(metrics.project_properties_gap)).text_color(to_color(colors.text_dim)).child(SEARCH_EXAMPLE));
        let glyph = div()
            .id("project-properties-search-glyph")
            .debug_selector(|| "project-properties-search-glyph".to_owned())
            .flex_none()
            .px(to_pixels(theme.metrics.project_properties_gap));
        let glyph = if is_searching {
            let ending = context.listener(|this, _, _, click_context| this.run(SEARCH, CommandArguments::default(), click_context));
            glyph.child(icon("close", window)).cursor_pointer().on_click(ending)
        } else {
            glyph.child(icon("search", window))
        };
        div()
            .debug_selector(|| "project-properties-search".to_owned())
            .relative()
            .flex_none()
            .h(to_pixels(metrics.project_properties_search_height))
            .m(to_pixels(metrics.project_properties_margin))
            .flex()
            .items_center()
            .bg(to_color(colors.project_properties_search_fill))
            .border_1()
            .border_color(to_color(border))
            .children(example)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(to_pixels(theme.metrics.project_properties_gap))
                    .line_height(to_pixels(metrics.search_box_caret_height))
                    .child(self.search.clone()),
            )
            .child(glyph)
    }

    /// Returns the sentence that stands in the middle in place of the rows, with a way to the file when that cannot be read (PROJPROP-011).
    fn render_message(&self, message: String, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let opening = self.page.read(context).is_broken().then(|| {
            div()
                .id("project-properties-open-file")
                .debug_selector(|| "project-properties-open-file".to_owned())
                .cursor_pointer()
                .hover(gpui::Styled::underline)
                .text_color(to_color(theme.colors.link_text))
                .child("Open the project file")
                .on_click(context.listener(|this, _, _, click_context| this.run(OPEN_PROJECT_FILE, CommandArguments::default(), click_context)))
        });
        div()
            .debug_selector(|| "project-properties-message".to_owned())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(to_pixels(theme.metrics.project_properties_gap))
            .child(message)
            .children(opening)
            .into_any_element()
    }

    /// Returns the settings: every category below the one before (PROJPROP-003).
    fn render_settings(&self, rows: &[ShownRow], theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let renderer = RowRenderer { document: self, theme, window, context };
        let mut settings = div().flex().flex_col().w_full().pr(to_pixels(metrics.project_properties_margin));
        let mut category = None;
        for name in section_names(rows) {
            let of_section = rows.iter().filter(|shown| (shown.category, shown.section) == name);
            let is_first = category != Some(name.0);
            if is_first {
                settings = settings.child(render_heading(name.0, theme));
            }
            category = Some(name.0);
            let section = div()
                .relative()
                .flex()
                .py(to_pixels(theme.metrics.project_properties_gap))
                .when(!is_first, |later| later.border_t_1().border_color(to_color(theme.colors.project_properties_line)))
                .child(self.note_section(name, is_first, theme))
                .child(div().flex_none().w(to_pixels(metrics.project_properties_rows_start)).child(name.1))
                .child(div().flex_1().min_w_0().flex().flex_col().children(of_section.map(|shown| renderer.render(shown))));
            settings = settings.child(section);
        }
        // The last section can be scrolled to the top too (PROJPROP-005).
        let rest = self.scroll.bounds().size.height - to_pixels(metrics.project_properties_row_height);
        settings.child(div().debug_selector(|| "project-properties-end".to_owned()).flex_none().h(rest.max(px(0.0)))).into_any_element()
    }

    /// Returns an element without content that notes where the section `name` begins. The first one of a category begins with the heading of that.
    fn note_section(&self, name: SectionName, is_first: bool, theme: &Theme) -> impl IntoElement + use<> {
        let (sections, scroll) = (Rc::clone(&self.sections), self.scroll.clone());
        let heading = if is_first { to_pixels(theme.metrics.project_properties_heading_height) } else { px(0.0) };
        let note = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            let top = bounds.top() - scroll.bounds().top() - scroll.offset().y - heading;
            sections.borrow_mut().insert(name, top);
        };
        canvas(note, |_, (), _, _| {}).absolute().inset_0()
    }

    /// Returns the scroll bar of the settings.
    const fn scroll_bar_of(this: &mut Self) -> &mut ListScrollBar {
        &mut this.scroll_bar
    }
}

/// Returns the place of `direction` in [`PropertiesDocument::steps`].
const fn direction_index(direction: UndoDirection) -> usize {
    match direction {
        UndoDirection::Undo => 0,
        UndoDirection::Redo => 1,
    }
}

/// Runs `command` with `arguments`, and says in the status bar why it does not work.
pub(crate) fn run_on_page(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    match CommandDispatcher::run(command, arguments, app) {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => StatusMessage::set(app, message),
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => {}
        CommandOutcome::Unknown => tracing::warn!(%command, "a command of the project properties is not registered"),
    }
}

/// Returns the arguments that name the value `key`.
pub(crate) fn value_arguments(key: &ControlKey) -> CommandArguments {
    let mut arguments = CommandArguments::default().with("property", key.0);
    if let Some(configuration) = &key.1.configuration {
        arguments = arguments.with("configuration", configuration.clone());
    }
    if let Some(platform) = &key.1.platform {
        arguments = arguments.with("platform", platform.clone());
    }
    arguments
}

/// Returns whether the check box of `row` is checked for `cell`.
pub(crate) fn is_checked(row: &PropertyRow, cell: &PropertyCell) -> bool {
    let RowControl::Check { on, .. } = row.control else { return false };
    let value = cell.effective().trim();
    value.eq_ignore_ascii_case(on) || value.eq_ignore_ascii_case("true")
}

/// Returns whether a value of `row` is typed.
const fn is_typed(row: &PropertyRow) -> bool {
    match row.control {
        RowControl::Text | RowControl::SeveralLines | RowControl::Browse(_) | RowControl::Symbols => true,
        RowControl::List(_) | RowControl::StartupObjects | RowControl::Check { .. } | RowControl::Usings => false,
    }
}

/// Returns what stands in the box of `row` for `cell` while nothing is typed: the value. The box for symbols is for one more and empty.
fn box_text(row: &PropertyRow, cell: &PropertyCell) -> String {
    if row.control == RowControl::Symbols { String::new() } else { cell.written.clone() }
}

/// Returns the rows of the menu behind the gear of `shown` (PROJPROP-024), for the page of `project`.
fn gear_menu(shown: &ShownRow, project: &str) -> Vec<MenuItem> {
    let row = |command: CommandId| MenuCommandRow::new(command).with_argument("property", shown.row.id).with_argument("project", project);
    let can_vary = shown.can_vary();
    vec![
        MenuItem::CommandRow(
            row(UNIFY).with_label("Use the same value across all configurations").with_check_mark(!shown.variation.is_any()).available_when(can_vary),
        ),
        MenuItem::Separator,
        MenuItem::CommandRow(
            row(VARY)
                .with_argument("by", "configuration")
                .with_label("Vary value by Configuration")
                .with_check_mark(shown.variation.by_configuration)
                .available_when(can_vary),
        ),
        MenuItem::CommandRow(
            row(VARY)
                .with_argument("by", "platform")
                .with_label("Vary value by Platform")
                .with_check_mark(shown.variation.by_platform)
                .available_when(can_vary && shown.can_vary_by_platform),
        ),
        MenuItem::Separator,
        MenuItem::CommandRow(row(RESET).with_label("Reset property to default value").available_when(shown.can_be_reset())),
    ]
}

/// Returns the names of the sections of `rows`, each once, in order.
pub(crate) fn section_names(rows: &[ShownRow]) -> Vec<SectionName> {
    let mut names: Vec<SectionName> = rows.iter().map(|shown| (shown.category, shown.section)).collect();
    names.dedup();
    names
}

/// Returns how many of `rows` each section has.
pub(crate) fn section_counts(rows: &[ShownRow]) -> BTreeMap<SectionName, usize> {
    let mut counts = BTreeMap::new();
    for shown in rows {
        let count: &mut usize = counts.entry((shown.category, shown.section)).or_default();
        *count = count.saturating_add(1);
    }
    counts
}

/// Returns the large heading of the category `name` with the line below it.
fn render_heading(name: &'static str, theme: &Theme) -> Div {
    div()
        .debug_selector(move || format!("project-properties-heading-{name}"))
        .flex_none()
        .h(to_pixels(theme.metrics.project_properties_heading_height))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(to_color(theme.colors.project_properties_line))
        .text_size(to_pixels(theme.fonts.dialog_subheading_size))
        .child(name)
}

impl Focusable for PropertiesDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DocumentView for PropertiesDocument {
    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        "wrench"
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        // Every change is written at once (PROJPROP-031).
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "project-properties" })
    }

    fn step_count(&self, direction: UndoDirection) -> usize {
        self.steps.get(direction_index(direction)).map_or(0, Vec::len)
    }

    fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        let names = self.steps.get(direction_index(direction));
        names.map_or_default(|known| known.iter().rev().skip(range.start).take(range.len()).cloned().collect())
    }

    fn step_version(&self) -> u64 {
        self.step_version
    }

    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page.update(context, |page, page_context| page.take_steps(direction, count, page_context))
    }
}

impl Render for PropertiesDocument {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let rows: Vec<ShownRow> = self.page.read(context).shown_rows().cloned().collect();
        self.follow_page(&rows, window, context);
        self.follow_request(&rows, window, context);
        let at_top = self.section_at_top(&rows);
        // The background of the clicked row goes when its section is left.
        if self.clicked.is_some_and(|(section, _)| Some(section) != at_top)
            && self.page.read(context).section().is_none_or(|request| request.number == self.followed_request)
        {
            self.clicked = None;
        }
        let theme = ActiveTheme::of(context);
        let page = self.page.read(context);
        let is_searching = !page.query().is_empty();
        let is_bar_drawn = self.scroll_bar.is_needed(&self.scroll);
        let body = page.message().map_or_else(
            || {
                let settings = self.render_settings(&rows, &theme, window, context);
                let scrolled = div()
                    .id("project-properties-settings")
                    .debug_selector(|| "project-properties-settings".to_owned())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(settings);
                let bar = is_bar_drawn.then(|| self.scroll_bar.render(&self.scroll, "project-properties-scroll-bar", Self::scroll_bar_of, &theme, context));
                let navigation = render_navigation(&rows, (at_top, self.clicked, is_searching), &theme, context);
                div().size_full().flex().child(navigation).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .child(scrolled)
                        .child(self.scroll_bar.keep_in_step(&self.scroll, is_bar_drawn, context))
                        .children(bar),
                )
            },
            |message| div().size_full().child(self.render_message(message, &theme, context)),
        );
        let problem = page.evaluation_problem().map(|text| {
            let line = div().debug_selector(|| "project-properties-evaluation-problem".to_owned()).flex_none();
            line.px(to_pixels(theme.metrics.project_properties_margin)).text_color(to_color(theme.colors.text_secondary)).child(text.to_owned())
        });
        div()
            .id("project-properties")
            .debug_selector(|| "project-properties".to_owned())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.editor_surface))
            .text_color(to_color(theme.colors.text_primary))
            .on_key_down(context.listener(Self::press_key))
            .child(self.render_search(&theme, window, context))
            .children(problem)
            .child(div().flex_1().min_h_0().child(body))
            .children(self.popup.as_ref().map(|(popup, _)| popup.clone()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/properties_document.rs"]
mod tests;
