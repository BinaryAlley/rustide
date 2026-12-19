//! The [`ExpressionList`] type: the list that the button "(a)+" opens (FINDFILES-016, FINDFILES-075).

use gpui::{
    Anchor, AnyElement, Bounds, Context, EventEmitter, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, Expression, ExpressionTarget, RowHighlight,
    popup_layer::{PopupFocus, popup_backdrop, popup_panel},
    text_measure::text_width,
    to_color, to_pixels,
};

/// What the list of expressions tells its owner. The list is closed then, and the focus is back where it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionListEvent {
    /// Nothing was chosen: Esc, or a press outside the list.
    Dismissed,
    /// This text was chosen. The owner types it into its box ([`crate::TextField::type_text`]) and gives the box the focus.
    Chosen(&'static str),
}

/// The list of the expressions for a text, each with an explanation behind it. It hangs from the button that opened it, as far inside the window as it takes to
/// be seen whole, and holds the keyboard focus while it is open. Find in Files and Quick Find both show it.
#[derive(Debug)]
pub struct ExpressionList {
    /// The text that the expressions are for.
    target: ExpressionTarget,
    /// Where the button is in the window.
    button: Bounds<Pixels>,
    /// What tests find the rows by, with the index of the row behind it.
    name: &'static str,
    /// The highlighted row.
    highlight: RowHighlight,
    /// The list's own focus, and what held the focus before it opened.
    focus: PopupFocus,
    /// How far the rows are scrolled in a window that is too low for them.
    scroll: ScrollHandle,
}

impl EventEmitter<ExpressionListEvent> for ExpressionList {}

impl ExpressionList {
    /// Creates the list for `target` below the button that is at `button` in `window`, and gives it the focus. Tests find its rows as `name` with the row's
    /// index behind it.
    pub fn new(target: ExpressionTarget, button: Bounds<Pixels>, name: &'static str, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus = PopupFocus::take(window, context);
        Self { target, button, name, highlight: RowHighlight::default(), focus, scroll: ScrollHandle::new() }
    }

    /// Closes the list, which tells its owner `event`.
    fn close(&self, event: ExpressionListEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        self.focus.give_back(window, context);
        context.emit(event);
    }

    /// Handles a key: Up and Down go from row to row, Enter takes the highlighted one, and Esc closes the list. Tab does nothing, as the focus would leave the
    /// open list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let expressions = self.target.expressions();
        match event.keystroke.key.as_str() {
            "escape" => self.close(ExpressionListEvent::Dismissed, window, context),
            "enter" => {
                if let Some(expression) = self.highlight.row().and_then(|row| expressions.get(row)) {
                    self.close(ExpressionListEvent::Chosen(expression.text), window, context);
                }
            }
            "tab" => {}
            key => {
                if !self.highlight.press(key, expressions.len(), |_| true) {
                    return;
                }
                if let Some(row) = self.highlight.row() {
                    self.scroll.scroll_to_item(row);
                }
            }
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the row of `expression`, the `index`-th, whose explanation begins after `text_width` and a gap.
    fn render_row(&self, index: usize, expression: Expression, text_width: Pixels, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let (fill, border) = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
        let selector = format!("{}-{index}", self.name);
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex_none()
            .h(to_pixels(metrics.menu_row_height))
            .px(to_pixels(metrics.dialog_text_box_text_inset))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.menu_shortcut_gap))
            .whitespace_nowrap()
            .border_1()
            .border_color(transparent_black())
            .when(self.highlight.is_of_keys(index), |row| row.bg(fill).border_color(border))
            .when(self.highlight.follows_pointer(), |row| row.hover(move |style| style.bg(fill).border_color(border)))
            .child(div().flex_none().w(text_width).text_color(to_color(colors.text_primary)).child(expression.text))
            .child(div().flex_none().text_color(to_color(colors.text_secondary)).child(expression.explanation))
            .on_hover(context.listener(move |this, is_inside: &bool, _, hover_context| {
                this.highlight.point_to(index, *is_inside);
                hover_context.notify();
            }))
            .on_click(context.listener(move |this, _, click_window, click_context| {
                this.close(ExpressionListEvent::Chosen(expression.text), click_window, click_context);
            }))
            .into_any_element()
    }
}

impl Render for ExpressionList {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let list = context.entity().downgrade();
        let backdrop = popup_backdrop(window, move |_, press_window, app| {
            if list.update(app, |this, list_context| this.close(ExpressionListEvent::Dismissed, press_window, list_context)).is_err() {
                tracing::debug!("the list of expressions closed before its backdrop was pressed");
            }
        });
        let expressions = self.target.expressions();
        let widest = expressions.iter().map(|expression| text_width(window, &theme, expression.text)).fold(px(0.0), Pixels::max).ceil();
        let room = window.viewport_size();
        let rows = expressions.iter().enumerate().map(|(index, expression)| self.render_row(index, *expression, widest, &theme, context));
        // The rows scroll inside the border of the panel, so that it never covers one.
        let scrolled = div().id("expression-list").min_h_0().flex().flex_col().overflow_y_scroll().track_scroll(&self.scroll).children(rows);
        let panel = popup_panel(&theme).flex().flex_col().max_w(room.width).max_h(room.height).child(scrolled);
        let place = self.button.bottom_right();
        div()
            .id("expression-list-popup")
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(Self::key_down))
            .child(backdrop)
            .child(deferred(anchored().anchor(Anchor::TopRight).position(place).snap_to_window().child(panel)).with_priority(2))
    }
}
