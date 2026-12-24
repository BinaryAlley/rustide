//! How the box of Quick Find is drawn (QUICKFIND-050, QUICKFIND-051, QUICKFIND-053).

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Context, CursorStyle, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_editor::ZoomLevel;
use rustide_text_search::SearchOption;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, DISABLED_ARROW_OPACITY, ToolbarButton, ToolbarButtonBounds, TooltipMemory, TooltipShape, corner_grip, icon_of_size, pointer_capture,
    returning_line, to_color, to_pixels,
};

use crate::{
    box_choice::BoxChoice,
    box_control::BoxControl,
    box_look::BoxLook,
    find_box::{BoxList, FindBox, set_choice_later},
    find_box_lists::render_backdrop,
    find_commands::{CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_REPLACE, REPLACE_ALL, REPLACE_NEXT},
    search_step::StepDirection,
};

/// What commands call an option, its icon, and its tooltip.
type OptionLook = (&'static str, &'static str, SharedString);

impl FindBox {
    /// Returns the first row: the switch to Replace, the search text, Find Next with its arrow, and Close.
    fn render_first_row(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let (metrics, zoom) = (&theme.metrics, self.zoom(context));
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(to_pixels(metrics.find_box_text_height))
            .mt(to_pixels(metrics.find_box_gap))
            .child(div().flex_none().w(to_pixels(metrics.find_box_text_left)).child(self.render_replace_switch(look, theme, window, context)))
            .child(self.render_text(look, theme, window, context))
            .child(
                buttons_beside_text(theme)
                    .child(render_find_button(look, zoom))
                    .child(self.render_menu_button(theme, window, context))
                    .child(div().flex_none().ml_auto().mr(px(1.0)).child(ToolbarButton::new(CLOSE, "close", BoxControl::Close.tooltip(look)).at_zoom(zoom))),
            )
    }

    /// Returns the row for the new text, which the form with Replace has (QUICKFIND-050): the text, Replace Next and Replace All.
    fn render_replace_row(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let (metrics, zoom) = (&theme.metrics, self.zoom(context));
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(to_pixels(metrics.find_box_text_height))
            .mt(to_pixels(metrics.find_box_gap))
            .pl(to_pixels(metrics.find_box_text_left))
            .child(self.render_new_text(look, theme, window, context))
            .child(
                buttons_beside_text(theme)
                    .child(ToolbarButton::new(REPLACE_NEXT, "replace-next", BoxControl::ReplaceNext.tooltip(look)).at_zoom(zoom))
                    .child(ToolbarButton::new(REPLACE_ALL, "replace-all", BoxControl::ReplaceAll.tooltip(look)).at_zoom(zoom)),
            )
    }

    /// Returns the new text with the arrow of its list. While it is empty and without the focus it shows "Replace...".
    fn render_new_text(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let colors = &theme.colors;
        let tooltip = BoxControl::NewText.tooltip(look);
        if !self.can_replace(context) {
            let disabled = self.render_disabled_new_text(look, theme, window, context);
            return TooltipMemory::attach(disabled, "quick-find-new-text", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context);
        }
        let list = BoxList::EarlierNewTexts;
        let is_list_open = self.open_list == Some(list);
        let shows_hint = self.new_text.field.read(context).text().is_empty() && !self.new_text.is_focused(window, context);
        let hint = div().absolute().inset_0().flex().items_center().text_color(to_color(colors.find_box_new_text_hint)).child("Replace...");
        let text_box = text_shape("quick-find-new-text", theme)
            .bg(to_color(if is_list_open { colors.find_box_text_open_fill } else { colors.find_box_new_text_fill }))
            .border_color(to_color(colors.find_box_new_text_border))
            .child(div().relative().flex_1().min_w_0().h_full().child(self.new_text.field.clone()).when(shows_hint, |area| area.child(hint)))
            .child(render_list_button(("quick-find-new-text-list-button", list), BoxControl::NewTextList.tooltip(look), theme, window, context))
            .child(recorder(&self.new_text.bounds))
            .when(is_list_open, |area| area.child(render_backdrop(window, context)).child(self.render_text_list(list, theme, context)));
        TooltipMemory::attach(text_box, "quick-find-new-text", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
    }

    /// Returns the new text of a box over a text that cannot be changed: it takes no focus and opens no list (QUICKFIND-036).
    fn render_disabled_new_text(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let colors = &theme.colors;
        let text = self.new_text.field.read(context).text().to_owned();
        let shown = if text.is_empty() { "Replace...".to_owned() } else { text };
        let arrow = icon_of_size("dropdown-arrow", theme.metrics.icon_size, window).opacity(DISABLED_ARROW_OPACITY);
        let button = centered("quick-find-new-text-list-button", theme.metrics.find_box_arrow_width).relative().child(arrow);
        let tooltip = BoxControl::NewTextList.tooltip(look);
        text_shape("quick-find-new-text", theme)
            .bg(to_color(colors.find_box_new_text_fill))
            .border_color(to_color(colors.find_box_new_text_border))
            .text_color(to_color(colors.text_disabled))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(shown))
            .child(TooltipMemory::attach(button, "quick-find-new-text-list-button", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context))
    }

