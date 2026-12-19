//! The lists of expressions in the window "Find and Replace" (FINDFILES-016, FINDFILES-075).

use gpui::{AppContext as _, Context, Div, Focusable as _, ParentElement as _, Styled as _, Window, div};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{DialogButton, DialogButtonRole, EXPRESSIONS_LABEL, ExpressionList, ExpressionListEvent, ExpressionTarget, to_pixels};

use crate::{
    find_choice::FindChoice,
    find_control::FindControl,
    find_window::{FindWindow, LIST_ROW_NAME, OpenList, TextBox},
    find_window_parts::recorder,
    window_commands::SET_CHOICE,
};

impl FindWindow {
    /// Returns what the open list offers, if it is one of expressions.
    pub(crate) fn listed_expressions(&self) -> Option<ExpressionTarget> {
        let open = self.open_list.as_ref()?.control;
        ExpressionTarget::ALL.into_iter().find(|target| open == FindControl::Expressions(*target))
    }

    /// Opens the list of expressions for `target` below its button.
    pub(crate) fn open_expressions(&mut self, target: ExpressionTarget, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(button) = self.box_for(target).expressions_button.get() else { return };
        let list = context.new(|list_context| ExpressionList::new(target, button, LIST_ROW_NAME, window, list_context));
        let subscription = context.subscribe_in(&list, window, move |this, _, event: &ExpressionListEvent, event_window, event_context| {
            this.open_list = None;
            if let ExpressionListEvent::Chosen(text) = event {
                this.put_in(target, text, event_window, event_context);
            }
            event_context.notify();
        });
        self.open_list = Some(OpenList { control: FindControl::Expressions(target), popup: list.into(), _subscription: subscription });
        context.notify();
    }

    /// Returns the row with `text_box`, which is that of `choice`, and the button "(a)+" at its right while regular expressions are on.
    pub(crate) fn beside_expressions(&self, choice: FindChoice, text_box: Div, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let button = self.expressions_of(choice, context).and_then(|target| self.render_expressions_button(target, theme, context));
        let row = div().flex_none().flex().gap(to_pixels(theme.metrics.find_text_box_gap));
        row.child(div().flex_1().min_w_0().child(text_box)).children(button)
    }

    /// Returns the button that opens the list of expressions for `target`.
    fn render_expressions_button(&self, target: ExpressionTarget, theme: &Theme, context: &Context<'_, Self>) -> Option<Div> {
        let (metrics, find_window) = (&theme.metrics, context.entity());
        let handle = self.control_focus.of(FindControl::Expressions(target))?.clone();
        let selector = match target {
            ExpressionTarget::Text => "find-window-text-expressions-button",
            ExpressionTarget::NewText => "find-window-new-text-expressions-button",
        };
        // What is chosen in the list goes into the box, whose text the command changes.
        let button = DialogButton::new(EXPRESSIONS_LABEL.into(), SET_CHOICE, CommandArguments::default(), DialogButtonRole::Plain, handle)
            .with_size(metrics.find_expressions_button_width, metrics.find_text_box_height)
            .with_selector(selector)
            .pressed_by(move |window, app| find_window.update(app, |this, window_context| this.open_expressions(target, window, window_context)));
        Some(div().relative().flex_none().child(button).child(recorder(&self.box_for(target).expressions_button)))
    }

    /// Types `text` into the box of `target` at its caret, or over what is selected there, and gives the box the focus.
    fn put_in(&self, target: ExpressionTarget, text: &str, window: &mut Window, context: &mut Context<'_, Self>) {
        let field = self.box_for(target).field.clone();
        window.focus(&field.focus_handle(context), context);
        field.update(context, |typed, field_context| typed.type_text(text, field_context));
    }

    /// Returns the box that the expressions for `target` go into.
    const fn box_for(&self, target: ExpressionTarget) -> &TextBox {
        match target {
            ExpressionTarget::Text => &self.text_box,
            ExpressionTarget::NewText => &self.new_text_box,
        }
    }
}
