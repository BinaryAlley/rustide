//! The list of expressions of the box of Quick Find (QUICKFIND-015, FINDFILES-075).

use gpui::{App, AppContext as _, Context, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div};
use rustide_text_search::SearchOption;
use rustide_theme::Theme;
use rustide_user_interface::{EXPRESSIONS_LABEL, ExpressionList, ExpressionTarget, MenuPopupEvent, TooltipMemory, to_color};

use crate::{
    box_control::BoxControl,
    box_look::BoxLook,
    find_box::FindBox,
    find_box_parts::{centered, recorder, tooltip_shape},
};

/// What the button is known as.
const BUTTON: &str = "quick-find-expressions-button";

/// What the open list is known as.
const LIST: &str = "quick-find-expressions-list";

impl FindBox {
    /// Returns what the open list offers, if it is one of expressions.
    pub(crate) fn listed_expressions(&self, app: &App) -> Option<ExpressionTarget> {
        self.expressions.as_ref().map(|(list, _)| list.read(app).target())
    }

    /// Closes an open list of expressions when they are not offered for its text any more.
    pub(crate) fn withdraw_expressions(&self, context: &mut Context<'_, Self>) {
        let Some((list, _)) = &self.expressions else { return };
        let is_offered = self.offers_expressions(context) && (list.read(context).target() == ExpressionTarget::Text || self.is_replace_shown(context));
        if !is_offered {
            list.update(context, |withdrawn, list_context| withdrawn.withdraw(list_context));
        }
    }

    /// Returns the button "(a)+", which is there while expressions are on, and its list while that is open.
    pub(crate) fn render_expressions_button(&self, look: &BoxLook, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Option<Div> {
        if !self.offers_expressions(context) {
            return None;
        }
        let (colors, hover_fill) = (&theme.colors, to_color(theme.colors.find_box_hover_fill));
        let button = centered(BUTTON, theme.metrics.find_box_expressions_width)
            .debug_selector(|| BUTTON.to_owned())
            .relative()
            .hover(move |style| style.bg(hover_fill))
            .whitespace_nowrap()
            .text_color(to_color(colors.find_box_text))
            .child(EXPRESSIONS_LABEL)
            .child(recorder(&self.expressions_button_bounds))
            .on_click(context.listener(|this, _, click_window, click_context| this.open_expressions(click_window, click_context)));
        let tooltip = BoxControl::Expressions.tooltip(look);
        let with_tooltip = TooltipMemory::attach(button, BUTTON, move |_| tooltip.clone(), tooltip_shape(false, theme), window, context);
        Some(div().flex_none().h_full().child(with_tooltip).children(self.expressions.as_ref().map(|(list, _)| list.clone())))
    }

    /// Opens the list for the new text while the focus is there, and else that for the search text.
    fn open_expressions(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(button) = self.expressions_button_bounds.get() else { return };
        let is_in_new_text = self.new_text.is_focused(window, context);
        let (target, typed_in) = if is_in_new_text { (ExpressionTarget::NewText, &self.new_text) } else { (ExpressionTarget::Text, &self.text) };
        let (typed, zoom) = ((target, typed_in.field.clone()), self.zoom(context));
        let list = context.new(|list_context| ExpressionList::new(typed, button, LIST, window, list_context).at_zoom(zoom));
        let subscription = context.subscribe(&list, |this, _, event: &MenuPopupEvent, list_context| match event {
            MenuPopupEvent::Dismissed => {
                this.expressions = None;
                list_context.notify();
            }
        });
        self.open_list = None;
        self.expressions = Some((list, subscription));
        context.notify();
    }

    /// Returns whether the search text is a regular expression.
    fn offers_expressions(&self, app: &App) -> bool {
        let search = self.search.upgrade();
        search.is_some_and(|open| open.read(app).box_query().is_some_and(|query| query.unguarded().is_on(SearchOption::UseRegularExpressions)))
    }
}
