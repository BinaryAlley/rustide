//! The window "Find and Replace" with the keyboard (FINDFILES-006, FINDFILES-079).

use gpui::{App, Context, FocusHandle, Focusable as _, KeyDownEvent, Window};
use rustide_user_interface::{DialogKey, TextField, move_focus};

use crate::{
    find_choice::FindChoice,
    find_control::FindControl,
    find_page::FindPage,
    find_window::{FindWindow, close, set_choice},
};

impl FindWindow {
    /// Handles a key that the control with the focus has left alone: a box with a text takes Enter, Esc and what is typed itself.
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let focused = self.focused_control(window, context);
        match DialogKey::of(event) {
            Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) => self.move_focus(key == DialogKey::NextControl, window, context),
            Some(DialogKey::Confirm) => self.press_control(focused, true, window, context),
            Some(DialogKey::Press) => {
                if focused.is_none_or(|control| self.text_box_of(control).is_some()) {
                    // It is typed.
                    return;
                }
                self.press_control(focused, false, window, context);
            }
            Some(DialogKey::GiveUp) => context.defer(close),
            None => {
                let choice = focused.and_then(FindControl::choice_with_list).filter(|_| opens_list(event));
                let Some(opened) = choice else { return };
                self.open_list(opened, window, context);
            }
        }
        context.stop_propagation();
    }

    /// Returns the control that has the focus in `window`.
    pub(crate) fn focused_control(&self, window: &Window, app: &App) -> Option<FindControl> {
        self.controls(app).into_iter().find(|control| self.focus_of(*control, app).is_some_and(|handle| handle.is_focused(window)))
    }

    /// Returns the focus handle of `control`.
    pub(crate) fn focus_of(&self, control: FindControl, app: &App) -> Option<FocusHandle> {
        self.text_box_of(control).map(|text_box| text_box.field.focus_handle(app)).or_else(|| self.control_focus.of(control).cloned())
    }

    /// Gives the focus to the next control that can be used, or to the one before unless `is_forward`. A text that gets it so is selected, as with a click.
    fn move_focus(&self, is_forward: bool, window: &mut Window, context: &mut Context<'_, Self>) {
        let usable = self.controls(context).into_iter().filter(|control| self.is_usable(*control, context));
        let handles: Vec<FocusHandle> = usable.filter_map(|control| self.focus_of(control, context)).collect();
        move_focus(&handles, is_forward, window, context);
        if let Some(text_box) = self.focused_control(window, context).and_then(|control| self.text_box_of(control)) {
            text_box.field.update(context, TextField::select_all);
        }
    }

    /// Does what Enter means in `control`, when it `is_enter`, or Space. Enter presses the default button unless the control is a button or a page.
    fn press_control(&mut self, control: Option<FindControl>, is_enter: bool, window: &mut Window, context: &mut Context<'_, Self>) {
        let find_window = context.entity();
        match control {
            Some(FindControl::Page(page)) => context.defer(move |app| set_choice(FindChoice::Page, page.name(), app)),
            Some(control @ FindControl::Part(part)) if !is_enter => {
                if self.is_usable(control, context) {
                    context.defer(move |app| set_choice(FindChoice::DocumentPart, part.name(), app));
                }
            }
            Some(FindControl::Expressions(target)) => self.open_expressions(target, window, context),
            Some(FindControl::Button(command)) => context.defer(move |app| Self::press(&find_window, command, app)),
            Some(FindControl::Choice(choice)) if !is_enter => {
                if choice.is_check_box() && self.is_usable(FindControl::Choice(choice), context) {
                    let value = (!self.is_on(choice, context)).to_string();
                    context.defer(move |app| set_choice(choice, &value, app));
                }
            }
            Some(FindControl::Choice(_) | FindControl::Part(_)) | None => {
                if is_enter {
                    let command = self.default_command(context);
                    context.defer(move |app| Self::press(&find_window, command, app));
                }
            }
        }
    }
}

impl FindControl {
    /// Returns the choice that the control changes, when it is a box with a list.
    fn choice_with_list(self) -> Option<FindChoice> {
        match self {
            Self::Choice(choice) => {
                let has_list = matches!(choice, FindChoice::Text | FindChoice::NewText | FindChoice::LookIn | FindChoice::FileTypes | FindChoice::AppendWindow);
                has_list.then_some(choice)
            }
            Self::Page(FindPage::Find | FindPage::Replace) | Self::Part(_) | Self::Expressions(_) | Self::Button(_) => None,
        }
    }
}

/// Returns whether the key of `event` opens the list of a box: arrow down alone or with Alt.
fn opens_list(event: &KeyDownEvent) -> bool {
    let modifiers = event.keystroke.modifiers;
    event.keystroke.key == "down" && !(modifiers.control || modifiers.shift || modifiers.platform || modifiers.function)
}
