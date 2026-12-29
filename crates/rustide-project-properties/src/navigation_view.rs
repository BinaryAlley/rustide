//! The drawing of the navigation at the left of the page (PROJPROP-004).

use gpui::{
    Context, Div, ElementId, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{to_color, to_pixels};

use crate::{
    page_content::ShownRow,
    properties_commands::SHOW_SECTION,
    properties_document::{PropertiesDocument, SectionName, section_counts, section_names},
};

/// Returns the categories of `rows`, of which the one with the section at the top is open. `state` is that section, the one whose row was clicked last with
/// whether that was the row of its category, and whether a search goes on, which gives each row its number (PROJPROP-010).
pub(crate) fn render_navigation(
    rows: &[ShownRow],
    state: (Option<SectionName>, Option<(SectionName, bool)>, bool),
    theme: &Theme,
    context: &Context<'_, PropertiesDocument>,
) -> Div {
    let (at_top, clicked, is_searching) = state;
    let counts = section_counts(rows);
    let label = |name: &str, count: usize| if is_searching { format!("{name} ({count})") } else { name.to_owned() };
    let mut navigation = div()
        .debug_selector(|| "project-properties-navigation".to_owned())
        .flex_none()
        .w(to_pixels(theme.metrics.project_properties_navigation_width))
        .h_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .pl(to_pixels(theme.metrics.project_properties_margin));
    let mut category = None;
    for section in section_names(rows) {
        if category != Some(section.0) {
            category = Some(section.0);
            let count = counts.iter().filter(|(name, _)| name.0 == section.0).map(|(_, count)| count).sum();
            let is_clicked = clicked.is_some_and(|(known, is_category)| is_category && known.0 == section.0);
            navigation = navigation.child(render_entry(section, (label(section.0, count), true, is_clicked, false), theme, context));
        }
        if at_top.is_some_and(|top| top.0 == section.0) {
            let count = counts.get(&section).copied().unwrap_or_default();
            let is_clicked = clicked == Some((section, false));
            navigation = navigation.child(render_entry(section, (label(section.1, count), false, is_clicked, at_top == Some(section)), theme, context));
        }
    }
    navigation
}

/// Returns the row for `section`, or for its category: its label, whether it is the category, whether it was clicked last and whether it is at the top.
fn render_entry(
    section: SectionName,
    (label, is_category, is_clicked, is_at_top): (String, bool, bool, bool),
    theme: &Theme,
    context: &Context<'_, PropertiesDocument>,
) -> gpui::Stateful<Div> {
    let metrics = &theme.metrics;
    let selector = if is_category { format!("project-properties-category-{}", section.0) } else { format!("project-properties-section-{}", section.1) };
    let (height, indent) = if is_category {
        (metrics.project_properties_category_height, metrics.project_properties_set_bar_width)
    } else {
        (metrics.project_properties_section_height, metrics.project_properties_section_indent)
    };
    let click = context.listener(move |this: &mut PropertiesDocument, _, _, click_context| {
        this.note_click(section, is_category, click_context);
        let arguments = CommandArguments::default().with("category", section.0);
        this.run(SHOW_SECTION, if is_category { arguments } else { arguments.with("section", section.1) }, click_context);
    });
    div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector)
        .flex_none()
        .h(to_pixels(height))
        .pl(to_pixels(indent))
        .flex()
        .items_center()
        .whitespace_nowrap()
        .cursor_pointer()
        .when(is_clicked, |row| row.bg(to_color(theme.colors.project_properties_chosen_section_fill)))
        .when(is_at_top, |row| row.font_weight(gpui::FontWeight::BOLD))
        .child(label)
        .on_click(click)
}
