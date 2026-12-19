//! How the box of Quick Find is drawn (QUICKFIND-050, QUICKFIND-051, QUICKFIND-053).

use std::rc::Rc;

use gpui::{
    Context, CursorStyle, Div, Focusable as _, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::CommandId;
use rustide_text_search::SearchOption;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, ToolbarButton, ToolbarButtonBounds, TooltipMemory, corner_grip, icon, pointer_capture, to_color, to_pixels,
};

use crate::{
    box_choice::BoxChoice,
    box_look::BoxLook,
    find_box::{BoxList, FindBox, run, set_choice_later},
    find_box_lists::{render_backdrop, render_place_list},
    find_commands::{CLOSE, FIND_NEXT},
};

/// The command that opens the box with a row for a new text (QUICKFIND-001).
const QUICK_REPLACE: CommandId = CommandId::new("edit.quick-replace");

impl FindBox {
    /// Returns the first row: the switch to Replace, the search text, Find Next with its arrow, and Close.
    fn render_first_row(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(to_pixels(metrics.find_box_text_height))
            .mt(to_pixels(metrics.find_box_gap))
            .child(div().flex_none().w(to_pixels(metrics.find_box_text_left)).child(render_replace_switch(theme, window, context)))
            .child(self.render_text(look, theme, window, context))
            .child(div().flex_none().ml(to_pixels(metrics.find_box_button_gap)).child(ToolbarButton::new(FIND_NEXT, "find-next", "Find Next (F3)")))
            .child(self.render_menu_button(theme, window, context))
            .child(div().flex_none().mr(px(1.0)).child(ToolbarButton::new(CLOSE, "close", "Close (Esc)")))
    }

    /// Returns the search text with the number of matches, the cross or the magnifier, and the arrow of its list.
    fn render_text(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Stateful<Div> {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_list_open = self.open_list == Some(BoxList::EarlierTexts);
        let fill = if is_list_open { colors.find_box_text_open_fill } else { colors.find_box_text_fill };
        let border = if look.error.is_some() { colors.wrong_field } else { fill };
        let number = div().flex_none().whitespace_nowrap().text_color(to_color(colors.find_box_glyph)).child(look.number_text());
        let list_button = centered("quick-find-text-list-button", metrics.find_box_arrow_width)
            .debug_selector(|| "quick-find-text-list-button".to_owned())
            .child(icon("dropdown-arrow", window))
            .on_click(context.listener(|this, _, _, click_context| this.toggle_list(BoxList::EarlierTexts, click_context)));
        let text_box = div()
            .id("quick-find-text")
            .debug_selector(|| "quick-find-text".to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            // The border is inside what was measured.
            .pl(to_pixels(metrics.find_box_text_inset) - px(1.0))
            .bg(to_color(fill))
            .border_1()
            .border_color(to_color(border))
            .text_color(to_color(colors.find_box_text))
            .line_height(to_pixels(metrics.find_box_caret_height))
            .child(div().flex_1().min_w_0().h_full().child(self.field.clone()))
            .child(number)
            .child(self.render_text_button(theme, window, context))
            .child(list_button)
            .child(recorder(&self.text_bounds))
            .when(is_list_open, |area| area.child(render_backdrop(window, context)).child(self.render_text_list(theme, context)));
        let tooltip = SharedString::from(look.error.clone().unwrap_or_else(|| "Search term".to_owned()));
        TooltipMemory::attach(text_box, "quick-find-text", move |_| tooltip.clone(), true, window, context)
    }

    /// Returns the cross that empties the search text (QUICKFIND-053), or the magnifier while it is empty.
    fn render_text_button(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let button = centered("quick-find-text-button", theme.metrics.find_box_text_button_width);
        if self.field.read(context).text().is_empty() {
            return button.child(icon("search", window));
        }
        button
            .debug_selector(|| "quick-find-clear-text".to_owned())
            .child(icon("close", window))
            .on_click(context.listener(|_, _, _, click_context| set_choice_later(BoxChoice::TEXT, String::new(), click_context)))
    }

    /// Returns the arrow beside Find Next, which opens its menu, and the menu while it is open.
    fn render_menu_button(&self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let hover_fill = to_color(theme.colors.find_box_hover_fill);
        let button = centered("quick-find-find-next-menu-button", theme.metrics.find_box_menu_button_width)
            .debug_selector(|| "quick-find-find-next-menu-button".to_owned())
            .relative()
            .hover(move |style| style.bg(hover_fill))
            .child(icon("dropdown-arrow", window))
            .child(recorder(&self.menu_button_bounds))
            .on_click(context.listener(|this, _, click_window, click_context| this.open_menu(click_window, click_context)));
        let with_tooltip = TooltipMemory::attach(button, "quick-find-find-next-menu-button", |_| "Find options".into(), false, window, context);
        div().flex_none().h_full().child(with_tooltip).children(self.menu.as_ref().map(|(popup, _)| popup.clone()))
    }

    /// Returns the second row: the options, then where to search.
    fn render_second_row(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let mut options = div().flex_none().flex().gap(to_pixels(metrics.find_box_gap));
        for option in SearchOption::ALL {
            options = options.child(render_option(option, look.query.is_on(option), theme, window, context));
        }
        div()
            .flex_none()
            .flex()
            .h(to_pixels(metrics.find_box_option_size))
            .mt(to_pixels(metrics.find_box_gap))
            .pl(to_pixels(metrics.find_box_text_left))
            .pr(to_pixels(metrics.find_box_place_right))
            .gap(to_pixels(metrics.find_box_button_gap))
            .child(options)
            .child(self.render_place(look, theme, window, context))
    }

    /// Returns the control that says where to search, with its list while that is open.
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
            .child(BoxLook::place().label());
        let arrow = centered("quick-find-place-arrow", metrics.find_box_arrow_width)
            .debug_selector(|| "quick-find-place-arrow".to_owned())
            .bg(to_color(arrow_fill))
            .child(icon("dropdown-arrow", window));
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
            .when(is_open, |area| area.child(render_backdrop(window, context)).child(render_place_list(look, theme, context)));
        TooltipMemory::attach(control, "quick-find-place", |_| "Where to search".into(), false, window, context)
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
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        // The box goes with the search, so there is one whenever it is drawn.
        let Some(look) = self.search.upgrade().and_then(|search| search.read(context).look(context)) else { return div() };
        let is_focused = self.field.focus_handle(context).is_focused(window);
        let focus_line = div()
            .flex_none()
            .mt(to_pixels(metrics.find_box_gap))
            .h(to_pixels(metrics.find_box_line_height))
            .when(is_focused, |line| line.bg(to_color(colors.find_box_focus_line)).debug_selector(|| "quick-find-focus-line".to_owned()));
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
            .w(px(self.width(context)))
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
            .child(self.render_second_row(&look, &theme, window, context))
            .child(focus_line)
            .child(Self::render_grip(&theme, context))
            .child(recorder(&self.bounds))
            .children(following_drag)
    }
}

/// Returns the button that switches to Replace, marked while that is not implemented (AGENTS.md rule 30).
fn render_replace_switch(theme: &Theme, window: &mut Window, context: &mut Context<'_, FindBox>) -> Stateful<Div> {
    let is_implemented = CommandDispatcher::is_implemented(context, QUICK_REPLACE);
    let hover_fill = to_color(theme.colors.find_box_hover_fill);
    let wash = div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash));
    let size = theme.metrics.find_box_switch_size;
    let button = centered("quick-find-replace-switch", size)
        .debug_selector(|| format!("{QUICK_REPLACE}-button"))
        .relative()
        .h(to_pixels(size))
        .hover(move |style| style.bg(hover_fill))
        .child(div().relative().child(icon("chevron-down", window)).when(!is_implemented, |glyph| glyph.child(wash)))
        .on_click(|_, _, app| run(QUICK_REPLACE, app));
    TooltipMemory::attach(button, "quick-find-replace-switch", |_| "Switch to Replace (Ctrl+H)".into(), false, window, context)
}

