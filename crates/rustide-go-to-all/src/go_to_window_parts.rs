//! How the box is drawn (GOTOALL-002, GOTOALL-006, GOTOALL-011, GOTOALL-013).

use std::{ops::Range, rc::Rc};

use gpui::{
    ClickEvent, Context, Div, Focusable as _, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, StyledText, Window, canvas, div, prelude::FluentBuilder as _, px, transparent_black, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_text_search::SearchOption;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, FileAccess, ListScrollBar, Scrolled as _, dialog_frame_with_buttons, dialog_text_box, dialog_title_button, icon, to_color, to_pixels,
};

use crate::{
    MAXIMUM_ROW_COUNT,
    box_session::BoxSession,
    found_row::FoundRow,
    go_to_commands::{GO, SELECT_ROW, SET_FILTER, TOGGLE_OPTION, TOGGLE_PREVIEW},
    go_to_window::{GoToWindow, HEADING, run},
    search_filter::SearchFilter,
};

/// The options for text in the order of their buttons, each with its icon.
const OPTIONS: [(SearchOption, &str); 3] = [
    (SearchOption::UseRegularExpressions, "use-regular-expressions"),
    (SearchOption::MatchWholeWord, "match-whole-word"),
    (SearchOption::MatchCase, "match-case"),
];

/// What the middle of the box says before anything was typed and no file was open.
const FIRST_HINT: &str = "Type a part of the name of a file, a type or a member, or a text to find in the solution.";

impl GoToWindow {
    /// Returns the text field with the options for text and the button of the scope.
    fn render_field(&self, session: &BoxSession, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (metrics, filter) = (&theme.metrics, session.query().filter);
        let options = OPTIONS.into_iter().filter(|_| filter == Some(SearchFilter::Text)).map(|(option, icon_name)| {
            let arguments = CommandArguments::default().with("option", option.name());
            small_button((option.name(), icon_name), session.choices.is_on(option), theme, window)
                .on_click(move |_, _, app| run(TOGGLE_OPTION, &arguments, app))
        });
        let recorded = Rc::clone(&self.scope_button);
        let scope = small_button(("go-to-all-scope", session.choices.scope(filter).icon()), false, theme, window)
            .child(canvas(move |drawn_at, _, _| recorded.set(Some(drawn_at)), |_, (), _, _| {}).absolute().inset_0())
            .on_click(context.listener(|this, _, click_window, click_context| this.open_scope_menu(click_window, click_context)));
        let field = dialog_text_box(&self.field, SharedString::default(), window, context)
            .debug_selector(|| "go-to-all-field".to_owned())
            .h(to_pixels(metrics.go_to_all_field_height))
            .w_full()
            .children(options)
            .child(scope);
        div().flex_none().px(to_pixels(metrics.go_to_all_inset)).pt(to_pixels(metrics.go_to_all_inset)).child(field)
    }

    /// Returns the filter buttons, with what says that more may follow at the right end (GOTOALL-006, GOTOALL-012).
    fn render_filters(&self, session: &BoxSession, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let current = session.query().filter;
        let button = |filter: SearchFilter| {
            let is_on = current == Some(filter);
            let arguments = CommandArguments::default().with("filter", if is_on { "none" } else { filter.name() });
            div()
                .id(filter.name())
                .debug_selector(move || format!("go-to-all-filter-{}", filter.name()))
                .flex_none()
                .h(to_pixels(metrics.go_to_all_filter_height))
                .px(px(6.0))
                .gap(px(4.0))
                .flex()
                .items_center()
                .border_1()
                .border_color(if is_on { to_color(colors.accent) } else { transparent_black() })
                .hover(|hovered| hovered.bg(to_color(colors.go_to_all_row_fill)))
                .child(icon(filter.icon(), window))
                .child(format!("{} ({})", filter.name(), filter.prefix()))
                .on_click(move |_, _, app| run(SET_FILTER, &arguments, app))
        };
        let incomplete = self.feature.read(context).is_incomplete(context).then(|| {
            div()
                .debug_selector(|| "go-to-all-incomplete".to_owned())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(icon("message", window))
                .child("Incomplete results")
        });
        div()
            .flex_none()
            .h(to_pixels(metrics.go_to_all_filter_row_height))
            .px(to_pixels(metrics.go_to_all_inset))
            .flex()
            .items_center()
            .gap(px(4.0))
            .children(SearchFilter::WITH_BUTTON.map(button))
            .child(div().flex_1())
            .children(incomplete)
    }

