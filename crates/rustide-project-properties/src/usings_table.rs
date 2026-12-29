//! The [`UsingsTable`] view: the global usings on the page, with a line for a new one (PROJPROP-043).

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div,
    prelude::FluentBuilder as _,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{ActiveTheme, TextField, TextFieldEvent, dialog_text_box, dialog_text_field_style, outlined_check_box, to_color, to_pixels};
use rustide_workspace::GlobalUsing;

use crate::{
    page_usings::{ShownUsing, UsingControl},
    properties_commands::{CHANGE_USING, DELETE_USING, SHOW_IMPORTED_USINGS},
    properties_document::run_on_page,
    properties_page::PropertiesPage,
    row_view::page_button,
};

/// The most lines that are drawn. No project has as many usings by hand, and every line has boxes of its own.
const MAXIMUM_LINE_COUNT: usize = 500;

/// Where each part of the table was drawn last.
type UsingPlaces = Rc<RefCell<HashMap<UsingControl, Bounds<Pixels>>>>;

/// A box of the table.
struct UsingBox {
    /// The box.
    field: Entity<TextField>,
    /// What the table hears of it.
    _subscriptions: [Subscription; 2],
}

/// The table of the global usings of a page.
pub(crate) struct UsingsTable {
    /// The page.
    page: Entity<PropertiesPage>,
    /// The boxes in which something is typed.
    boxes: HashMap<UsingControl, UsingBox>,
    /// The focus of the check boxes.
    focuses: HashMap<UsingControl, FocusHandle>,
    /// Where all of them are.
    places: UsingPlaces,
    /// What the table follows.
    _subscriptions: [Subscription; 2],
}

/// Draws the table.
struct TableRenderer<'table> {
    /// The view.
    table: &'table UsingsTable,
    /// The theme.
    theme: &'table Theme,
    /// The window.
    window: &'table Window,
    /// The context of the view.
    context: &'table Context<'table, UsingsTable>,
}