    /// Returns the search text with the cross or the magnifier, and the arrow of its list.
    fn render_text(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let colors = &theme.colors;
        let list = BoxList::EarlierTexts;
        let is_list_open = self.open_list == Some(list);
        let fill = if is_list_open { colors.find_box_text_open_fill } else { colors.find_box_text_fill };
        let incremental_found = self.incremental_found(context);
        let is_wrong = incremental_found.map_or_else(|| look.is_wrong(), |is_found| !is_found);
        let border = if is_wrong { colors.find_box_wrong_border } else { fill };
        let text_box = text_shape("quick-find-text", theme)
            .bg(to_color(fill))
            .border_color(to_color(border))
            .child(
                div()
                    .debug_selector(|| "quick-find-text-field".to_owned())
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.text.field.clone())
                    .when(incremental_found.is_some(), |area| area.child(render_text_cover(look.query.unguarded().text.is_empty(), theme))),
            )
            .child(self.render_text_button(look, theme, window, context))
            .child(render_list_button(("quick-find-text-list-button", list), BoxControl::TextList.tooltip(look), theme, window, context))
            .child(recorder(&self.text.bounds))
            .when(is_list_open, |area| area.child(render_backdrop(window, context)).child(self.render_text_list(list, theme, context)));
        let tooltip = BoxControl::Text.tooltip(look);
        TooltipMemory::attach(text_box, "quick-find-text", move |_| tooltip.clone(), tooltip_shape(true, theme), window, context)
    }

    /// Returns the cross that empties the search text (QUICKFIND-053), or the magnifier while it is empty.
    fn render_text_button(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let button = centered("quick-find-text-button", theme.metrics.find_box_text_button_width);
        if self.text.field.read(context).text().is_empty() {
            return button.child(icon_of_size("search", theme.metrics.icon_size, window));
        }
        let cross = button
            .debug_selector(|| "quick-find-clear-text".to_owned())
            .relative()
            .child(icon_of_size("close", theme.metrics.icon_size, window))
            .on_click(context.listener(|_, _, _, click_context| set_choice_later(BoxChoice::TEXT, String::new(), click_context)));
        let tooltip = BoxControl::ClearText.tooltip(look);
        TooltipMemory::attach(cross, "quick-find-clear-text", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
    }

    /// Returns the arrow beside Find Next, which opens its menu, and the menu while it is open.
    fn render_menu_button(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let hover_fill = to_color(theme.colors.find_box_hover_fill);
        let button = centered("quick-find-find-next-menu-button", theme.metrics.find_box_menu_button_width)
            .debug_selector(|| "quick-find-find-next-menu-button".to_owned())
            .relative()
            .hover(move |style| style.bg(hover_fill))
            .child(icon_of_size("dropdown-arrow", theme.metrics.icon_size, window))
            .child(recorder(&self.menu_button_bounds))
            .on_click(context.listener(|this, _, click_window, click_context| this.open_menu(click_window, click_context)));
        div().flex_none().h_full().child(button).children(self.menu.as_ref().map(|(popup, _)| popup.clone()))
    }

    /// Returns the button that switches between the two forms (QUICKFIND-001).
    fn render_replace_switch(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let is_shown = self.is_replace_shown(context);
        let hover_fill = to_color(theme.colors.find_box_hover_fill);
        let size = theme.metrics.find_box_switch_size;
        let button = centered("quick-find-replace-switch", size)
            .debug_selector(|| format!("{QUICK_REPLACE}-button"))
            .h(to_pixels(size))
            .hover(move |style| style.bg(hover_fill))
            .child(icon_of_size(if is_shown { "chevron-up" } else { "chevron-down" }, theme.metrics.icon_size, window))
            .on_click(context.listener(|this, _, click_window, click_context| this.switch_replace(click_window, click_context)));
        let tooltip = BoxControl::ReplaceSwitch.tooltip(look);
        TooltipMemory::attach(button, "quick-find-replace-switch", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
    }

    /// Returns the last row: the options, with Preserve case in the form with Replace, then the button "(a)+" while expressions are on,
    /// and where to search.
    fn render_option_row(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let mut options = div().flex_none().flex().gap(to_pixels(metrics.find_box_gap));
        for option in SearchOption::ALL {
            let switch = context.listener(move |this: &mut Self, _: &ClickEvent, _, click_context| this.switch_option(option, click_context));
            options = options.child(render_option(look_of_option(option, look), look.query.unguarded().is_on(option), switch, (theme, window, context)));
        }
        let replace = self.replace_look(context).filter(|shown| shown.is_shown);
        let is_replace_shown = replace.is_some();
        if let Some(shown) = replace {
            let switch = context.listener(|this: &mut Self, _: &ClickEvent, _, click_context| this.switch_preserve_case(click_context));
            let look_of_preserve_case = (BoxChoice::PRESERVE_CASE, "preserve-case", BoxControl::PreserveCase.tooltip(look));
            options = options.child(render_option(look_of_preserve_case, shown.new_text.should_preserve_case, switch, (theme, window, context)));
        }
        options = options.children(self.render_expressions_button(look, theme, window, context));
        div()
            .flex_none()
            .flex()
            .h(to_pixels(metrics.find_box_option_size))
            .mt(to_pixels(if is_replace_shown { metrics.find_box_new_text_gap } else { metrics.find_box_gap }))
            .pl(to_pixels(metrics.find_box_text_left))
            .pr(to_pixels(metrics.find_box_place_right))
            .when(!is_replace_shown, |row| row.gap(to_pixels(metrics.find_box_button_gap)))
            .child(options)
            .child(self.render_place(look, theme, window, context))
    }

    /// Returns the control that says which place is searched, with the list of the places while that is open.
    fn render_place(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_open = self.open_list == Some(BoxList::Places);
        let (fill, arrow_fill) =
            if is_open { (colors.find_box_place_open_fill, colors.find_box_place_open_arrow_fill) } else { (colors.find_box_fill, colors.find_box_fill) };
        let label = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .pl(to_pixels(metrics.find_box_place_inset))
            .bg(to_color(fill))
            .text_color(to_color(colors.find_box_text))
            .child(look.place_label.clone());
        let arrow = centered("quick-find-place-arrow", metrics.find_box_arrow_width)
            .debug_selector(|| "quick-find-place-arrow".to_owned())
            .bg(to_color(arrow_fill))
            .child(icon_of_size("dropdown-arrow", theme.metrics.icon_size, window));
        let control = div()
            .id("quick-find-place")
            .debug_selector(|| "quick-find-place".to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .gap(px(1.0))
            .child(label)
            .child(arrow)
            .on_click(context.listener(|this, _, _, click_context| this.toggle_list(BoxList::Places, click_context)))
            .when(is_open, |area| area.child(render_backdrop(window, context)).child(self.render_place_list(theme, context)));
        let tooltip = BoxControl::Place.tooltip(look);
        TooltipMemory::attach(control, "quick-find-place", move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
    }

    /// Returns the grip in the lower left corner (QUICKFIND-054), above the line for the focus.
    fn render_grip(theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let metrics = &theme.metrics;
        let dots = div().absolute().left_0().bottom_0().size(to_pixels(metrics.find_box_grip_size));
        div()
            .id("quick-find-grip")
            .debug_selector(|| "quick-find-grip".to_owned())
            .absolute()
            .left_0()
            .bottom(to_pixels(metrics.find_box_line_height))
            .size(to_pixels(metrics.find_box_grip_area))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(MouseButton::Left, context.listener(|this, event, _, press_context| this.start_drag(event, press_context)))
            .child(dots.child(corner_grip(true, to_color(theme.colors.find_box_glyph))))
    }
}

impl Render for FindBox {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.pass_focus_on(window, context);
        let zoom = self.zoom(context);
        if let Some((menu, _)) = &self.menu {
            menu.update(context, |popup, menu_context| popup.set_zoom(zoom, menu_context));
        }
        let factor = zoom.factor();
        let theme = ActiveTheme::of(context).over_text_at(factor);
        let colors = &theme.colors;
        // The box goes with the search, so there is one whenever it is drawn.
        let Some(look) = self.search.upgrade().and_then(|search| search.read(context).look(context)) else { return div() };
        let is_small = self.incremental_found(context).is_some();
        let is_focused = self.text.is_focused(window, context) || self.new_text.is_focused(window, context);
        self.follow_focus(is_focused, context);
        let has_new_text = self.is_replace_shown(context);
        let bottom_line = render_bottom_line(&look, is_focused, &theme, context);
        let following_drag = self.drag.map(|_| {
            let (moved, released) = (context.entity(), context.entity());
            pointer_capture(
                move |event, _, app| moved.update(app, |this, move_context| this.drag_to(event.position.x, move_context)),
                move |event, _, app| released.update(app, |this, up_context| this.end_drag(event, up_context)),
            )
        });
        div()
            .debug_selector(|| "quick-find-box".to_owned())
            .relative()
            .w(px(self.width(context) * factor))
            .max_w_full()
            .flex()
            .flex_col()
            .bg(to_color(colors.find_box_fill))
            .border_l_1()
            .border_r_1()
            .border_b_1()
            .border_color(to_color(colors.find_box_border))
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .capture_key_down(context.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, context.listener(Self::pressed))
            .child(self.render_first_row(&look, &theme, window, context))
            .children(has_new_text.then(|| self.render_replace_row(&look, &theme, window, context)))
            .children((!is_small).then(|| self.render_option_row(&look, &theme, window, context)))
            .child(bottom_line)
            .children((!is_small).then(|| Self::render_grip(&theme, context)))
            .child(recorder(&self.bounds))
            .children(following_drag)
    }
}

/// Returns the line along the bottom edge of a box with `look`, which shows that the box `is_focused`, or that something runs (QUICKFIND-050).
fn render_bottom_line(look: &BoxLook, is_focused: bool, theme: &Theme, app: &App) -> Div {
    let height = theme.metrics.find_box_line_height;
    let line = div().flex_none().mt(to_pixels(theme.metrics.find_box_gap)).h(to_pixels(height));
    if look.takes_long {
        line.debug_selector(|| "quick-find-progress".to_owned()).child(returning_line("quick-find-progress-part", height, app))
    } else if is_focused {
        line.debug_selector(|| "quick-find-focus-line".to_owned()).bg(to_color(theme.colors.find_box_focus_line))
    } else {
        line
    }
}

/// Returns the shape of the tooltips in a box that is drawn with `theme`: as large as the box, and with a long line going on in the next one when
/// `is_wrapped`.
pub(crate) const fn tooltip_shape(is_wrapped: bool, theme: &Theme) -> TooltipShape {
    TooltipShape { is_wrapped, zoom_factor: theme.metrics.zoom_factor, line_height: None }
}

/// Returns the room beside one of the two texts, which is as wide for both, so that the texts are as wide as each other.
fn buttons_beside_text(theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    div().flex_none().flex().items_center().w(to_pixels(metrics.find_box_buttons_width)).h_full().pl(to_pixels(metrics.find_box_button_gap))
}

/// Returns the shape of one of the two texts, known as `name`, without its colors.
fn text_shape(name: &'static str, theme: &Theme) -> Stateful<Div> {
    let metrics = &theme.metrics;
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        // The border is inside what was measured.
        .pl(to_pixels(metrics.find_box_text_inset) - px(1.0))
        .border_1()
        .text_color(to_color(theme.colors.find_box_text))
        .line_height(to_pixels(metrics.find_box_caret_height))
}

/// Returns what lies over the search text in the small form of the box, where nobody can type in it (QUICKFIND-037), with the hint while it `is_empty`.
fn render_text_cover(is_empty: bool, theme: &Theme) -> Div {
    let hint = div().debug_selector(|| "quick-find-text-hint".to_owned()).child("Find...");
    div().absolute().inset_0().occlude().flex().items_center().text_color(to_color(theme.colors.find_box_new_text_hint)).children(is_empty.then_some(hint))
}

/// Returns the button that goes to the next match, or to the previous one after Find Previous (QUICKFIND-052). It is known by the same name either way.
fn render_find_button(look: &BoxLook, zoom: ZoomLevel) -> Div {
    let tooltip = BoxControl::FindNext.tooltip(look);
    match look.direction {
        StepDirection::Next => div().child(ToolbarButton::new(FIND_NEXT, "find-next", tooltip).at_zoom(zoom)),
        StepDirection::Previous => {
            div().debug_selector(|| format!("{FIND_NEXT}-button")).child(ToolbarButton::new(FIND_PREVIOUS, "find-previous", tooltip).at_zoom(zoom))
        }
    }
}

/// Returns the arrow at the end of a text, known as `name`, which opens `list` and has `tooltip`.
fn render_list_button(
    (name, list): (&'static str, BoxList),
    tooltip: SharedString,
    theme: &Theme,
    window: &mut Window,
    context: &mut Context<'_, FindBox>,
) -> Stateful<Div> {
    let button = centered(name, theme.metrics.find_box_arrow_width)
        .debug_selector(move || name.to_owned())
        .relative()
        .child(icon_of_size("dropdown-arrow", theme.metrics.icon_size, window))
        .on_click(context.listener(move |this, _, _, click_context| this.toggle_list(list, click_context)));
    TooltipMemory::attach(button, name, move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
}

/// Returns what commands call `option`, its icon, and its tooltip in a box with `look`.
fn look_of_option(option: SearchOption, look: &BoxLook) -> OptionLook {
    let icon_name = match option {
        SearchOption::MatchCase => "match-case",
        SearchOption::MatchWholeWord => "match-whole-word",
        SearchOption::UseRegularExpressions => "use-regular-expressions",
    };
    (option.name(), icon_name, BoxControl::Option(option).tooltip(look))
}

/// Returns the button of an option, with a frame while it `is_on` (QUICKFIND-051), which `switch` switches.
fn render_option(
    (option, icon_name, tooltip): OptionLook,
    is_on: bool,
    switch: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    (theme, window, context): (&Theme, &mut Window, &mut Context<'_, FindBox>),
) -> Stateful<Div> {
    let name = format!("quick-find-option-{option}");
    let selector = name.clone();
    let hover_fill = to_color(theme.colors.find_box_hover_fill);
    let button = centered(name.clone(), theme.metrics.find_box_option_size)
        .debug_selector(move || selector)
        .relative()
        .border_2()
        .border_color(if is_on { to_color(theme.colors.find_box_option_frame) } else { transparent_black() })
        .hover(move |style| style.bg(hover_fill))
        .child(icon_of_size(icon_name, theme.metrics.icon_size, window))
        .on_click(switch);
    TooltipMemory::attach(button, &name, move |_| tooltip.clone(), tooltip_shape(false, theme), window, context)
}

/// Returns a part known as `name` that is `width` wide and as high as its row, with what it shows in its middle.
pub(crate) fn centered(name: impl Into<SharedString>, width: LogicalPixels) -> Stateful<Div> {
    div().id(name.into()).flex_none().w(to_pixels(width)).h_full().flex().items_center().justify_center().overflow_hidden()
}

/// Returns an element that records in `bounds` where the one is that it is in, with the borders at its sides.
pub(crate) fn recorder(bounds: &ToolbarButtonBounds) -> impl IntoElement + use<> {
    let recorded = Rc::clone(bounds);
    // A child is placed inside the border.
    let outside = px(-1.0);
    canvas(move |drawn, _, _| recorded.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().bottom_0().left(outside).right(outside)
}
