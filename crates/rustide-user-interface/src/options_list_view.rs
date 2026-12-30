//! How the lists and the boxes for texts of the options window are drawn (OPTIONS-041, OPTIONS-046).

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, ScrollHandle,
    StatefulInteractiveElement, Styled as _, Window, div, point, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;

use crate::{
    DialogButton, DialogButtonRole, OptionsList, OptionsListRow,
    dialog_text_box::dialog_text_box_frame,
    icon,
    list_scroll_bar::ListScrollBar,
    options_contents::{ShownButton, ShownList, ShownTextBox},
    options_dialog::{OptionsDialog, run},
    options_page_view::{PageRenderer, focusable},
    outlined_check_box,
    scroll_source::Scrolled as _,
    to_color, to_pixels,
};

/// Where a list is scrolled to.
#[derive(Debug, Default)]
pub(crate) struct ListPlace {
    /// Where its rows are scrolled to.
    scroll: ScrollHandle,
    /// Its scroll bar.
    bar: ListScrollBar,
    /// The number of the row that was selected when it was shown last.
    selected: Option<usize>,
}

impl ListPlace {
    /// Returns where its rows are scrolled to.
    pub(crate) fn scroll(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    /// Returns its scroll bar.
    pub(crate) const fn bar(&self) -> &ListScrollBar {
        &self.bar
    }

    /// Returns its scroll bar, for the drag of its thumb.
    pub(crate) const fn bar_mut(&mut self) -> &mut ListScrollBar {
        &mut self.bar
    }

    /// Scrolls just as far as it takes to show the selected row of `list`, when another one is selected than before.
    pub(crate) fn follow(&mut self, list: &OptionsList, metrics: &ThemeMetrics) {
        let selected = list.selected_index();
        if self.selected == selected {
            return;
        }
        self.selected = selected;
        let Some(index) = selected else { return };
        let row_height = row_height(list, metrics);
        let (top, view_height) = (row_height * index, row_height * usize::from(list.visible_rows));
        let offset = self.scroll.offset();
        let shown = -offset.y;
        let wanted = shown.min(top).max(top + row_height - view_height);
        self.scroll.set_offset(point(offset.x, -wanted));
    }
}

/// Returns how tall a row of `list` is.
fn row_height(list: &OptionsList, metrics: &ThemeMetrics) -> Pixels {
    to_pixels(if list.has_details() { metrics.options_list_row_height } else { metrics.options_tree_row_height })
}

/// Returns the arguments of a command for the row `row`.
pub(crate) fn row_arguments(row: &OptionsListRow) -> CommandArguments {
    CommandArguments::default().with("row", row.id.clone())
}

/// Returns what runs `command` for `row` when it is clicked, and nothing for what is behind it.
fn run_for_row(command: CommandId, row: &OptionsListRow) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let arguments = row_arguments(row);
    move |_, _, app| {
        app.stop_propagation();
        run(command, &arguments, app);
    }
}

