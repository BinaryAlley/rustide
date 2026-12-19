//! The [`OptionsPageView`] type: the page in the options window, which draws all pages the same way (OPTIONS-040, OPTIONS-041).

use std::{cell::RefCell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    PathBuilder, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, point, prelude::FluentBuilder as _, px,
    transparent_black,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;

use crate::{
    DialogButton, DialogButtonRole,
    list_scroll_bar::ListScrollBar,
    options_contents::{ShownButton, ShownCheckBox, ShownControl, ShownHeading, ShownItem},
    options_dialog::{OptionsDialog, run, switch},
    options_tree::OptionsNode,
    options_window::OptionsWindow,
    to_color,
};

/// The corners of the line of a check mark, as shares of the check box's size.
const CHECK_MARK: [(f32, f32); 3] = [(0.2, 0.5), (0.42, 0.72), (0.8, 0.28)];

/// How wide the line of a check mark is, as a share of the check box's size.
const CHECK_MARK_WIDTH: f32 = 0.12;

/// The page that is shown, with where it is scrolled to and the focus of its controls.
#[derive(Debug, Default)]
pub(crate) struct OptionsPageView {
    /// The entry that is shown.
    page: Option<&'static str>,
    /// The focus of each control, from top to bottom, also of those that nobody can use now, so that each keeps its own.
    focus_handles: Vec<FocusHandle>,
    /// Where each control was drawn last.
    control_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where the page is scrolled to.
    scroll: ScrollHandle,
    /// Its scroll bar.
    scroll_bar: ListScrollBar,
}

impl OptionsPageView {
    /// Shows the entry `page`, which has `control_count` controls. Another page starts at its top, with controls of its own.
    pub(crate) fn show(&mut self, page: Option<&'static str>, control_count: usize, app: &App) {
        if page != self.page {
            self.page = page;
            self.focus_handles.clear();
            self.scroll = ScrollHandle::new();
        }
        self.focus_handles.resize_with(control_count, || app.focus_handle());
        self.control_bounds.borrow_mut().resize(control_count, Bounds::default());
    }

    /// Returns the focus of every control in `items`, what the page shows, that does something now (OPTIONS-065).
    pub(crate) fn usable_controls(&self, items: &[ShownItem]) -> Vec<FocusHandle> {
        let controls = ShownItem::controls(items).into_iter().zip(&self.focus_handles);
        controls.filter(|(control, _)| control.is_usable()).map(|(_, focus_handle)| focus_handle.clone()).collect()
    }

    /// Returns the control in `items`, what the page shows, that has the focus.
    pub(crate) fn focused_control<'item>(&self, items: &'item [ShownItem], window: &Window) -> Option<ShownControl<'item>> {
        let mut controls = ShownItem::controls(items).into_iter().zip(&self.focus_handles);
        controls.find(|(_, focus_handle)| focus_handle.is_focused(window)).map(|(control, _)| control)
    }

    /// Scrolls just as far as it takes to show the control that has the focus, if one has.
    pub(crate) fn scroll_to_focus(&self, window: &Window) {
        let focused = self.focus_handles.iter().position(|focus_handle| focus_handle.is_focused(window));
        let Some(control) = focused.and_then(|index| self.control_bounds.borrow().get(index).copied()) else { return };
        let (view, offset) = (self.scroll.bounds(), self.scroll.offset());
        let hidden = if control.top() < view.top() { control.top() - view.top() } else { (control.bottom() - view.bottom()).max(px(0.0)) };
        self.scroll.set_offset(point(offset.x, offset.y - hidden));
    }

    /// Returns the area with the page `page` and its scroll bar. `items` is what is on the page.
    pub(crate) fn render(
        &self,
        page: Option<&OptionsNode>,
        items: &[ShownItem],
        theme: &Theme,
        window: &Window,
        context: &Context<'_, OptionsDialog>,
    ) -> AnyElement {
        let is_scrolling = ListScrollBar::is_needed(&self.scroll);
        let scroll_bar = is_scrolling.then(|| self.scroll_bar.render(&self.scroll, "options-page-scroll-bar", scroll_bar_of, theme, context));
        let right = if is_scrolling { ListScrollBar::WIDTH + theme.metrics.options_item_gap.get() } else { 0.0 };
        let contents = match page.and_then(|shown| Some((shown.name, OptionsWindow::notice(shown)?))) {
            Some((name, notice)) => render_notice(name, notice, theme),
            None => PageRenderer { view: self, theme, window, next_control: 0 }.items(items),
        };
        let scrolled = div().id("options-page-contents").size_full().overflow_y_scroll().track_scroll(&self.scroll).pr(px(right)).child(contents);
        div()
            .debug_selector(|| "options-page".to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .child(scrolled)
            .child(ListScrollBar::keep_in_step(&self.scroll, is_scrolling, context))
            .children(scroll_bar)
            .into_any_element()
    }
}

