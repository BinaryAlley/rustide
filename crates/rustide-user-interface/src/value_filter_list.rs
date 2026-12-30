//! The [`ValueFilterList`] type: the list in which the user chooses which values of a column are shown (FINDFILES-086).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Context, Div, ElementId, EventEmitter, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point, Render,
    ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px, transparent_black, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    ActiveTheme, KeptScrollBar, ListScrollBar, RowHighlight, icon, middle_ellipsis::shorten_in_middle, mixed_check_box, outlined_check_box, popup_backdrop,
    popup_layer::PopupFocus, popup_panel, text_width, to_color, to_pixels,
};

/// The row that shows all values again.
const CLEAR: usize = 0;

/// The line below it.
const SEPARATOR: usize = 1;

/// The row that checks or unchecks all values.
const ALL: usize = 2;

/// The rows above the values.
const ROWS_ABOVE: usize = 3;

/// What the first row says.
const CLEAR_LABEL: &str = "Clear Filter";

/// What the row for all values says.
const ALL_LABEL: &str = "(Select All)";

/// What stands for a value that is empty.
const BLANK: &str = "<blank>";

/// The most characters of a value that are measured and drawn. No window is wide enough for more.
const MOST_CHARACTERS: usize = 1_000;

/// How many of the longest values are measured to find the widest one, because letters are not all as wide.
const MEASURED_VALUES: usize = 8;

/// A value in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterValue {
    /// The value.
    pub text: SharedString,
    /// How many items have it.
    pub count: usize,
    /// Whether these are shown.
    pub is_shown: bool,
}

/// What the user does in a [`ValueFilterList`]. The list itself changes nothing: its owner runs the command for it and gives the list what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueFilterEvent {
    /// All values are to be shown again. The list closes.
    Cleared,
    /// All values are to be shown or hidden.
    AllSwitched {
        /// Whether they are to be shown.
        is_shown: bool,
    },
    /// One value is to be shown or hidden.
    ValueSwitched {
        /// The value.
        value: SharedString,
        /// Whether it is to be shown.
        is_shown: bool,
    },
    /// The list closes, and all stays as it is.
    Dismissed,
}

/// A list with the values of a column, each with a check box and the number of items that have it. Above them are a row that takes the filter back and one
/// for all values. It stays open while the user switches values, and makes only the rows on the screen.
#[derive(Debug)]
pub struct ValueFilterList {
    /// What its rows are called in debug selectors.
    name: &'static str,
    /// The values.
    values: Rc<[FilterValue]>,
    /// Whether the column is filtered, which it can also be by values that are not there any more.
    is_filtered: bool,
    /// How wide the widest value is with its number, once the values were drawn.
    widest: Option<Pixels>,
    /// Where its top left corner is in the window.
    origin: Point<Pixels>,
    /// The focus that it holds, and what held it before.
    focus: PopupFocus,
    /// The highlighted row.
    highlight: RowHighlight,
    /// How far the values are scrolled.
    scroll: UniformListScrollHandle,
}

impl ValueFilterEvent {
    /// Returns whether the list closes.
    pub const fn is_closing(&self) -> bool {
        match self {
            Self::Cleared | Self::Dismissed => true,
            Self::AllSwitched { .. } | Self::ValueSwitched { .. } => false,
        }
    }

    /// Returns the arguments of the command that filters the column `column` for this: `column`, `isShown`, and `value` unless all values are meant. `None`
    /// means that nothing is to be filtered.
    pub fn arguments(&self, column: &str) -> Option<CommandArguments> {
        let (value, is_shown) = match self {
            Self::Cleared => (None, true),
            Self::AllSwitched { is_shown } => (None, *is_shown),
            Self::ValueSwitched { value, is_shown } => (Some(value), *is_shown),
            Self::Dismissed => return None,
        };
        let arguments = CommandArguments::default().with("column", column).with("isShown", is_shown.to_string());
        Some(match value {
            Some(text) => arguments.with("value", text.to_string()),
            None => arguments,
        })
    }
}

