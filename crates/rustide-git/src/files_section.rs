//! What the sections of the Git Changes window and the files of two compared commits have in common: the filter box, the "..." button with its menu, and the
//! columns of the list view (GITCHANGES-080 to GITCHANGES-082, COMPARE-078).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, ElementId, Entity, Focusable as _, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px, transparent_black,
};
use rustide_commands::MenuItem;
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, MenuGeometry, MenuRowShape, SettingsRegistry, TextField, TextFieldStyle, ToolbarButtonBounds, TooltipView, TreeColumn,
    TreeColumns, icon, icon_of_size, text_width, to_color, to_pixels,
};

use crate::git_settings::CHANGES_FILTER_SHOWN;

/// Returns an empty filter box, which keeps the focus when it is clicked (GITCHANGES-082).
pub(crate) fn new_filter_field<View: 'static>(context: &mut Context<'_, View>) -> Entity<TextField> {
    let style = {
        let theme = ActiveTheme::of(context);
        TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        }
    };
    context.new(|field_context| TextField::new("", style, field_context).keeping_focus())
}

/// Returns the box around `field`: as wide as the rows, with its placeholder in gray and a magnifier at its right end (GITCHANGES-082). Its debug selector
/// ends with `name`. A click into it runs `on_focus` after the field got the keyboard.
pub(crate) fn filter_box(
    name: &str,
    field: &Entity<TextField>,
    on_focus: impl Fn(&mut App) + 'static,
    theme: &Theme,
    window: &Window,
    app: &App,
) -> AnyElement {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let selector = format!("git-filter-{name}");
    let icon_selector = format!("{selector}-icon");
    let shows_placeholder = field.read(app).text().is_empty();
    let placeholder = filter_placeholder(format!("{selector}-placeholder"), theme);
    let focus = field.read(app).focus_handle(app);
    let glyph = icon_of_size("search", metrics.git_changes_filter_glyph_size, window).debug_selector(move || icon_selector);
    let text_room =
        metrics.git_changes_filter_glyph_size.get() + metrics.git_changes_filter_glyph_right.get() + metrics.git_changes_filter_text_glyph_gap.get();
    div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector)
        .relative()
        .flex_none()
        .w_full()
        .h(to_pixels(metrics.git_changes_filter_height))
        .mt(to_pixels(metrics.git_changes_filter_gap))
        .bg(to_color(colors.search_box_fill))
        .border_1()
        .border_color(to_color(colors.search_box_border))
        .on_mouse_down(MouseButton::Left, move |_, click_window, click_app| {
            if !click_window.default_prevented() {
                click_window.focus(&focus, click_app);
                on_focus(click_app);
                click_window.prevent_default();
            }
        })
        .child(
            div()
                .size_full()
                .pl(to_pixels(metrics.git_changes_filter_text_inset))
                .pr(px(text_room))
                .flex()
                .items_center()
                .text_color(to_color(colors.search_box_text))
                .child(field.clone()),
        )
        .children(shows_placeholder.then_some(placeholder))
        .child(div().absolute().right(to_pixels(metrics.git_changes_filter_glyph_right)).top_0().bottom_0().flex().items_center().child(glyph))
        .into_any_element()
}

/// Returns the "..." button with the debug selector `selector`, which records where it is drawn in `bounds` and runs `on_click` (GITCHANGES-080).
pub(crate) fn options_button(
    selector: String,
    is_implemented: bool,
    bounds: &ToolbarButtonBounds,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let button = div()
        .id(ElementId::Name(selector.clone().into()))
        .debug_selector(move || selector)
        .relative()
        .flex_none()
        .size(to_pixels(theme.metrics.git_changes_section_header_button))
        .flex()
        .items_center()
        .justify_center()
        .child(chevron_with_wash("additional-operations", !is_implemented, theme, window))
        .child(record_bounds(Rc::clone(bounds)))
        .on_click(on_click)
        .tooltip(TooltipView::builder_below(move |_| SharedString::from("Options"), Rc::clone(bounds), false));
    style_header_button(button, theme)
}

/// Returns how wide the menu with `rows` is drawn, so that it can end at a right edge (GITCHANGES-080).
pub(crate) fn menu_width(rows: &[MenuItem], theme: &Theme, window: &Window, app: &App) -> f32 {
    let shapes: Vec<MenuRowShape> =
        rows.iter().map(|item| if matches!(item, MenuItem::Separator) { MenuRowShape::Separator } else { MenuRowShape::Item }).collect();
    let longest_label = rows
        .iter()
        .filter_map(|item| match item {
            MenuItem::Command(id) => Some(CommandDispatcher::label(app, *id)),
            MenuItem::CommandRow(row) => {
                Some(row.shown_label().map_or_else(|| CommandDispatcher::label(app, row.command), |label| SharedString::from(label.to_owned())))
            }
            MenuItem::DisabledCommand(_) | MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => None,
        })
        .map(|label| f32::from(text_width(window, theme, &label)))
        .fold(0.0_f32, f32::max);
    MenuGeometry::new(&shapes, longest_label, 0.0, &theme.metrics).width
}

/// Returns the columns Name and Path of the list view (GITCHANGES-081).
pub(crate) const fn list_columns(metrics: &ThemeMetrics) -> TreeColumns {
    TreeColumns {
        first: TreeColumn { id: "name", heading: "Name" },
        second: TreeColumn { id: "path", heading: "Path" },
        first_width: metrics.git_changes_list_path_offset,
    }
}

/// Returns the label of the row that shows or hides the filter box, which says what it does now (GITCHANGES-080).
pub(crate) fn filter_row_label(app: &App) -> SharedString {
    SharedString::from(if SettingsRegistry::get(app, &CHANGES_FILTER_SHOWN) { "Hide Filter" } else { "Show Filter" })
}

/// Returns `glyph` in its 16 px square, under the not-implemented wash when `is_marked` (NOTDONE-003).
pub(crate) fn chevron_with_wash(name: &'static str, is_marked: bool, theme: &Theme, window: &Window) -> Div {
    let glyph = div().relative().child(icon(name, window));
    if is_marked { glyph.child(div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash))) } else { glyph }
}

/// Returns `button` with the border and the fill of a header button under the pointer (THEMEDARK-168).
pub(crate) fn style_header_button(button: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    let fill = to_color(theme.colors.git_header_button_hover_fill);
    let border = to_color(theme.colors.git_header_button_hover_border);
    button.border_1().border_color(transparent_black()).hover(move |style| style.bg(fill).border_color(border))
}

/// Returns an element that records the bounds it is drawn at in `bounds`.
pub(crate) fn record_bounds(bounds: ToolbarButtonBounds) -> AnyElement {
    let cell = bounds;
    canvas(move |drawn, _, _| cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full().into_any_element()
}

/// Returns the gray placeholder text of the filter box with the debug selector `selector` (GITCHANGES-082).
fn filter_placeholder(selector: String, theme: &Theme) -> Div {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    div()
        .debug_selector(move || selector)
        .absolute()
        .left(to_pixels(metrics.git_changes_filter_text_inset))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .text_color(to_color(colors.git_box_placeholder))
        .child("Type here to filter the list")
}
