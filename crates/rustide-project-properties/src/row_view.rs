//! The drawing of a row of the page: [`RowRenderer`] (PROJPROP-020 to PROJPROP-024).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, Focusable as _, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Stateful, StatefulInteractiveElement as _, Styled as _, StyledText, Window, canvas, div, prelude::FluentBuilder as _,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    TooltipView, dialog_drop_down_box, dialog_text_box, icon_of_size, matches_ignoring_capitals, outlined_check_box, to_color, to_pixels,
};

use crate::{
    page_content::{PropertyCell, ShownRow},
    properties_commands::{BROWSE, OPEN_PROJECT_FILE, SET, SHOW_DOCUMENTATION},
    properties_document::{ControlKey, PropertiesDocument, is_checked, value_arguments},
    properties_page::shown_label,
    property_row::RowControl,
};

/// Draws the rows of a page.
pub(crate) struct RowRenderer<'page> {
    /// The view.
    pub(crate) document: &'page PropertiesDocument,
    /// The theme.
    pub(crate) theme: &'page Theme,
    /// The window.
    pub(crate) window: &'page Window,
    /// The context of the view.
    pub(crate) context: &'page Context<'page, PropertiesDocument>,
}

impl RowRenderer<'_> {
    /// Returns the row `shown`: its gear, its name, its description and its controls.
    pub(crate) fn render(&self, shown: &ShownRow) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let id = shown.row.id;
        let name = format!("project-property-{id}");
        let has_focus = shown.cells.iter().any(|cell| {
            let focus = self.document.control_focus(&(id, cell.place.clone()), self.context);
            focus.is_some_and(|handle| handle.is_focused(self.window))
        });
        let hover = to_color(colors.project_properties_row_hover_fill);
        let bar = if shown.cells.iter().any(|cell| cell.is_set) { to_color(colors.project_properties_set_bar) } else { gpui::transparent_black() };
        let content = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(to_pixels(self.theme.metrics.project_properties_line_gap))
            .border_l(to_pixels(metrics.project_properties_set_bar_width))
            .border_color(bar)
            .pl(to_pixels(metrics.project_properties_box_indent))
            .child(self.render_name(shown))
            .when(!matches!(shown.row.control, RowControl::Check { .. }) || shown.variation.is_any(), |row| row.child(self.render_description(shown)))
            .children(shown.cells.iter().map(|cell| self.render_cell(shown, cell)))
            .children(shown.lock.as_ref().map(|text| self.render_note(id, text).child(self.render_link_to_file(id))))
            .children(shown.note.as_ref().map(|text| self.render_note(id, text)))
            .children(self.render_problem(id));
        let menu = self.context.listener(move |this: &mut PropertiesDocument, event: &MouseDownEvent, window, context| {
            this.open_menu(id, event.position, window, context);
        });
        div()
            .id(ElementId::Name(name.clone().into()))
            .debug_selector({
                let selector = name.clone();
                move || selector
            })
            .group(name.clone())
            .flex()
            .py(to_pixels(self.theme.metrics.project_properties_line_gap))
            .hover(move |style| style.bg(hover))
            .when(has_focus, |row| row.bg(hover))
            .on_mouse_down(MouseButton::Right, menu)
            .child(self.render_gear(id, &name, has_focus))
            .child(content)
            .into_any_element()
    }

    /// Returns the gear of the row `id`, whose element is called `group`. It is seen under the pointer and with the focus (PROJPROP-023).
    fn render_gear(&self, id: &'static str, group: &str, has_focus: bool) -> AnyElement {
        let size = self.theme.metrics.project_properties_gear_size;
        let menu = self.context.listener(move |this: &mut PropertiesDocument, event: &gpui::ClickEvent, window, context| {
            this.open_menu(id, event.position(), window, context);
        });
        div()
            .id(ElementId::Name(format!("project-property-gear-{id}").into()))
            .debug_selector(move || format!("project-property-gear-{id}"))
            .flex_none()
            .w(to_pixels(size) + to_pixels(self.theme.metrics.project_properties_gap))
            .pt(to_pixels(self.theme.metrics.project_properties_line_gap))
            .cursor_pointer()
            .opacity(if has_focus { 1.0 } else { 0.0 })
            .group_hover(group.to_owned(), |style| style.opacity(1.0))
            .child(icon_of_size("gear", size, self.window))
            .on_click(menu)
            .into_any_element()
    }

    /// Returns `text` with what the search found in it marked (PROJPROP-010).
    fn marked(&self, text: &'static str) -> StyledText {
        let needle = self.document.page().read(self.context).query().to_lowercase();
        let mark = HighlightStyle { background_color: Some(to_color(self.theme.colors.search_match_fill)), ..HighlightStyle::default() };
        StyledText::new(text).with_highlights(matches_ignoring_capitals(text, &needle).into_iter().map(|range| (range, mark)))
    }

    /// Returns the name of `shown`, in bold, with the question mark behind it that opens its documentation.
    fn render_name(&self, shown: &ShownRow) -> Div {
        let id = shown.row.id;
        let help = shown.row.documentation.map(|address| {
            let click = self.context.listener(move |this: &mut PropertiesDocument, _, _, context| {
                this.run(SHOW_DOCUMENTATION, CommandArguments::default().with("property", id), context);
            });
            div()
                .id(ElementId::Name(format!("project-property-help-{id}").into()))
                .debug_selector(move || format!("project-property-help-{id}"))
                .flex_none()
                .size(to_pixels(self.theme.metrics.project_properties_gear_size))
                .rounded_full()
                .border_1()
                .border_color(to_color(self.theme.colors.text_dim))
                .text_color(to_color(self.theme.colors.text_dim))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child("?")
                .tooltip(TooltipView::builder(address))
                .on_click(click)
        });
        div()
            .flex()
            .items_center()
            .gap(to_pixels(self.theme.metrics.project_properties_gap))
            .child(div().font_weight(gpui::FontWeight::BOLD).child(self.marked(shown.row.name)))
            .children(help)
    }

    /// Returns the description of `shown`, which wraps.
    fn render_description(&self, shown: &ShownRow) -> Div {
        let width = to_pixels(self.theme.metrics.project_properties_description_width);
        div().max_w(width).text_color(to_color(self.theme.colors.text_secondary)).child(self.marked(shown.row.description))
    }

    /// Returns `text`, which says something about the row `id`.
    fn render_note(&self, id: &'static str, text: &str) -> Div {
        div()
            .debug_selector(move || format!("project-property-note-{id}"))
            .max_w(to_pixels(self.theme.metrics.project_properties_description_width))
            .text_color(to_color(self.theme.colors.text_dim))
            .child(text.to_owned())
    }

    /// Returns the link that opens the project file, for the row `id`, which can be changed only there.
    fn render_link_to_file(&self, id: &'static str) -> AnyElement {
        let name = format!("project-property-file-{id}");
        let click = self.context.listener(|this: &mut PropertiesDocument, _, _, context| this.run(OPEN_PROJECT_FILE, CommandArguments::default(), context));
        div()
            .id(ElementId::Name(name.clone().into()))
            .debug_selector(move || name)
            .cursor_pointer()
            .hover(gpui::Styled::underline)
            .text_color(to_color(self.theme.colors.link_text))
            .child("Open the project file")
            .on_click(click)
            .into_any_element()
    }

    /// Returns why the last change of the row `id` was not made (PROJPROP-036).
    fn render_problem(&self, id: &'static str) -> Option<Div> {
        let problem = self.document.page().read(self.context).problem().filter(|problem| problem.row == id)?;
        let color = to_color(self.theme.colors.wrong_field);
        Some(self.render_note(id, &problem.text).debug_selector(move || format!("project-property-problem-{id}")).text_color(color))
    }

    /// Returns the value `cell` of `shown`: the configuration it is for, its control, what it comes to and where it comes from.
    fn render_cell(&self, shown: &ShownRow, cell: &PropertyCell) -> Div {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let key = (shown.row.id, cell.place.clone());
        let is_check = matches!(shown.row.control, RowControl::Check { .. });
        let label = cell.place.label().filter(|_| !is_check).map(|name| div().child(name));
        let shows_result = !is_check && (shown.row.control == RowControl::Symbols || cell.written.contains("$("));
        let result = cell.result.as_ref().filter(|_| shows_result).map(|text| {
            div()
                .debug_selector({
                    let selector = selector("result", &key);
                    move || selector
                })
                .min_h(to_pixels(metrics.project_properties_result_height))
                .max_w(to_pixels(metrics.project_properties_description_width))
                .border_l(to_pixels(metrics.project_properties_result_bar_width))
                .border_color(to_color(colors.project_properties_result_bar))
                .pl(to_pixels(self.theme.metrics.project_properties_gap))
                .child(text.clone())
        });
        let origin = cell.origin.as_ref().map(|text| self.render_note(shown.row.id, text));
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(self.theme.metrics.project_properties_line_gap))
            .children(label)
            .child(self.render_control(shown, cell, &key))
            .children(result)
            .children(origin)
    }

    /// Returns the control for the value `key`.
    fn render_control(&self, shown: &ShownRow, cell: &PropertyCell, key: &ControlKey) -> AnyElement {
        match shown.row.control {
            RowControl::List(_) | RowControl::StartupObjects => self.render_list(shown, cell, key),
            RowControl::Check { .. } => self.render_check(shown, cell, key),
            RowControl::Text | RowControl::SeveralLines => self.render_box(shown, key).into_any_element(),
            RowControl::Browse(_) => {
                let arguments = value_arguments(key);
                let browse = self.button("Browse...", "browse", key, move |this, context| this.run(BROWSE, arguments.clone(), context));
                div()
                    .flex()
                    .gap(to_pixels(self.theme.metrics.project_properties_gap))
                    .child(self.render_box(shown, key))
                    .when(shown.lock.is_none(), |row| row.child(browse))
                    .into_any_element()
            }
            RowControl::Symbols => self.render_symbols(shown, cell, key),
            RowControl::Usings => self.document.usings().clone().into_any_element(),
        }
    }

    /// Returns an element that notes where the control `key` is.
    fn note_place(&self, key: &ControlKey) -> impl IntoElement + use<> {
        let (places, key) = (Rc::clone(self.document.places()), key.clone());
        let note = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            places.borrow_mut().insert(key, bounds);
        };
        canvas(note, |_, (), _, _| {}).absolute().inset_0()
    }

    /// Returns the drop-down list for the value `key` (PROJPROP-044).
    fn render_list(&self, shown: &ShownRow, cell: &PropertyCell, key: &ControlKey) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let choices = self.document.page().read(self.context).choices(shown.row);
        let label = if cell.written.contains("$(") { cell.written.clone() } else { shown_label(shown.row, &cell.written, &choices) };
        let focus = self.document.control_focus(key, self.context);
        let is_focused = focus.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let border = if is_focused { colors.focus_outline } else { colors.project_properties_box_border };
        let (name, opened) = (selector("list", key), key.clone());
        let list = dialog_drop_down_box(label.into(), true, self.window, self.context)
            .w(to_pixels(metrics.project_properties_box_width))
            .h(to_pixels(metrics.project_properties_list_height))
            .bg(to_color(colors.project_properties_box_fill))
            .border_color(to_color(border))
            .child(self.note_place(key));
        if shown.lock.is_some() {
            return list.debug_selector(move || name).text_color(to_color(colors.text_disabled)).into_any_element();
        }
        let click = self.context.listener(move |this: &mut PropertiesDocument, _, window, context| {
            if let Some(handle) = this.control_focus(&opened, context) {
                window.focus(&handle, context);
            }
            this.open_list(&opened, window, context);
        });
        list.id(ElementId::Name(name.clone().into()))
            .debug_selector(move || name)
            .when_some(focus, |usable, handle| usable.track_focus(&handle))
            .on_click(click)
            .into_any_element()
    }

    /// Returns the check box for the value `key`, whose label is the description, or the configuration when there are several.
    fn render_check(&self, shown: &ShownRow, cell: &PropertyCell, key: &ControlKey) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let is_on = is_checked(shown.row, cell);
        let is_enabled = shown.lock.is_none();
        let name = selector("check", key);
        let (outline, mark) =
            if is_enabled { (colors.dialog_check_box_outline, colors.dialog_check_box_mark) } else { (colors.text_disabled, colors.text_disabled) };
        let focus = self.document.control_focus(key, self.context);
        let is_focused = focus.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let size = metrics.options_check_box_size;
        let square = outlined_check_box(is_on, name.clone(), (size, size), if is_focused { colors.focus_outline } else { outline }, mark);
        let label = cell.place.label().map_or_else(|| self.marked(shown.row.description).into_any_element(), IntoElement::into_any_element);
        let arguments = value_arguments(key).with("value", (!is_on).to_string());
        let click = self.context.listener(move |this: &mut PropertiesDocument, _, _, context| this.run(SET, arguments.clone(), context));
        div()
            .id(ElementId::Name(name.clone().into()))
            .debug_selector(move || name)
            .relative()
            .flex()
            .gap(to_pixels(self.theme.metrics.project_properties_gap))
            .max_w(to_pixels(metrics.project_properties_description_width))
            .child(self.note_place(key))
            .child(div().flex_none().pt(to_pixels(metrics.project_properties_set_bar_width)).child(square))
            .child(div().min_w_0().child(label))
            .when_some(focus, |usable, handle| usable.track_focus(&handle))
            .when(is_enabled, |usable| usable.cursor_pointer().on_click(click))
            .into_any_element()
    }

    /// Returns the box in which the value `key` is typed.
    fn render_box(&self, shown: &ShownRow, key: &ControlKey) -> Div {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let has_several_lines = shown.row.control == RowControl::SeveralLines;
        let height = if has_several_lines { metrics.project_properties_several_lines_height } else { metrics.project_properties_text_box_height };
        let name = selector("box", key);
        let area = div().debug_selector(move || name).relative().flex_none().w(to_pixels(metrics.project_properties_box_width));
        let Some(field) = self.document.field(key) else { return area };
        let is_focused = field.focus_handle(self.context).is_focused(self.window);
        let border = if is_focused { colors.focus_outline } else { colors.project_properties_box_border };
        let text_box = dialog_text_box(field, "".into(), self.window, self.context)
            .h(to_pixels(height))
            .bg(to_color(colors.project_properties_box_fill))
            .border_color(to_color(border))
            .when(shown.lock.is_some(), |locked| locked.text_color(to_color(colors.text_disabled)));
        area.child(text_box).child(self.note_place(key))
    }

    /// Returns the box for one more symbol with "Add", and below it the symbols that the project adds, each with a cross that takes it out (PROJPROP-041).
    fn render_symbols(&self, shown: &ShownRow, cell: &PropertyCell, key: &ControlKey) -> AnyElement {
        let accepted = key.clone();
        let add = self.button("Add", "add", key, move |this, context| {
            let (id, place) = accepted.clone();
            this.page().clone().update(context, |page, page_context| page.accept(id, &place, page_context));
        });
        let symbols: Vec<&str> = cell.written.split(';').filter(|symbol| !symbol.is_empty()).collect();
        let added = symbols.iter().map(|symbol| {
            let rest: Vec<&str> = symbols.iter().copied().filter(|other| other != symbol).collect();
            let arguments = value_arguments(key).with("value", rest.join(";"));
            let name = format!("{}-{symbol}", selector("symbol", key));
            let click = self.context.listener(move |this: &mut PropertiesDocument, _, _, context| this.run(SET, arguments.clone(), context));
            let cross = div()
                .id(ElementId::Name(name.clone().into()))
                .debug_selector(move || name)
                .cursor_pointer()
                .child(icon_of_size("close", self.theme.metrics.project_properties_gear_size, self.window))
                .on_click(click);
            div().flex().items_center().gap(to_pixels(self.theme.metrics.project_properties_gap)).child((*symbol).to_owned()).child(cross)
        });
        let entry = div().flex().gap(to_pixels(self.theme.metrics.project_properties_gap)).child(self.render_box(shown, key)).child(add);
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(self.theme.metrics.project_properties_line_gap))
            .child(entry)
            .children(added.collect::<Vec<Div>>())
            .into_any_element()
    }

    /// Returns the button `label` beside the box of the value `key`, which does `work`. Tests find it by `kind`.
    fn button(
        &self,
        label: &'static str,
        kind: &str,
        key: &ControlKey,
        work: impl Fn(&mut PropertiesDocument, &mut Context<'_, PropertiesDocument>) + 'static,
    ) -> AnyElement {
        page_button(self.theme, selector(kind, key), label)
            .on_click(self.context.listener(move |this: &mut PropertiesDocument, _, _, context| work(this, context)))
            .into_any_element()
    }
}

/// Returns a button of the page with `label`. Tests find it as `name`.
pub(crate) fn page_button(theme: &Theme, name: String, label: &'static str) -> Stateful<Div> {
    div()
        .id(ElementId::Name(name.clone().into()))
        .debug_selector(move || name)
        .flex_none()
        .h(to_pixels(theme.metrics.project_properties_text_box_height))
        .px(to_pixels(theme.metrics.project_properties_gap))
        .flex()
        .items_center()
        .cursor_pointer()
        .bg(to_color(theme.colors.dialog_button_fill))
        .border_1()
        .border_color(to_color(theme.colors.project_properties_box_border))
        .child(label)
}

/// Returns what tests find a part of the value `key` as, such as `project-property-list-nullable` or `project-property-check-optimize-code-Debug`.
fn selector(kind: &str, key: &ControlKey) -> String {
    let place = key.1.label().map_or_default(|label| format!("-{label}"));
    format!("project-property-{kind}-{}{place}", key.0)
}
