//! How the lists that open from the box of Quick Find are drawn (QUICKFIND-052, QUICKFIND-055).

use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    deferred, div, prelude::FluentBuilder as _, px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{popup_backdrop, popup_panel, to_color, to_pixels};

use crate::{
    find_box::{BoxList, FindBox, ListRow},
    find_commands::{FIND_IN_FILES, REPLACE_IN_FILES},
};

/// What the parts of the list of earlier texts are known as.
const TEXT_LIST: &str = "quick-find-text-list";

/// What the parts of the list of earlier new texts are known as.
const NEW_TEXT_LIST: &str = "quick-find-new-text-list";

/// The most characters of an earlier text that its row draws. More never fit, and a text can be long.
const MOST_DRAWN: usize = 200;

impl FindBox {
    /// Returns `list`, which is that of the earlier texts or of the earlier new ones: the latest first, and "Find In Files..." or "Replace In Files..." at its
    /// end, below the heading.
    pub(crate) fn render_text_list(&self, list: BoxList, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let (name, text) = if list == BoxList::EarlierNewTexts { (NEW_TEXT_LIST, &self.new_text) } else { (TEXT_LIST, &self.text) };
        let width = text.bounds.get().map_or_default(|bounds| bounds.size.width) - to_pixels(metrics.find_box_text_list_difference);
        let (texts, others): (Vec<_>, Vec<_>) =
            self.rows_of(list, context).into_iter().enumerate().partition(|(_, row)| matches!(row, ListRow::Text(_) | ListRow::NewText(_)));
        let line = (!texts.is_empty()).then(|| div().flex_none().h(px(1.0)).bg(to_color(colors.find_box_text_open_fill)));
        let heading = row_shape(metrics.find_box_text_row_height, metrics.find_box_text_inset)
            .debug_selector(move || format!("{name}-heading"))
            .text_color(to_color(colors.find_box_heading))
            .child("Search options");
        let panel = popup_panel(theme)
            .debug_selector(move || name.to_owned())
            .occlude()
            .absolute()
            // It hangs from the inside of the border.
            .top(to_pixels(metrics.find_box_text_height) - px(1.0))
            .left(px(-1.0))
            .w(width)
            .flex()
            .flex_col()
            .children(texts.into_iter().map(|(index, row)| self.render_list_row(index, row, theme, context)))
            .children(line)
            .child(heading)
            .children(others.into_iter().map(|(index, row)| self.render_list_row(index, row, theme, context)));
        deferred(panel).with_priority(2).into_any_element()
    }

    /// Returns the list of the places that can be searched, as wide as its longest row, but never narrower than its control (QUICKFIND-030).
    pub(crate) fn render_place_list(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let rows = self.rows_of(BoxList::Places, context).into_iter().enumerate();
        let list = popup_panel(theme)
            .debug_selector(|| "quick-find-place-list".to_owned())
            .occlude()
            .absolute()
            .top(to_pixels(theme.metrics.find_box_option_size))
            .left_0()
            .min_w_full()
            .border_color(to_color(theme.colors.find_box_place_list_border))
            .flex()
            .flex_col()
            .children(rows.map(|(index, row)| self.render_list_row(index, row, theme, context)));
        deferred(list).with_priority(2).into_any_element()
    }

    /// Returns the row `row`, the `index`-th that can be chosen in its list. A place that cannot be searched yet is red (AGENTS.md rule 30).
    fn render_list_row(&self, index: usize, row: ListRow, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let highlight_fill = to_color(colors.highlight_fill);
        let text_size = (metrics.find_box_text_row_height, metrics.find_box_text_inset);
        let place_size = (metrics.find_box_place_row_height, metrics.find_box_place_inset);
        let (name, label, (height, inset)) = match &row {
            ListRow::Text(text) => (format!("{TEXT_LIST}-row-{index}"), text.chars().take(MOST_DRAWN).collect::<String>(), text_size),
            ListRow::NewText(text) => (format!("{NEW_TEXT_LIST}-row-{index}"), text.chars().take(MOST_DRAWN).collect(), text_size),
            ListRow::FindInFiles => (format!("{FIND_IN_FILES}-row"), "Find In Files...".to_owned(), text_size),
            ListRow::ReplaceInFiles => (format!("{REPLACE_IN_FILES}-row"), "Replace In Files...".to_owned(), text_size),
            ListRow::Place(place) => (format!("quick-find-place-list-row-{index}"), place.label().to_owned(), place_size),
        };
        let (is_red, is_chosen) = match row {
            ListRow::Text(_) | ListRow::FindInFiles | ListRow::NewText(_) | ListRow::ReplaceInFiles => (false, false),
            ListRow::Place(place) => (!place.is_implemented(), place == self.place(context)),
        };
        let (selector, red_selector) = (name.clone(), format!("{name}-not-implemented"));
        row_shape(height, inset)
            .id(name)
            .debug_selector(move || selector)
            .text_color(to_color(if is_red { colors.not_implemented_text } else { colors.find_box_text }))
            .when(is_chosen, |element| element.bg(to_color(colors.find_box_chosen_place_fill)))
            .when(self.highlight.is_of_keys(index), |element| element.bg(highlight_fill))
            .when(self.highlight.follows_pointer(), |element| element.hover(move |style| style.bg(highlight_fill)))
            .child(div().child(label).when(is_red, |element| element.debug_selector(move || red_selector)))
            .on_hover(context.listener(move |this, is_inside: &bool, _, hover_context| this.point_to_row(index, *is_inside, hover_context)))
            .on_click(context.listener(move |this, _, _, click_context| this.choose_row(row.clone(), click_context)))
    }
}

/// Returns what lies under an open list of the box and closes it when it is pressed.
pub(crate) fn render_backdrop(window: &Window, context: &Context<'_, FindBox>) -> AnyElement {
    let find_box = context.entity();
    popup_backdrop(window, move |_, _, app| find_box.update(app, FindBox::close_list))
}

/// Returns the shape of a row of a list, `height` high, whose text begins after `inset`.
fn row_shape(height: LogicalPixels, inset: LogicalPixels) -> Div {
    div().flex_none().h(to_pixels(height)).px(to_pixels(inset)).flex().items_center().overflow_hidden().whitespace_nowrap()
}