impl EventEmitter<ValueFilterEvent> for ValueFilterList {}

impl ValueFilterList {
    /// Creates the list of `values` whose top left corner is at `origin` in `window`, and gives it the focus. `is_filtered` says whether the column is. Tests
    /// find its rows as `name` with the row's index behind it.
    pub fn new(
        name: &'static str,
        (values, is_filtered): (Rc<[FilterValue]>, bool),
        origin: Point<Pixels>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus = PopupFocus::take(window, context);
        Self { name, values, is_filtered, widest: None, origin, focus, highlight: RowHighlight::default(), scroll: UniformListScrollHandle::new() }
    }

    /// Shows `values` instead of those before. `is_filtered` says whether the column is.
    pub fn set_values(&mut self, (values, is_filtered): (Rc<[FilterValue]>, bool), context: &mut Context<'_, Self>) {
        if self.values.len() != values.len() {
            self.widest = None;
        }
        (self.values, self.is_filtered) = (values, is_filtered);
        context.notify();
    }

    /// Returns the rows on the screen as state, from top to bottom: their `kind`, `clear`, `separator`, `all` or `value`, with `text`, `isEnabled`, and for a
    /// check box `isChecked`, which is null while only some values are shown. A value has its number as `count`.
    pub fn rows_state(&self, app: &App) -> Value {
        let above = [
            json!({ "kind": "clear", "text": CLEAR_LABEL, "isEnabled": self.is_filtered }),
            json!({ "kind": "separator" }),
            json!({ "kind": "all", "text": ALL_LABEL, "isEnabled": true, "isChecked": self.all_shown() }),
        ];
        let value = |value: &FilterValue| json!({ "kind": "value", "text": shown_text(&value.text), "count": value.count, "isEnabled": true, "isChecked": value.is_shown });
        above.into_iter().chain(self.values.get(self.in_view(app)).unwrap_or_default().iter().map(value)).collect()
    }

    /// Returns whether all values are shown, or `None` when only some are.
    fn all_shown(&self) -> Option<bool> {
        let has = |is_shown: bool| self.values.iter().any(|value| value.is_shown == is_shown);
        if has(true) && has(false) { None } else { Some(!has(false)) }
    }

    /// Returns the indexes of the values that can be seen, those that are cut off included.
    fn in_view(&self, app: &App) -> Range<usize> {
        let row_height = to_pixels(ActiveTheme::of(app).metrics.menu_row_height);
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (top, height) = (-handle.offset().y, handle.bounds().size.height);
        let count = self.values.len();
        let index = |rows: f32| usize::from(px(rows)).min(count);
        index((top / row_height).floor())..index(((top + height) / row_height).ceil())
    }

    /// Does what the row `row` stands for.
    fn choose(&self, row: usize, window: &mut Window, context: &mut Context<'_, Self>) {
        match row {
            CLEAR if self.is_filtered => {
                self.focus.give_back(window, context);
                context.emit(ValueFilterEvent::Cleared);
            }
            CLEAR | SEPARATOR => {}
            ALL => context.emit(ValueFilterEvent::AllSwitched { is_shown: self.all_shown() == Some(false) }),
            _ => {
                if let Some(value) = self.values.get(row.saturating_sub(ROWS_ABOVE)) {
                    context.emit(ValueFilterEvent::ValueSwitched { value: value.text.clone(), is_shown: !value.is_shown });
                }
            }
        }
    }

    /// Closes the list, because of a key or of a press outside it.
    fn dismiss(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.focus.give_back(window, context);
        context.emit(ValueFilterEvent::Dismissed);
    }