impl UsingsTable {
    /// Creates the table of `page`.
    pub(crate) fn new(page: &Entity<PropertiesPage>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(page, |_, _, page_context| page_context.notify()),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
        ];
        Self { page: page.clone(), boxes: HashMap::new(), focuses: HashMap::new(), places: UsingPlaces::default(), _subscriptions: subscriptions }
    }

    /// Returns every part that takes the focus, in the order of Tab.
    pub(crate) fn focus_handles(&self, app: &App) -> Vec<FocusHandle> {
        self.controls(app).into_iter().filter_map(|control| self.focus_of(control, app)).collect()
    }

    /// Returns where the part is that has the focus, if one has it.
    pub(crate) fn focused_place(&self, window: &Window, app: &App) -> Option<Bounds<Pixels>> {
        let focused = self.controls(app).into_iter().find(|control| self.focus_of(*control, app).is_some_and(|focus| focus.is_focused(window)))?;
        self.places.borrow().get(&focused).copied()
    }

    /// Returns every part that can be used now, in order.
    fn controls(&self, app: &App) -> Vec<UsingControl> {
        let first = [UsingControl::NewName, UsingControl::NewAlias, UsingControl::NewStatic, UsingControl::ShowImported];
        let shown = self.page.read(app).usings().iter().enumerate().take(MAXIMUM_LINE_COUNT);
        let own = shown.filter(|(_, using)| using.can_change());
        first.into_iter().chain(own.flat_map(|(place, _)| [UsingControl::Name(place), UsingControl::Alias(place), UsingControl::Static(place)])).collect()
    }

    /// Returns the focus of `control`.
    fn focus_of(&self, control: UsingControl, app: &App) -> Option<FocusHandle> {
        self.boxes.get(&control).map(|known| known.field.focus_handle(app)).or_else(|| self.focuses.get(&control).cloned())
    }

    /// Makes what is missing for the usings of the page, lets go of what is left over, and lets the boxes follow the page (PROJPROP-035).
    fn follow_page(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let controls = self.controls(context);
        self.boxes.retain(|control, _| controls.contains(control) || control.place().is_none());
        self.focuses.retain(|control, _| controls.contains(control) || control.place().is_none());
        for control in controls {
            if !control.is_box() {
                self.focuses.entry(control).or_insert_with(|| context.focus_handle());
                continue;
            }
            if !self.boxes.contains_key(&control) {
                let created = Self::using_box(control, window, context);
                self.boxes.insert(control, created);
            }
            let Some(known) = self.boxes.get(&control) else { continue };
            let page = self.page.read(context);
            // While a change is written, the page still has the text before.
            let wanted = match page.usings_table().typed(control) {
                Some(text) => text.to_owned(),
                None if page.is_busy() && control.place().is_some() => continue,
                None => page.using_text(control),
            };
            if known.field.read(context).text() != wanted {
                known.field.update(context, |field, field_context| field.set_text(&wanted, field_context));
            }
        }
    }

    /// Returns a box for `control` (PROJPROP-030).
    fn using_box(control: UsingControl, window: &mut Window, context: &mut Context<'_, Self>) -> UsingBox {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let changed = context.subscribe(&field, move |this, changed_field, event: &TextFieldEvent, field_context| {
            let typed = changed_field.read(field_context).text().to_owned();
            this.page.update(field_context, |page, page_context| match (event, control.place()) {
                (TextFieldEvent::Changed, _) => page.note_typed_using(control, typed),
                (TextFieldEvent::Submitted(_), Some(place)) => page.accept_using(place, page_context),
                (TextFieldEvent::Submitted(_), None) => page.accept_new_using(page_context),
                (TextFieldEvent::Cancelled, _) => page.forget_typed_using(control, page_context),
            });
        });
        let focus = field.focus_handle(context);
        let left = context.on_blur(&focus, window, move |this, _, blur_context| {
            // A new one is added only when the user says so.
            if let Some(place) = control.place() {
                this.page.update(blur_context, |page, page_context| page.accept_using(place, page_context));
            }
        });
        UsingBox { field, _subscriptions: [changed, left] }
    }

    /// Checks the check box `control`, or takes its mark away.
    fn toggle(&self, control: UsingControl, context: &mut Context<'_, Self>) {
        let page = self.page.read(context);
        match control {
            UsingControl::NewStatic => self.page.update(context, PropertiesPage::toggle_new_static),
            UsingControl::ShowImported => {
                let is_shown = !page.usings_table().shows_imported;
                self.run(SHOW_IMPORTED_USINGS, CommandArguments::default().with("shown", is_shown.to_string()), context);
            }
            UsingControl::Static(place) => {
                if let Some(using) = page.usings().get(place).map(|shown| shown.using.clone()) {
                    self.run(CHANGE_USING, using_arguments(&using).with("new-static", (!using.is_static).to_string()), context);
                }
            }
            UsingControl::NewName | UsingControl::NewAlias | UsingControl::Name(_) | UsingControl::Alias(_) => {}
        }
    }

    /// Runs `command` on the page with `arguments`, and says in the status bar why it does not work.
    fn run(&self, command: CommandId, arguments: CommandArguments, context: &mut Context<'_, Self>) {
        let project = self.page.read(context).place().project.to_string_lossy().into_owned();
        context.defer(move |app| run_on_page(command, &arguments.with("project", project), app));
    }
}

/// Returns the arguments that name `using`.
fn using_arguments(using: &GlobalUsing) -> CommandArguments {
    let named = CommandArguments::default().with("using", using.name.clone());
    named.with("alias", using.alias.clone().unwrap_or_default()).with("static", using.is_static.to_string())
}