impl PageRenderer<'_> {
    /// Returns the list `shown`: its label with the buttons at the right, and below them a frame with its rows. Only the rows in view are drawn.
    pub(crate) fn list(&mut self, shown: &ShownList) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let list = &shown.list;
        let name = list.name;
        let tools: Vec<AnyElement> = shown.tools.iter().map(|(icon_name, button)| self.tool(icon_name, button)).collect();
        let head = div()
            .w_full()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .pb(to_pixels(metrics.options_box_row_gap))
            .child(div().text_color(to_color(if shown.is_implemented { colors.text_primary } else { colors.not_implemented_text })).child(list.label))
            .child(div().flex().flex_row().gap(to_pixels(metrics.options_list_tool_gap)).children(tools));
        let (focus_handle, outline, bounds) = self.next_control();
        let is_focused = focus_handle.as_ref().is_some_and(|handle| handle.is_focused(self.window));
        let height = row_height(list, metrics);
        let border = to_pixels(metrics.options_control_outline);
        let scroll = self.view.scroll_of_list(name);
        let first = scroll.as_ref().map_or(0, |handle| whole_rows(-handle.offset().y, height));
        // One row can be cut off at the top and one at the bottom.
        let count = usize::from(list.visible_rows).saturating_add(2);
        let rows = list.rows.iter().enumerate().skip(first).take(count).map(|(index, row)| self.list_row(shown, (index, row), height, is_focused));
        let contents = div().relative().w_full().h(height * list.rows.len()).children(rows);
        let bar = self.view.bar_of_list(name).zip(scroll.as_ref()).map(|(bar, handle)| {
            let is_needed = bar.is_needed(handle);
            let selector = format!("options-list-scroll-bar-{name}");
            let drawn = is_needed.then(|| {
                bar.render(&handle.with_rows_of(height), selector, move |dialog: &mut OptionsDialog| dialog.page().list_bar(name), self.theme, self.context)
            });
            div().child(bar.keep_in_step(handle, is_needed, self.context)).children(drawn)
        });
        let scrolled = div()
            .id(ElementId::Name(format!("options-list-rows-{name}").into()))
            .size_full()
            .overflow_y_scroll()
            .when_some(scroll.as_ref(), StatefulInteractiveElement::track_scroll)
            .child(contents);
        let frame = div()
            .debug_selector(move || format!("options-list-{name}"))
            .relative()
            .w_full()
            .h(height * usize::from(list.visible_rows) + border * 2.0)
            .border(border)
            .border_color(if is_focused { outline } else { to_color(colors.options_tree_border) })
            .child(scrolled)
            .children(bar);
        let below = to_pixels(metrics.options_item_gap);
        div().w_full().pb(below).child(head).child(focusable(focus_handle.filter(|_| shown.is_usable())).w_full().child(frame).child(bounds)).into_any_element()
    }

    /// Returns the row number `index` of the list `shown`, `height` tall.
    fn list_row(&self, shown: &ShownList, (index, row): (usize, &OptionsListRow), height: Pixels, is_focused: bool) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let list = &shown.list;
        let is_selected = list.selected_index() == Some(index);
        let fill = if is_focused { colors.highlight_fill } else { colors.unfocused_selection_fill };
        let selector = format!("options-row-{}-{}", list.name, row.id);
        let check_box = list.switch.map(|command| {
            let box_name = format!("options-row-check-box-{}-{}", list.name, row.id);
            let size = metrics.options_check_box_size;
            let square = outlined_check_box(row.is_checked, box_name.clone(), (size, size), colors.dialog_check_box_outline, colors.dialog_check_box_mark);
            div()
                .id(ElementId::Name(format!("{box_name}-area").into()))
                .debug_selector(move || box_name)
                .flex_none()
                .child(square)
                .on_click(run_for_row(command, row))
        });
        let lines = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .child(div().truncate().child(row.text.clone()))
            .children(row.detail.clone().map(|detail| div().truncate().text_color(to_color(colors.text_secondary)).child(detail)));
        div()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector)
            .absolute()
            .left_0()
            .top(height * index)
            .w_full()
            .h(height)
            .px(to_pixels(metrics.options_check_box_label_gap))
            .gap(to_pixels(metrics.options_check_box_label_gap))
            .flex()
            .flex_row()
            .items_center()
            .text_color(to_color(colors.text_primary))
            .when(is_selected, |selected| selected.bg(to_color(fill)))
            .children(check_box)
            .child(lines)
            .on_click(run_for_row(list.select, row))
            .into_any_element()
    }

    /// Returns the button `shown` with the icon `icon_name` above a list.
    fn tool(&mut self, icon_name: &str, shown: &ShownButton) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let is_usable = shown.is_enabled && shown.is_implemented;
        // The page behind it shines through the icon of a button that cannot be used, and the red through one that does nothing yet.
        let wash = match (shown.is_implemented, shown.is_enabled) {
            (false, _) => Some(colors.not_implemented_icon_wash),
            (true, false) => Some(colors.options_list_tool_wash),
            (true, true) => None,
        };
        let (label, command) = (shown.label, shown.command);
        let (focus_handle, outline, bounds) = self.next_control();
        let button = div()
            .id(ElementId::Name(format!("options-tool-{label}").into()))
            .debug_selector(move || format!("options-tool-{label}"))
            .size(to_pixels(metrics.options_list_tool_size))
            .flex()
            .items_center()
            .justify_center()
            .border(to_pixels(metrics.options_control_outline))
            .border_color(outline)
            .child(div().relative().child(icon(icon_name, self.window)).children(wash.map(|color| div().absolute().inset_0().bg(to_color(color)))))
            .when(is_usable, |usable| {
                usable
                    .hover(|hovered| hovered.bg(to_color(colors.unfocused_selection_fill)))
                    .on_click(move |_, _, app| run(command, &CommandArguments::default(), app))
            });
        focusable(focus_handle.filter(|_| is_usable)).flex_none().child(button).child(bounds).into_any_element()
    }

    /// Returns the box `shown`, which starts `box_start` from the left side of the page and is as wide as the page allows, with its label, its buttons and
    /// what is wrong with its input.
    pub(crate) fn text_box(&mut self, shown: &ShownTextBox, box_start: Pixels) -> AnyElement {
        let (colors, metrics) = (&self.theme.colors, &self.theme.metrics);
        let declared = &shown.text_box;
        let name = declared.name;
        let color = match (shown.is_implemented, shown.is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, false) => colors.text_disabled,
            (true, true) => colors.text_primary,
        };
        let (_, _, bounds) = self.next_control();
        let label_gap = to_pixels(metrics.options_box_label_gap);
        let label = div()
            .debug_selector(move || format!("options-label-{name}"))
            .flex_none()
            .w(box_start - label_gap)
            .mr(label_gap)
            .text_color(to_color(color))
            .child(declared.label);
        let frame = self
            .view
            .box_of_field(name, self.window, self.context)
            .unwrap_or_else(|| dialog_text_box_frame(false, self.theme))
            .debug_selector(move || format!("options-box-{name}"))
            .w_full()
            .h(to_pixels(metrics.options_box_height))
            .text_color(to_color(color))
            .when(declared.message.is_some(), |wrong| wrong.border_color(to_color(colors.options_wrong_input_border)));
        let buttons: Vec<AnyElement> = shown.buttons.iter().map(|button| self.box_button(button)).collect();
        let row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .child(label)
            .child(div().relative().flex_1().min_w_0().child(frame).child(bounds))
            .children(buttons);
        let message = declared.message.clone().map(|text| div().pl(box_start).child(self.wrong_input(name, text)));
        div().w_full().py(to_pixels(metrics.options_box_row_gap)).flex().flex_col().child(row).children(message).into_any_element()
    }

    /// Returns the button `shown` right of a box, as wide as its text needs.
    fn box_button(&mut self, shown: &ShownButton) -> AnyElement {
        let (focus_handle, _, bounds) = self.next_control();
        let button = focus_handle.map(|handle| {
            DialogButton::new(shown.label.into(), shown.command, CommandArguments::default(), DialogButtonRole::Plain, handle)
                .with_minimum_width(self.theme.metrics.options_list_tool_size)
                .with_selector(format!("options-button-{}", shown.label))
                .enabled_when(shown.is_enabled && shown.is_implemented)
        });
        div().relative().flex_none().ml(to_pixels(self.theme.metrics.options_box_label_gap)).children(button).child(bounds).into_any_element()
    }

    /// Returns the line that says what is wrong with the input of the box `name` (OPTIONS-054).
    pub(crate) fn wrong_input(&self, name: &'static str, text: String) -> Div {
        let metrics = &self.theme.metrics;
        div()
            .debug_selector(move || format!("options-message-{name}"))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(metrics.options_check_box_label_gap.get()))
            .pt(px(metrics.options_box_row_gap.get()))
            .text_color(to_color(self.theme.colors.text_primary))
            .child(icon("warning", self.window))
            .child(div().min_w_0().child(text))
    }
}

/// Returns how many rows of `height` are above what is scrolled `distance` down.
fn whole_rows(distance: Pixels, height: Pixels) -> usize {
    let mut rows = 0_usize;
    let rest = f32::from(distance.max(px(0.0))) / f32::from(height).max(1.0);
    if rest.is_finite() {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the number is finite and not negative, and a list has far fewer rows")]
        let whole = rest as usize;
        rows = whole;
    }
    rows
}