    /// Handles a key: Up and Down go from row to row, Enter and Space do what the highlighted row stands for, and Esc closes the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss(window, context),
            "enter" | "space" => {
                if let Some(row) = self.highlight.row() {
                    self.choose(row, window, context);
                }
            }
            key => {
                let (is_filtered, count) = (self.is_filtered, ROWS_ABOVE.saturating_add(self.values.len()));
                self.highlight.press(key, count, |row| row != SEPARATOR && (row != CLEAR || is_filtered));
                if let Some(index) = self.highlight.row().and_then(|row| row.checked_sub(ROWS_ABOVE)) {
                    self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                }
                context.notify();
            }
        }
        // Nothing that is typed here belongs to what is below the list.
        context.stop_propagation();
    }

    /// Returns the row at `row` with `contents` behind each other, which lights up while it is the highlighted one if it `is_enabled`.
    fn render_row(&self, row: usize, is_enabled: bool, contents: Vec<AnyElement>, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let (name, colors, metrics) = (self.name, &theme.colors, &theme.metrics);
        let (fill, border) = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
        let text_color = if is_enabled { colors.text_secondary } else { colors.text_disabled };
        div()
            .id(ElementId::NamedInteger(name.into(), u64::try_from(row).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("{name}-{row}"))
            .h(to_pixels(metrics.menu_row_height))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(to_pixels(metrics.value_filter_gap))
            .px(to_pixels(metrics.value_filter_inset))
            .border_1()
            .border_color(transparent_black())
            .whitespace_nowrap()
            .text_color(to_color(text_color))
            .children(contents)
            .when(is_enabled && self.highlight.is_of_keys(row), |shown| shown.bg(fill).border_color(border))
            .when(is_enabled && self.highlight.follows_pointer(), |shown| shown.hover(move |style| style.bg(fill).border_color(border)))
            .on_hover(context.listener(move |this, is_inside: &bool, _, hover_context| {
                this.highlight.point_to(row, *is_inside);
                hover_context.notify();
            }))
            .on_click(context.listener(move |this, _, click_window, click_context| this.choose(row, click_window, click_context)))
    }

    /// Returns the values at `range`, drawn. Their texts have `room`, and are shortened in the middle where that is not enough.
    fn render_values(&self, range: Range<usize>, room: f32, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Vec<AnyElement> {
        let values = self.values.get(range.clone()).unwrap_or_default();
        let render = |(index, value): (usize, &FilterValue)| {
            let row = index.saturating_add(ROWS_ABOVE);
            let number = number_text(value.count);
            let room_of_text = room - f32::from(text_width(window, theme, &number));
            let text: String = shown_text(&value.text).chars().take(MOST_CHARACTERS).collect();
            let shortened = shorten_in_middle(&text, room_of_text, |part| text_width(window, theme, part).into());
            let check_box = self.render_check_box(row, Some(value.is_shown), theme);
            self.render_row(row, true, vec![check_box, format!("{shortened}{number}").into_any_element()], theme, context).into_any_element()
        };
        range.zip(values).map(render).collect()
    }

    /// Returns the check box of the row `row`, which is on, off, or has a filled square when `is_checked` is `None`.
    fn render_check_box(&self, row: usize, is_checked: Option<bool>, theme: &Theme) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = format!("{}-{row}", self.name);
        let size = (metrics.check_box_width, metrics.check_box_height);
        let (outline, mark) = (colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        match is_checked {
            Some(is_on) => outlined_check_box(is_on, name, size, outline, mark).into_any_element(),
            None => mixed_check_box(name, size, outline, mark).into_any_element(),
        }
    }
}

impl Render for ValueFilterList {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let entity = context.entity().downgrade();
        let backdrop = popup_backdrop(window, move |_, mouse_window, app| {
            if entity.update(app, |this, mouse_context| this.dismiss(mouse_window, mouse_context)).is_err() {
                tracing::debug!("the list closed before its backdrop was pressed");
            }
        });
        // Beside the text are the check box, the gap, the insets and the borders of the row and of the list.
        let around = metrics.check_box_width.get() + metrics.value_filter_gap.get() + 2.0 * metrics.value_filter_inset.get() + 4.0;
        let widest = *self.widest.get_or_insert_with(|| width_of_widest(&self.values, &theme, window));
        let row_height = to_pixels(metrics.menu_row_height);
        let above = row_height * 2.0 + to_pixels(metrics.menu_separator_height) + px(2.0);
        let room = window.viewport_size().height - self.origin.y - above - to_pixels(metrics.menu_shadow);
        let values_height = (row_height * self.values.len()).min(room.max(row_height * 3.0)).min(row_height * metrics.value_filter_rows);
        // The bar is beside the rows while the values do not all fit (SCROLLBAR-006).
        let is_scrolled = row_height * self.values.len() > values_height;
        let bar_width = if is_scrolled { ListScrollBar::WIDTH } else { 0.0 };
        let width = (f32::from(widest) + around + bar_width).min(window.viewport_size().width.into());
        let list_theme = theme.clone();
        let values = uniform_list(
            "values",
            self.values.len(),
            context.processor(move |this, range: Range<usize>, list_window, list_context| {
                this.render_values(range, width - around - bar_width, &list_theme, list_window, list_context)
            }),
        )
        .track_scroll(&self.scroll)
        .pr(px(bar_width))
        .h(values_height);
        let scroll = self.scroll.0.borrow().base_handle.clone();
        let bar = is_scrolled.then(|| KeptScrollBar::new(format!("{}-scroll-bar", self.name), &scroll, row_height));
        let values = div().relative().flex_none().h(values_height).child(values).children(bar);
        let is_filtered = self.is_filtered;
        let clear_icon = icon(if is_filtered { "clear-all-filters" } else { "clear-all-filters-disabled" }, window);
        let clear = vec![clear_icon.into_any_element(), CLEAR_LABEL.into_any_element()];
        let all = vec![self.render_check_box(ALL, self.all_shown(), &theme), ALL_LABEL.into_any_element()];
        let name = self.name;
        let line = div()
            .debug_selector(move || format!("{name}-{SEPARATOR}"))
            .h(to_pixels(metrics.menu_separator_height))
            .flex_none()
            .flex()
            .items_center()
            .px(to_pixels(metrics.value_filter_inset))
            .child(div().w_full().h(px(1.0)).bg(to_color(theme.colors.separator)));
        let panel = popup_panel(&theme)
            .w(px(width))
            .flex()
            .flex_col()
            .child(self.render_row(CLEAR, is_filtered, clear, &theme, context))
            .child(line)
            .child(self.render_row(ALL, true, all, &theme, context))
            .child(values);
        div()
            .id("value-filter-list")
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(Self::key_down))
            .child(backdrop)
            .child(deferred(anchored().position(self.origin).snap_to_window().child(panel)).with_priority(2))
    }
}

/// Returns what the list says for the value `text`.
fn shown_text(text: &str) -> &str {
    if text.is_empty() { BLANK } else { text }
}

/// Returns what stands behind a value that `count` items have.
fn number_text(count: usize) -> String {
    format!(" ({count})")
}

/// Returns how wide the widest of `values` is with its number, or the widest of the rows above them.
fn width_of_widest(values: &[FilterValue], theme: &Theme, window: &Window) -> Pixels {
    let mut longest: Vec<(usize, &FilterValue)> = values.iter().map(|value| (value.text.len(), value)).collect();
    if longest.len() > MEASURED_VALUES {
        longest.select_nth_unstable_by(MEASURED_VALUES, |(one, _), (other, _)| other.cmp(one));
        longest.truncate(MEASURED_VALUES);
    }
    let texts = longest.into_iter().map(|(_, value)| {
        let start: String = shown_text(&value.text).chars().take(MOST_CHARACTERS).collect();
        format!("{start}{}", number_text(value.count))
    });
    texts.chain([CLEAR_LABEL, ALL_LABEL].map(str::to_owned)).map(|text| text_width(window, theme, &text)).fold(px(0.0), Pixels::max)
}