/// Draws the items of a page.
struct PageRenderer<'page> {
    /// The page, with the focus of its controls.
    view: &'page OptionsPageView,
    /// The theme.
    theme: &'page Theme,
    /// The window.
    window: &'page Window,
    /// The number of the next control, counted from the top as in [`ShownItem::controls`].
    next_control: usize,
}

impl PageRenderer<'_> {
    /// Returns `items` below each other. Buttons that follow each other stand side by side, so does a text after a link, and check boxes are as close as the
    /// lines of a list.
    fn items(&mut self, items: &[ShownItem]) -> Div {
        let metrics = &self.theme.metrics;
        let mut column = div().w_full().flex().flex_col();
        let is_one_row = |first: &ShownItem, second: &ShownItem| {
            matches!((first, second), (ShownItem::Button(_), ShownItem::Button(_)) | (ShownItem::Link(_), ShownItem::Text(_)))
        };
        for (index, row_items) in items.chunk_by(is_one_row).enumerate() {
            let is_line = matches!(row_items, [ShownItem::CheckBox(_)]);
            let gap = if index == 0 || is_line { 0.0 } else { metrics.options_item_gap.get() };
            let mut row = div().w_full().flex_none().mt(px(gap)).flex().flex_row().flex_wrap().gap(px(metrics.options_button_gap.get()));
            for item in row_items {
                row = match item {
                    ShownItem::Text(text) if row_items.len() > 1 => row.child(div().text_color(to_color(self.theme.colors.text_secondary)).child(text.clone())),
                    ShownItem::Text(_) | ShownItem::CheckBox(_) | ShownItem::Group { .. } | ShownItem::Button(_) | ShownItem::Link(_) => {
                        row.child(self.item(item))
                    }
                };
            }
            column = column.child(row);
        }
        column
    }

    /// Returns `item`, drawn.
    fn item(&mut self, item: &ShownItem) -> AnyElement {
        match item {
            ShownItem::Text(text) => {
                let below = px(self.theme.metrics.options_item_gap.get());
                div().w_full().pb(below).text_color(to_color(self.theme.colors.text_secondary)).child(text.clone()).into_any_element()
            }
            ShownItem::CheckBox(check_box) => self.setting(check_box),
            ShownItem::Group { heading, items } => self.group(heading.as_ref(), items),
            ShownItem::Button(button) => self.button(button),
            ShownItem::Link(link) => self.link(link),
        }
    }

    /// Returns the check box `shown` with its description below it, further in when it depends on the one above.
    fn setting(&mut self, shown: &ShownCheckBox) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let label_start = metrics.options_check_box_size.get() + metrics.options_check_box_label_gap.get();
        let is_dimmed = shown.declared.is_implemented() && !shown.is_enabled;
        let description = shown.description().map(|text| {
            let color = if is_dimmed { colors.text_disabled } else { colors.text_secondary };
            let selector = format!("options-description-{}", name_of(shown));
            let below = px(metrics.options_item_gap.get());
            let lines = div().debug_selector(move || selector).w_full().text_color(to_color(color)).child(text);
            div().w_full().pl(px(label_start)).pb(below).child(lines)
        });
        let indent = if shown.declared.is_indented() { metrics.options_dependent_indent.get() } else { 0.0 };
        div().w_full().pl(px(indent)).flex().flex_col().items_start().child(self.check_box(shown)).children(description).into_any_element()
    }

    /// Returns the check box `shown` with its label. A click on either switches it (OPTIONS-041).
    fn check_box(&mut self, shown: &ShownCheckBox) -> Div {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let color = match (shown.declared.is_implemented(), shown.is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.text_disabled,
            (true, true) => colors.text_primary,
        };
        let color = to_color(color);
        let label = shown.declared.label();
        let name = name_of(shown);
        let label = if shown.declared.is_restart_required() { format!("{label} (requires restart)").into() } else { SharedString::new_static(label) };
        let (box_size, row_height) = (metrics.options_check_box_size.get(), metrics.options_row_height.get());
        let line_height = row_height - 2.0;
        let square = div()
            .debug_selector(move || format!("options-check-box-{name}"))
            .size(px(box_size))
            .flex_none()
            .mt(px((line_height - box_size) / 2.0))
            .border_1()
            .border_color(color)
            .when(shown.value == Some(true), |ticked| ticked.child(check_mark(color)));
        let (focus_handle, outline, bounds) = self.next_control();
        let new_mark = shown.declared.is_new().then(|| {
            div().debug_selector(move || format!("options-new-mark-{name}")).flex_none().text_color(to_color(self.theme.colors.options_new_mark)).child("New")
        });
        let switched = shown.declared.setting().zip(shown.value).filter(|_| shown.is_enabled);
        let control = div()
            .id(ElementId::Name(format!("options-setting-{name}").into()))
            .debug_selector(move || format!("options-setting-{name}"))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics.options_check_box_label_gap.get()))
            .border_1()
            .border_color(outline)
            .text_color(color)
            .line_height(px(line_height))
            .child(square)
            .child(div().min_w_0().child(label))
            .children(new_mark)
            .when_some(switched, |enabled, (setting, is_on)| enabled.on_click(move |_, _, click_app| switch(setting, !is_on, click_app)));
        focusable(focus_handle.filter(|_| switched.is_some())).child(control).child(bounds)
    }

    /// Returns a frame around `items` with `heading` in its top line (OPTIONS-040).
    fn group(&mut self, heading: Option<&ShownHeading>, items: &[ShownItem]) -> AnyElement {
        let metrics = &self.theme.metrics;
        let (inset, half_line) = (px(metrics.options_group_inset.get()), px(metrics.options_row_height.get() / 2.0));
        let heading = heading.map(|heading| {
            let contents = match heading {
                ShownHeading::Text(name) => div().line_height(px(metrics.options_row_height.get())).child(*name),
                ShownHeading::CheckBox(check_box) => self.check_box(check_box),
            };
            let start = px(metrics.options_group_heading_start.get());
            div().absolute().top(-half_line).left(start).px(px(2.0)).bg(to_color(self.theme.colors.dialog_fill)).child(contents)
        });
        let top = if heading.is_some() { half_line } else { px(0.0) };
        div()
            .relative()
            .w_full()
            .mt(top)
            .pt(top.max(inset))
            .pb(inset)
            .px(inset)
            // gpui draws the border of an element over what is in it, so the frame is an element of its own below the heading.
            .child(div().absolute().inset_0().border_1().border_color(to_color(self.theme.colors.options_group_border)))
            .child(self.items(items))
            .children(heading)
            .into_any_element()
    }

    /// Returns the button `shown`.
    fn button(&mut self, shown: &ShownButton) -> AnyElement {
        let (focus_handle, _, bounds) = self.next_control();
        let button = focus_handle.map(|handle| {
            DialogButton::new(shown.label.into(), shown.command, CommandArguments::default(), DialogButtonRole::Plain, handle)
                .with_minimum_width(self.theme.metrics.options_button_width)
                .with_selector(format!("options-button-{}", shown.label))
                .enabled_when(shown.is_enabled && shown.is_implemented)
        });
        div().relative().children(button).child(bounds).into_any_element()
    }

    /// Returns the link `shown`.
    fn link(&mut self, shown: &ShownButton) -> AnyElement {
        let colors = &self.theme.colors;
        let is_usable = ShownControl::Button(shown).is_usable();
        let color = match (shown.is_implemented, shown.is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.link_disabled_text,
            (true, true) => colors.link_text,
        };
        let (label, command) = (shown.label, shown.command);
        let (focus_handle, outline, bounds) = self.next_control();
        let link = div()
            .id(ElementId::Name(format!("options-link-{label}").into()))
            .debug_selector(move || format!("options-link-{label}"))
            .border_1()
            .border_color(outline)
            .text_color(to_color(color))
            .child(label)
            .when(is_usable, |usable| {
                usable.cursor_pointer().hover(Styled::underline).on_click(move |_, _, click_app| run(command, &CommandArguments::default(), click_app))
            });
        focusable(focus_handle.filter(|_| is_usable)).child(link).child(bounds).into_any_element()
    }

    /// Returns the focus of the next control, the color of the outline around it, and what notes where it is drawn.
    fn next_control(&mut self) -> (Option<FocusHandle>, Hsla, AnyElement) {
        let index = self.next_control;
        self.next_control += 1;
        let focus_handle = self.view.focus_handles.get(index).cloned();
        let is_focused = focus_handle.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let outline = if is_focused { to_color(self.theme.colors.focus_outline) } else { transparent_black() };
        let control_bounds = Rc::clone(&self.view.control_bounds);
        let note = move |drawn: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            if let Some(bounds) = control_bounds.borrow_mut().get_mut(index) {
                *bounds = drawn;
            }
        };
        (focus_handle, outline, canvas(note, |_, (), _, _| {}).absolute().inset_0().into_any_element())
    }
}