impl TableRenderer<'_> {
    /// Returns the line for a new using: its boxes, its check box and the button that adds it.
    fn render_new(&self) -> Div {
        let metrics = &self.theme.metrics;
        let labelled = |label: &'static str, control: UsingControl| {
            let text_box = self.render_box(control, metrics.project_properties_new_using_width);
            div().flex().items_center().gap(to_pixels(metrics.project_properties_gap)).child(label).child(text_box)
        };
        let add =
            page_button(self.theme, "project-using-add".to_owned(), "Add Using").on_click(self.context.listener(|this: &mut UsingsTable, _, _, context| {
                this.page.update(context, PropertiesPage::accept_new_using);
            }));
        let is_static = self.table.page.read(self.context).usings_table().is_new_static;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(to_pixels(metrics.project_properties_gap))
            .child(labelled("Using", UsingControl::NewName))
            .child(labelled("Alias", UsingControl::NewAlias))
            .child(self.render_check(UsingControl::NewStatic, is_static, "Static".into()))
            .child(add)
    }

    /// Returns the table with its heading and the lines of `shown`, each with its place.
    fn render_lines(&self, shown: &[(usize, ShownUsing)]) -> Div {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let gap = to_pixels(metrics.project_properties_gap);
        let border = to_color(colors.project_properties_box_border);
        let cell = |width: LogicalPixels, text: &'static str| div().flex_none().w(to_pixels(width)).child(text);
        let heading = div()
            .debug_selector(|| "project-using-heading".to_owned())
            .flex()
            .items_center()
            .h(to_pixels(metrics.project_properties_using_row_height))
            .px(gap)
            .gap(to_pixels(metrics.project_properties_using_gap))
            .border_b_1()
            .border_color(border)
            .child(cell(metrics.project_properties_using_width, "Using Includes"))
            .child(cell(metrics.project_properties_using_alias_width, "Alias"))
            .child(div().child("Static"));
        div()
            .debug_selector(|| "project-using-table".to_owned())
            .w_full()
            .flex()
            .flex_col()
            .border_1()
            .border_color(border)
            .child(heading)
            .children(shown.iter().map(|(place, using)| self.render_line(*place, using)))
    }

    /// Returns the line of `shown`, which is at `place`. One that the table cannot change is dimmed and has no button.
    fn render_line(&self, place: usize, shown: &ShownUsing) -> Div {
        let metrics = &self.theme.metrics;
        let using = &shown.using;
        let (name_width, alias_width) = (metrics.project_properties_using_width, metrics.project_properties_using_alias_width);
        let line = div()
            .debug_selector(move || format!("project-using-{place}"))
            .flex()
            .items_center()
            .min_h(to_pixels(metrics.project_properties_using_row_height))
            .px(to_pixels(metrics.project_properties_gap))
            .gap(to_pixels(metrics.project_properties_using_gap));
        let word: SharedString = if using.is_static { "True".into() } else { "False".into() };
        if !shown.can_change() {
            let color = to_color(self.theme.colors.text_disabled);
            let note = shown.note().map(|text| div().child(text));
            return line
                .text_color(color)
                .child(self.render_fixed(&using.name, name_width))
                .child(self.render_fixed(using.alias.as_deref().unwrap_or_default(), alias_width))
                .child(self.render_mark(using.is_static, word, true))
                .children(note);
        }
        let removed = using_arguments(using);
        let delete = page_button(self.theme, format!("project-using-delete-{place}"), "Delete")
            .on_click(self.context.listener(move |this: &mut UsingsTable, _, _, context| this.run(DELETE_USING, removed.clone(), context)));
        line.child(self.render_box(UsingControl::Name(place), name_width))
            .child(self.render_box(UsingControl::Alias(place), alias_width))
            .child(self.render_check(UsingControl::Static(place), using.is_static, word))
            .child(delete)
    }

    /// Returns the frame of a box, `width` wide.
    fn box_frame(&self, width: LogicalPixels) -> Div {
        div().relative().flex_none().w(to_pixels(width)).h(to_pixels(self.theme.metrics.project_properties_text_box_height))
    }

    /// Returns a box that shows `text` and takes none.
    fn render_fixed(&self, text: &str, width: LogicalPixels) -> Div {
        self.box_frame(width)
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .px(to_pixels(self.theme.metrics.dialog_text_box_text_inset))
            .border_1()
            .border_color(to_color(self.theme.colors.project_properties_box_border))
            .child(text.to_owned())
    }

    /// Returns the box `control`, `width` wide.
    fn render_box(&self, control: UsingControl, width: LogicalPixels) -> Div {
        let colors = &self.theme.colors;
        let area = self.box_frame(width).debug_selector(move || control.selector());
        let Some(known) = self.table.boxes.get(&control) else { return area };
        let is_focused = known.field.focus_handle(self.context).is_focused(self.window);
        let border = if is_focused { colors.focus_outline } else { colors.project_properties_box_border };
        let text_box = dialog_text_box(&known.field, "".into(), self.window, self.context)
            .h_full()
            .bg(to_color(colors.project_properties_box_fill))
            .border_color(to_color(border));
        area.child(text_box).child(self.note_place(control))
    }

    /// Returns a check mark in its box with `label`, dimmed when it `is_fixed`.
    fn render_mark(&self, is_on: bool, label: SharedString, is_fixed: bool) -> Div {
        let (colors, size) = (&self.theme.colors, self.theme.metrics.options_check_box_size);
        let (outline, mark) =
            if is_fixed { (colors.text_disabled, colors.text_disabled) } else { (colors.dialog_check_box_outline, colors.dialog_check_box_mark) };
        let square = outlined_check_box(is_on, "project-using-mark", (size, size), outline, mark);
        div().relative().flex().items_center().gap(to_pixels(self.theme.metrics.project_properties_gap)).child(square).child(label)
    }

    /// Returns the check box `control` with `label`, which a click and Space change.
    fn render_check(&self, control: UsingControl, is_on: bool, label: SharedString) -> AnyElement {
        let focus = self.table.focuses.get(&control).cloned();
        let is_focused = focus.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let press = self.context.listener(move |this: &mut UsingsTable, event: &KeyDownEvent, _, context| {
            if event.keystroke.key == "space" {
                this.toggle(control, context);
                context.stop_propagation();
            }
        });
        self.render_mark(is_on, label, false)
            .id(ElementId::Name(control.selector().into()))
            .debug_selector(move || control.selector())
            .cursor_pointer()
            .border_1()
            .border_color(if is_focused { to_color(self.theme.colors.focus_outline) } else { gpui::transparent_black() })
            .child(self.note_place(control))
            .when_some(focus, |usable, handle| usable.track_focus(&handle))
            .on_key_down(press)
            .on_click(self.context.listener(move |this: &mut UsingsTable, _, _, context| this.toggle(control, context)))
            .into_any_element()
    }

    /// Returns an element that notes where `control` is.
    fn note_place(&self, control: UsingControl) -> impl IntoElement + use<> {
        let places = Rc::clone(&self.table.places);
        let note = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            places.borrow_mut().insert(control, bounds);
        };
        canvas(note, |_, (), _, _| {}).absolute().inset_0()
    }
}

impl Render for UsingsTable {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.follow_page(window, context);
        let theme = ActiveTheme::of(context);
        let page = self.page.read(context);
        let shows_imported = page.usings_table().shows_imported;
        let shown: Vec<(usize, ShownUsing)> =
            page.usings().iter().cloned().enumerate().filter(|(_, using)| shows_imported || using.is_own()).take(MAXIMUM_LINE_COUNT).collect();
        let hidden_count = page.usings().len().saturating_sub(MAXIMUM_LINE_COUNT);
        let renderer = TableRenderer { table: self, theme: &theme, window, context };
        div()
            .debug_selector(|| "project-usings".to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(to_pixels(theme.metrics.project_properties_gap))
            .child(renderer.render_new())
            .child(div().flex().child(renderer.render_check(UsingControl::ShowImported, shows_imported, "Show imported usings".into())))
            .child(renderer.render_lines(&shown))
            .when(hidden_count > 0, |table| table.child(format!("Of all usings, {hidden_count} more are not shown here.")))
    }
}