/// Returns the button of `option`, with a frame while it `is_on` (QUICKFIND-051).
fn render_option(option: SearchOption, is_on: bool, theme: &Theme, window: &mut Window, context: &mut Context<'_, FindBox>) -> Stateful<Div> {
    let (icon_name, tooltip) = match option {
        SearchOption::MatchCase => ("match-case", "Match case (Alt+C)"),
        SearchOption::MatchWholeWord => ("match-whole-word", "Match whole word (Alt+W)"),
        SearchOption::UseRegularExpressions => ("use-regular-expressions", "Use regular expressions (Alt+E)"),
    };
    let name = format!("quick-find-option-{}", option.name());
    let selector = name.clone();
    let hover_fill = to_color(theme.colors.find_box_hover_fill);
    let button = centered(name.clone(), theme.metrics.find_box_option_size)
        .debug_selector(move || selector)
        .relative()
        .border_2()
        .border_color(if is_on { to_color(theme.colors.find_box_option_frame) } else { transparent_black() })
        .hover(move |style| style.bg(hover_fill))
        .child(icon(icon_name, window))
        .on_click(context.listener(move |this, _, _, click_context| this.switch_option(option, click_context)));
    TooltipMemory::attach(button, &name, move |_| tooltip.into(), false, window, context)
}

/// Returns a part known as `name` that is `width` wide and as high as its row, with what it shows in its middle.
fn centered(name: impl Into<SharedString>, width: LogicalPixels) -> Stateful<Div> {
    div().id(name.into()).flex_none().w(to_pixels(width)).h_full().flex().items_center().justify_center().overflow_hidden()
}

/// Returns an element that records in `bounds` where the one is that it is in, with the borders at its sides.
fn recorder(bounds: &ToolbarButtonBounds) -> impl IntoElement + use<> {
    let recorded = Rc::clone(bounds);
    // A child is placed inside the border.
    let outside = px(-1.0);
    canvas(move |drawn, _, _| recorded.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().bottom_0().left(outside).right(outside)
}
