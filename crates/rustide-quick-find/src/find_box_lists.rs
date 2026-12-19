//! The lists that open from the box of Quick Find (QUICKFIND-052, QUICKFIND-055).

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, deferred, div,
    prelude::FluentBuilder as _, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{SharedSearch, popup_backdrop, popup_panel, to_color, to_pixels};

use crate::{
    box_choice::BoxChoice,
    box_look::BoxLook,
    box_place::BoxPlace,
    find_box::{FindBox, run, set_choice_later},
    find_commands::{FIND_IN_FILES, has_find_in_files},
};

/// The most characters of an earlier text that its row draws. More never fit, and a text can be long.
const MOST_DRAWN: usize = 200;

impl FindBox {
    /// Returns the list of the earlier texts, the latest first, and "Find In Files..." at its end.
    pub(crate) fn render_text_list(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let hover_fill = to_color(colors.highlight_fill);
        let width = self.text_bounds.get().map_or_default(|bounds| bounds.size.width) - to_pixels(metrics.find_box_text_list_difference);
        let row = || {
            let drawn = div().flex_none().h(to_pixels(metrics.find_box_text_row_height)).flex().items_center().overflow_hidden().whitespace_nowrap();
            drawn.pl(to_pixels(metrics.find_box_text_inset)).text_color(to_color(colors.find_box_text))
        };
        let earlier = SharedSearch::earlier_texts(context);
        let texts = earlier.texts().iter().enumerate().map(|(index, text)| {
            let chosen = text.clone();
            row()
                .id(("quick-find-text-list-row", index))
                .debug_selector(move || format!("quick-find-text-list-row-{index}"))
                .hover(move |style| style.bg(hover_fill))
                .child(text.chars().take(MOST_DRAWN).collect::<String>())
                .on_click(context.listener(move |this, _, _, click_context| {
                    this.close_list(click_context);
                    set_choice_later(BoxChoice::TEXT, chosen.clone(), click_context);
                }))
        });
        let line = (!earlier.texts().is_empty()).then(|| div().flex_none().h(px(1.0)).bg(to_color(colors.find_box_text_open_fill)));
        let heading = row().debug_selector(|| "quick-find-text-list-heading".to_owned()).text_color(to_color(colors.find_box_heading)).child("Search options");
        let find_in_files = has_find_in_files(context).then(|| {
            row()
                .id("quick-find-find-in-files-row")
                .debug_selector(|| format!("{FIND_IN_FILES}-row"))
                .hover(move |style| style.bg(hover_fill))
                .child("Find In Files...")
                .on_click(context.listener(|this, _, _, click_context| {
                    this.close_list(click_context);
                    click_context.defer(|app| run(FIND_IN_FILES, app));
                }))
        });
        let list = popup_panel(theme)
            .debug_selector(|| "quick-find-text-list".to_owned())
            .occlude()
            .absolute()
            // It hangs from the inside of the border.
            .top(to_pixels(metrics.find_box_text_height) - px(1.0))
            .left(px(-1.0))
            .w(width)
            .flex()
            .flex_col()
            .children(texts)
            .children(line)
            .child(heading)
            .children(find_in_files);
        deferred(list).with_priority(2).into_any_element()
    }
}

/// Returns what lies under an open list of the box and closes it when it is pressed.
pub(crate) fn render_backdrop(window: &Window, context: &Context<'_, FindBox>) -> AnyElement {
    let find_box = context.entity();
    popup_backdrop(window, move |_, _, app| find_box.update(app, FindBox::close_list))
}

/// Returns the list of the places that can be searched, as wide as their control. Those that cannot be searched yet are red (AGENTS.md rule 30).
pub(crate) fn render_place_list(look: &BoxLook, theme: &Theme, context: &Context<'_, FindBox>) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let hover_fill = to_color(colors.highlight_fill);
    let rows = BoxPlace::available(look.has_lines_selected, context).enumerate().map(|(index, place)| {
        let is_implemented = place.is_implemented();
        let color = if is_implemented { colors.find_box_text } else { colors.not_implemented_text };
        let label = div()
            .text_color(to_color(color))
            .child(place.label())
            .when(!is_implemented, |red| red.debug_selector(move || format!("quick-find-place-list-row-{index}-not-implemented")));
        div()
            .id(("quick-find-place-list-row", index))
            .debug_selector(move || format!("quick-find-place-list-row-{index}"))
            .flex_none()
            .h(to_pixels(metrics.find_box_place_row_height))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .pl(to_pixels(metrics.find_box_place_inset))
            .when(place == BoxLook::place(), |row| row.bg(to_color(colors.find_box_chosen_place_fill)))
            .hover(move |style| style.bg(hover_fill))
            .child(label)
            .on_click(context.listener(move |this, _, _, click_context| {
                this.close_list(click_context);
                set_choice_later(BoxChoice::PLACE, place.name().to_owned(), click_context);
            }))
    });
    let list = popup_panel(theme)
        .debug_selector(|| "quick-find-place-list".to_owned())
        .occlude()
        .absolute()
        .top(to_pixels(metrics.find_box_option_size))
        .left_0()
        .right_0()
        .border_color(to_color(colors.find_box_place_list_border))
        .flex()
        .flex_col()
        .children(rows);
    deferred(list).with_priority(2).into_any_element()
}