    /// Returns the results, or what is said in their place.
    fn render_results(&self, session: &BoxSession, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let area = div().relative().flex_1().min_h_0();
        if session.rows.is_empty() || session.message.is_some() {
            let (message, addition) = message_of(session);
            return area
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .px(px(24.0))
                .child(div().debug_selector(|| "go-to-all-message".to_owned()).text_center().child(message).children(addition.map(|text| div().child(text))));
        }
        let count = session.rows.len().saturating_add(usize::from(session.has_more));
        let view = context.entity();
        let rows = move |range: Range<usize>, window: &mut Window, app: &mut gpui::App| -> Vec<Stateful<Div>> {
            let row_theme = ActiveTheme::of(app);
            let shown = view.read(app);
            let Some(searched) = shown.feature.read(app).session.as_ref() else { return Vec::new() };
            let access = FileAccess::now(app);
            range
                .map(|position| match searched.rows.get(position) {
                    Some(row) => render_row(row, (position, position == searched.selected), (&row_theme, &access), window),
                    None => render_last_row(&row_theme),
                })
                .collect()
        };
        let handle = self.scroll_handle();
        let has_bar = self.scroll_bar.is_needed(&handle);
        let list = uniform_list("go-to-all-rows", count, rows).track_scroll(&self.scroll).size_full().when(has_bar, |list| list.pr(px(ListScrollBar::WIDTH)));
        let bar = has_bar.then(|| {
            self.scroll_bar.render(
                &handle.with_rows_of(to_pixels(theme.metrics.go_to_all_row_height)),
                "go-to-all-scroll-bar",
                |this: &mut Self| &mut this.scroll_bar,
                theme,
                context,
            )
        });
        area.child(list).child(self.scroll_bar.keep_in_step(&handle, has_bar, context)).children(bar)
    }

    /// Returns the preview of the selected row (GOTOALL-013), or nothing when it is switched off or there are no results.
    fn render_preview(session: &BoxSession, theme: &Theme, window: &Window) -> Option<Div> {
        if !session.choices.shows_preview || session.rows.is_empty() {
            return None;
        }
        let metrics = &theme.metrics;
        let area = div().flex_none().h(to_pixels(metrics.go_to_all_preview_height)).w_full().flex().flex_col();
        let Some(preview) = &session.preview else { return Some(area) };
        let heading = div()
            .debug_selector(|| "go-to-all-preview-heading".to_owned())
            .flex_none()
            .h(to_pixels(metrics.go_to_all_preview_heading_height))
            .px(to_pixels(metrics.go_to_all_inset))
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(icon(preview.row.icon, window))
            .child(div().min_w_0().truncate().child(preview.row.title.clone()));
        Some(area.child(heading).child(div().flex_1().min_h_0().child(preview.editor.clone())))
    }
}

impl Render for GoToWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        // The keyboard stays in the field, whatever is clicked (GOTOALL-014).
        let field_focus = self.field.focus_handle(context);
        if self.scope_menu.is_none() && !field_focus.is_focused(window) && window.is_window_active() {
            window.defer(context, move |focus_window, app| focus_window.focus(&field_focus, app));
        }
        let eye =
            dialog_title_button(("go-to-all-preview", "eye"), window, context).on_click(|_, _, app| run(TOGGLE_PREVIEW, &CommandArguments::default(), app));
        let area = div().id("go-to-all").flex().flex_col().size_full().min_h_0().capture_key_down(context.listener(Self::press_key));
        let area = if let Some(session) = &self.feature.read(context).session {
            let (field, preview) = (self.render_field(session, &theme, window, context), Self::render_preview(session, &theme, window));
            let results = self.render_results(session, &theme, context);
            area.child(field).child(self.render_filters(session, &theme, window, context)).child(results).children(preview)
        } else {
            area
        };
        let colors = (theme.colors.go_to_all_fill, theme.colors.go_to_all_border);
        let body = div().child(area.children(self.scope_menu.as_ref().map(|(menu, _)| menu.clone())));
        dialog_frame_with_buttons((HEADING.into(), vec![eye]), &self.give_up, body, colors, window, context)
    }
}

