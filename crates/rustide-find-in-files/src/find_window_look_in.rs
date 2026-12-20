//! Typing into the box Look in of the window "Find and Replace" (FINDFILES-082).

use gpui::{Context, Entity, KeyDownEvent, Window};
use rustide_commands::CommandArguments;
use rustide_user_interface::{MenuPopup, TextField};

use crate::{
    find_choice::FindChoice,
    find_control::FindControl,
    find_window::{FindWindow, run},
    window_commands::{LOOK_IN_TEXT, SET_CHOICE},
};

impl FindWindow {
    /// Takes over what the user typed into the box. When it is the beginning of a row of the list, the first such row completes it: the rest is put in and
    /// selected, and the row is marked in the list if that is open.
    pub(crate) fn look_in_changed(&mut self, context: &mut Context<'_, Self>) {
        let typed = self.look_in_box.take_over(context);
        let was_extended = self.look_in_box.field.read(context).was_extended();
        let rows = if was_extended { self.places(context).rows(context) } else { Vec::new() };
        let completed = rows.into_iter().enumerate().find_map(|(row, (_, label))| Some((row, rest_after(&typed, &label)?, label)));
        if let Some((_, rest, label)) = &completed {
            self.look_in_box.shown_text.clone_from(label);
            self.look_in_box.field.update(context, |field, field_context| {
                field.set_text(label, field_context);
                field.select_range(*rest..label.len(), field_context);
            });
        }
        if let Some(list) = self.list_beside_text() {
            list.update(context, |open, list_context| open.mark_row(completed.map(|(row, ..)| row), list_context));
        }
        let arguments = CommandArguments::default().with("choice", LOOK_IN_TEXT).with("value", self.look_in_box.shown_text.clone());
        context.defer(move |app| run(SET_CHOICE, &arguments, app));
    }

    /// Gives a key to the list of the box while that is open, before the text in the box gets it.
    pub(crate) fn give_key_to_list(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(list) = self.list_beside_text()
            && list.update(context, |open, list_context| open.press_key(event, window, list_context))
        {
            context.stop_propagation();
        }
    }

    /// Opens the list of the box and selects the whole text, after a click into it.
    pub(crate) fn look_in_clicked(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.list_beside_text().is_none() {
            self.look_in_box.field.update(context, TextField::select_all);
            self.open_list(FindChoice::LookIn, window, context);
        }
    }

    /// Returns the open list of the box, beside which the user goes on typing.
    fn list_beside_text(&self) -> Option<Entity<MenuPopup>> {
        let open = self.open_list.as_ref().filter(|open| open.control == FindControl::Choice(FindChoice::LookIn))?;
        open.popup.clone().downcast().ok()
    }
}

/// Returns where in `label` the rest begins when `typed` is its beginning, in any case.
fn rest_after(typed: &str, label: &str) -> Option<usize> {
    let mut rest = label.char_indices();
    for character in typed.chars() {
        let (_, found) = rest.next()?;
        if !found.to_lowercase().eq(character.to_lowercase()) {
            return None;
        }
    }
    Some(rest.offset())
}

#[cfg(test)]
#[path = "../tests/unit/find_window_look_in.rs"]
mod tests;
