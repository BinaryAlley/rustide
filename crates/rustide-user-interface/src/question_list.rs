//! The [`QuestionList`] type: the list box of the question dialog (QUESTION-013).

use std::rc::Rc;

use gpui::{
    AnyElement, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, StatefulInteractiveElement as _,
    Styled as _, UniformListScrollHandle, Window, div, point, px, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;

use crate::{
    CommandDispatcher, OPEN_QUESTION_LINK, QuestionId, QuestionItem, TooltipView,
    asked_question::AskedQuestion,
    list_scroll_bar::ListScrollBar,
    question_dialog::QuestionDialog,
    question_row_text::{QuestionRowText, full_text_in_lines},
    scroll_source::Scrolled as _,
    to_color,
};

/// The border on either side of the list box.
const BORDER: f32 = 1.0;

/// The list box of the question dialog, with the keyboard focus it takes while it scrolls. It draws only the rows that can be seen.
#[derive(Debug)]
pub(crate) struct QuestionList {
    /// The question whose items it lists.
    question: Rc<AskedQuestion>,
    /// The list's focus.
    focus_handle: FocusHandle,
    /// Where the list is scrolled to.
    scroll: UniformListScrollHandle,
    /// Its scroll bar.
    scroll_bar: ListScrollBar,
}

impl QuestionList {
    /// Creates the list of the items of `question`.
    pub(crate) fn new(question: Rc<AskedQuestion>, focus_handle: FocusHandle) -> Self {
        Self { question, focus_handle, scroll: UniformListScrollHandle::new(), scroll_bar: ListScrollBar::default() }
    }

    /// Returns how wide the list box of `question` has to be so that its longest row fits. Only the row with the most characters is measured (QUESTION-030).
    pub(crate) fn needed_width(question: &AskedQuestion, theme: &Theme, window: &Window) -> Pixels {
        let length = |item: &QuestionItem| item.text.chars().count() + item.detail.as_ref().map_or(0, |detail| detail.chars().count());
        let Some(longest) = question.items.iter().max_by_key(|item| length(item)) else { return px(0.0) };
        let is_scrolling = Self::is_scrolling(question, px(theme.metrics.question_list_height.get()), theme);
        QuestionRowText::new(longest, Pixels::MAX, theme, window).width(theme) + chrome_width(is_scrolling, theme)
    }

    /// Returns whether the items of `question` need more room than a list box that is `height` high has.
    pub(crate) fn is_scrolling(question: &AskedQuestion, height: Pixels, theme: &Theme) -> bool {
        let rows = u16::try_from(question.items.len()).unwrap_or(u16::MAX);
        rows > 0 && px(theme.metrics.tree_row_height.get()) * f32::from(rows) > height - px(2.0 * BORDER)
    }

    /// Returns the list's focus.
    pub(crate) const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Returns the scroll bar, which the drag of its thumb changes.
    pub(crate) const fn scroll_bar(&mut self) -> &mut ListScrollBar {
        &mut self.scroll_bar
    }

    /// Scrolls as the key called `key` says; returns `false` when it is no key that scrolls (QUESTION-025).
    pub(crate) fn scroll_by_key(&self, key: &str, theme: &Theme) -> bool {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (position, maximum) = (handle.offset(), handle.max_offset().y);
        let row = px(theme.metrics.tree_row_height.get());
        let page = (handle.bounds().size.height - row).max(row);
        let target = match key {
            "up" => position.y + row,
            "down" => position.y - row,
            "pageup" => position.y + page,
            "pagedown" => position.y - page,
            "home" => px(0.0),
            "end" => -maximum,
            _ => return false,
        };
        handle.set_offset(point(position.x, target.clamp(-maximum, px(0.0))));
        true
    }

    /// Returns the list box, which is `width` wide and `height` high.
    pub(crate) fn render(&self, width: Pixels, height: Pixels, theme: &Theme, window: &Window, context: &Context<'_, QuestionDialog>) -> AnyElement {
        let colors = &theme.colors;
        let is_scrolling = Self::is_scrolling(&self.question, height, theme);
        let border = if self.focus_handle.is_focused(window) { colors.focus_outline } else { colors.dialog_list_border };
        let row_width = width - chrome_width(is_scrolling, theme);
        let (question, row_theme) = (Rc::clone(&self.question), theme.clone());
        let rows = uniform_list("question-rows", self.question.items.len(), move |range, rows_window, _| {
            let visible = question.items.iter().enumerate().skip(range.start).take(range.len());
            visible.map(|(index, item)| render_row((question.id, index), item, row_width, &row_theme, rows_window)).collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        let list = div()
            .id("question-list")
            .debug_selector(|| "question-list".to_owned())
            .relative()
            .w_full()
            .h(height)
            .flex_none()
            .border_1()
            .border_color(to_color(border))
            .bg(to_color(colors.dialog_fill))
            .child(div().size_full().pr(px(if is_scrolling { ListScrollBar::WIDTH } else { 0.0 })).child(rows));
        if !is_scrolling {
            return list.into_any_element();
        }
        let scroll = self.scroll.0.borrow().base_handle.with_rows_of(px(theme.metrics.tree_row_height.get()));
        let scroll_bar = self.scroll_bar.render(&scroll, "question-scroll-bar", QuestionDialog::scroll_bar, theme, context);
        list.track_focus(&self.focus_handle).child(scroll_bar).into_any_element()
    }
}

/// Returns how much of the width of a list box its rows' texts cannot use.
fn chrome_width(is_scrolling: bool, theme: &Theme) -> Pixels {
    let scroll_bar = if is_scrolling { ListScrollBar::WIDTH } else { 0.0 };
    px(2.0_f32.mul_add(BORDER + theme.metrics.dialog_list_text_inset.get(), scroll_bar))
}

/// Returns the row `index` of the question `question`, which shows `item` in a text that is at most `width` wide. A row that is cut has all of its text as the
/// tooltip.
fn render_row((question, index): (QuestionId, usize), item: &QuestionItem, width: Pixels, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let shown = QuestionRowText::new(item, width, theme, window);
    let detail = shown.detail.map(|detail| {
        let is_link = item.link.is_some();
        let color = if is_link { theme.colors.link_text } else { theme.colors.text_secondary };
        let shown_detail = div()
            .id(ElementId::Name(format!("question-item-{index}-detail").into()))
            .debug_selector(move || format!("question-item-{index}-detail"))
            .text_color(to_color(color))
            .whitespace_nowrap()
            .flex_none()
            .child(detail);
        if !is_link {
            return shown_detail;
        }
        shown_detail.cursor_pointer().on_click(move |_, _, click_app| {
            let arguments = CommandArguments::default().with("question", question.get().to_string()).with("item", index.to_string());
            CommandDispatcher::run(OPEN_QUESTION_LINK, &arguments, click_app);
        })
    });
    let row = div()
        .id(ElementId::Name(format!("question-item-{index}").into()))
        .debug_selector(move || format!("question-item-{index}"))
        .h(px(metrics.tree_row_height.get()))
        .w_full()
        .px(px(metrics.dialog_list_text_inset.get()))
        .flex()
        .items_center()
        .gap(px(metrics.question_detail_gap.get()))
        .overflow_hidden()
        .child(div().whitespace_nowrap().flex_none().font_weight(item.emphasis.weight()).text_size(px(item.emphasis.size(theme))).child(shown.text))
        .children(detail);
    if !shown.is_cut {
        return row.into_any_element();
    }
    let (tooltip_item, tooltip_theme) = (item.clone(), theme.clone());
    row.tooltip(move |tooltip_window, tooltip_app| {
        let lines = full_text_in_lines(&tooltip_item, width, &tooltip_theme, tooltip_window);
        TooltipView::builder(lines)(tooltip_window, tooltip_app)
    })
    .into_any_element()
}