/// Returns a small button in the field, called `name`, with the icon `icon_name`, and a frame while it `is_on`.
fn small_button((name, icon_name): (&'static str, &'static str), is_on: bool, theme: &Theme, window: &Window) -> Stateful<Div> {
    let colors = &theme.colors;
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .relative()
        .flex_none()
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(if is_on { to_color(colors.accent) } else { transparent_black() })
        .hover(|hovered| hovered.bg(to_color(colors.go_to_all_row_fill)))
        .child(icon(icon_name, window))
}

/// Returns `text` with the parts `marks` in bold.
fn marked(text: String, marks: &[Range<usize>]) -> StyledText {
    let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
    StyledText::new(text).with_highlights(marks.iter().filter(|mark| !mark.is_empty()).map(|mark| (mark.clone(), bold)))
}

/// Returns the row at `position` (GOTOALL-011). A click selects it and a double click goes to it (GOTOALL-015).
fn render_row(row: &FoundRow, (position, is_selected): (usize, bool), (theme, access): (&Theme, &FileAccess), window: &Window) -> Stateful<Div> {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let fill = to_color(colors.go_to_all_row_fill);
    let first = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(icon(row.icon, window))
        .child(div().flex_1().min_w_0().truncate().child(marked(row.title.clone(), &row.title_marks)))
        .child(div().flex_none().text_color(to_color(colors.text_secondary)).child(row.detail.clone()));
    let second = div().pl(px(22.0)).truncate().text_color(to_color(colors.text_secondary)).child(marked(row.place.text(access), row.place.marks()));
    div()
        .id(("go-to-all-row", position))
        .debug_selector(move || format!("go-to-all-row-{position}"))
        .h(to_pixels(metrics.go_to_all_row_height))
        .w_full()
        .px(to_pixels(metrics.go_to_all_inset))
        .flex()
        .flex_col()
        .justify_center()
        .border_1()
        .border_color(if is_selected { to_color(colors.go_to_all_selected_row_border) } else { transparent_black() })
        .when(is_selected, |selected| selected.bg(fill))
        .hover(move |hovered| hovered.bg(fill))
        .child(first)
        .child(second)
        .on_click(move |event: &ClickEvent, _, app| {
            run(SELECT_ROW, &CommandArguments::default().with("row", position.to_string()), app);
            if event.click_count() > 1 {
                run(GO, &CommandArguments::default(), app);
            }
        })
}

/// Returns the row behind the last one, which says that there are more.
fn render_last_row(theme: &Theme) -> Stateful<Div> {
    div()
        .id("go-to-all-last-row")
        .debug_selector(|| "go-to-all-last-row".to_owned())
        .h(to_pixels(theme.metrics.go_to_all_row_height))
        .px(to_pixels(theme.metrics.go_to_all_inset))
        .flex()
        .items_center()
        .text_color(to_color(theme.colors.text_secondary))
        .child(format!("Only the first {MAXIMUM_ROW_COUNT} results are shown. Type more to narrow the search."))
}

/// Returns what the middle of the box says when there is no row to show, and a second line for it (GOTOALL-005, GOTOALL-012).
fn message_of(session: &BoxSession) -> (String, Option<String>) {
    let query = session.query();
    if let Some(message) = &session.message {
        return (message.unguarded().clone(), None);
    }
    if query.is_empty() {
        return (query.filter.map_or(FIRST_HINT, SearchFilter::hint).to_owned(), None);
    }
    if session.is_searching() {
        return ("Searching...".to_owned(), None);
    }
    let addition = query.filter.map(|filter| format!("The filter {} is on, so nothing else was searched.", filter.name()));
    ("No results found".to_owned(), addition)
}
