//! How a kind of project is drawn in the list: [`kind_card`] (NEWPROJ-012, NEWPROJ-070).

use gpui::{AnyElement, App, Div, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, StyledText, Window, div};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, project_kind_picture, to_color, to_pixels};

use crate::{kind_rows::KindRows, usual_kind::language_text};

/// How many lines the description of a kind can have.
const DESCRIPTION_LINE_COUNT: usize = 2;

/// Returns what stands in the row at `position` of `rows`: the picture with the mark of the language over it, the name, the description and the labels. The
/// parts that the search found are marked in all texts.
pub(crate) fn kind_card(rows: &KindRows, position: usize, window: &Window, app: &App) -> AnyElement {
    let Some(row) = rows.row_at(position) else { return div().into_any_element() };
    let theme = ActiveTheme::of(app);
    let metrics = &theme.metrics;
    let found = HighlightStyle { background_color: Some(to_color(theme.colors.search_match_fill)), ..HighlightStyle::default() };
    let marked = |text: &str| StyledText::new(text.to_owned()).with_highlights(rows.search().parts_of(text).into_iter().map(|part| (part, found)));
    let mark = row.mark.map(|name| div().absolute().inset_0().child(project_kind_picture(name, window, app)));
    let picture = div()
        .absolute()
        .top(to_pixels(metrics.project_kind_row_inset))
        .left(to_pixels(metrics.project_kind_picture_left))
        .child(project_kind_picture(row.picture, window, app))
        .children(mark);
    let labels: Vec<Div> = row.labels().map(|text| kind_label(marked(text), &theme)).collect();
    let description = div()
        .debug_selector(move || format!("project-kind-description-{position}"))
        .w_full()
        .line_clamp(DESCRIPTION_LINE_COUNT)
        .text_ellipsis()
        .child(marked(&row.description));
    let texts = div()
        .size_full()
        .flex()
        .flex_col()
        .pl(to_pixels(metrics.project_kind_text_left))
        .pr(to_pixels(metrics.project_dialog_margin))
        .py(to_pixels(metrics.project_kind_row_inset))
        .line_height(to_pixels(metrics.project_kind_line_height))
        .child(div().flex_none().truncate().child(marked(&row.kind.name)))
        .child(description)
        .child(div().flex_none().flex().mt(to_pixels(metrics.project_kind_label_gap)).gap(to_pixels(metrics.project_kind_label_gap)).children(labels));
    div().relative().size_full().child(picture).child(texts).into_any_element()
}

/// Returns what stands in the row at `position` of `rows`, which are the kinds used last: the name and the language (NEWPROJ-112).
pub(crate) fn used_kind_card(rows: &KindRows, position: usize, _window: &Window, app: &App) -> AnyElement {
    let Some(row) = rows.row_at(position) else { return div().into_any_element() };
    let theme = ActiveTheme::of(app);
    let language = row.kind.language.as_deref().map(|name| kind_label(language_text(name).to_owned(), &theme).flex_none());
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(to_pixels(theme.metrics.project_kind_label_gap))
        .px(to_pixels(theme.metrics.project_kind_row_inset))
        .child(div().min_w_0().truncate().child(row.kind.name.clone()))
        .children(language)
        .into_any_element()
}

/// Returns a small label of a kind with `text` in it.
pub(crate) fn kind_label(text: impl IntoElement, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    div()
        .min_w_0()
        .truncate()
        .h(to_pixels(metrics.project_kind_label_height))
        .line_height(to_pixels(metrics.project_kind_label_height))
        .px(to_pixels(metrics.project_kind_label_padding))
        .rounded(to_pixels(metrics.project_kind_label_rounding))
        .bg(to_color(theme.colors.card_label_fill))
        .child(text)
}