/// Returns what the elements of the check box `shown` are named after: its setting, or its label while it has none.
fn name_of(shown: &ShownCheckBox) -> &'static str {
    shown.declared.setting().unwrap_or_else(|| shown.declared.label())
}

/// Returns the scroll bar of the page in `dialog`.
const fn scroll_bar_of(dialog: &mut OptionsDialog) -> &mut ListScrollBar {
    &mut dialog.page().scroll_bar
}

/// Returns the element around a control, which has the focus `focus_handle` while the control can be used. gpui clicks the focused element itself when Enter or
/// Space is released, so the element with the focus is not the one that is clicked.
fn focusable(focus_handle: Option<FocusHandle>) -> Div {
    div().relative().max_w_full().when_some(focus_handle, |element, handle| element.track_focus(&handle))
}

/// Returns what a red entry shows in place of contents: its name `name` and the sentence `notice` (OPTIONS-032).
fn render_notice(name: &'static str, notice: &'static str, theme: &Theme) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme.metrics.options_item_gap.get()))
        .child(div().font_weight(FontWeight::BOLD).child(name))
        .child(div().text_color(to_color(theme.colors.text_secondary)).child(notice))
}

/// Returns the mark in a ticked check box, drawn in `color` so that it follows the theme and the state of the box.
fn check_mark(color: Hsla) -> AnyElement {
    let paint = move |bounds: Bounds<Pixels>, (): (), window: &mut Window, _: &mut App| {
        let corner = |(x, y): (f32, f32)| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
        let [start, low, end] = CHECK_MARK.map(corner);
        let mut builder = PathBuilder::stroke(bounds.size.width * CHECK_MARK_WIDTH);
        builder.move_to(start);
        builder.line_to(low);
        builder.line_to(end);
        match builder.build() {
            Ok(path) => window.paint_path(path, color),
            Err(error) => tracing::debug!(%error, "a check mark could not be drawn"),
        }
    };
    canvas(|_, _, _| {}, paint).size_full().into_any_element()
}
