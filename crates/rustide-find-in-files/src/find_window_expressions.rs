//! The lists of expressions in the window "Find and Replace" (FINDFILES-016, FINDFILES-075).

use gpui::{AppContext as _, Context, Div, ParentElement as _, Styled as _, Window, div};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{DialogButton, DialogButtonRole, EXPRESSIONS_LABEL, ExpressionList, ExpressionTarget, MenuPopupEvent, to_pixels};

use crate::{
    find_choice::FindChoice,
    find_control::FindControl,
    find_window::{FindWindow, OpenList, TextBox},
    find_window_parts::recorder,
    window_commands::SET_CHOICE,
};

/// What tests find a list of expressions by. Its rows have the names of those of the other lists.
const LIST_NAME: &str = "find-window-list";

impl FindWindow {
    /// Returns what the open list offers, if it is one of expressions.
    pub(crate) fn listed_expressions(&self) -> Option<ExpressionTarget> {
        let open = self.open_list.as_ref()?.control;
        ExpressionTarget::ALL.into_iter().find(|target| open == FindControl::Expressions(*target))
    }

    /// Closes an open list of expressions when its button is not there any more.
    pub(crate) fn withdraw_expressions(&self, context: &mut Context<'_, Self>) {
        let Some(open) = self.open_list.as_ref().filter(|open| !self.controls(context).contains(&open.control)) else { return };
        if let Ok(list) = open.popup.clone().downcast::<ExpressionList>() {
            list.update(context, |withdrawn, list_context| withdrawn.withdraw(list_context));
        }
    }

    /// Opens the list of expressions for `target` below its button.
    pub(crate) fn open_expressions(&mut self, target: ExpressionTarget, window: &mut Window, context: &mut Context<'_, Self>) {
        let text_box = self.box_for(target);
        let Some(button) = text_box.expressions_button.get() else { return };
        let typed = (target, text_box.field.clone());
        let list = context.new(|list_context| ExpressionList::new(typed, button, LIST_NAME, window, list_context));
        let subscription = context.subscribe(&list, |this, _, event: &MenuPopupEvent, list_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                list_context.notify();
            }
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

    /// Returns the box that the expressions for `target` go into.
    const fn box_for(&self, target: ExpressionTarget) -> &TextBox {
        match target {
            ExpressionTarget::Text => &self.text_box,
            ExpressionTarget::NewText => &self.new_text_box,
        }
    }
}
