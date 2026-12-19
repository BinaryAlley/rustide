//! What the window "Find and Replace" shows and how the user changes it (FINDFILES-003, FINDFILES-005, FINDFILES-061).

use gpui::{App, Context, Entity};
use rustide_commands::CommandOrigin;
use rustide_editor::text_at_hand;
use rustide_text_search::MAXIMUM_TEXT_LENGTH;
use rustide_user_interface::{CommandDispatcher, SharedSearch};

use crate::{FindInFiles, find_choice::FindChoice, look_in::LookIn, search_choices::SearchChoices};

impl FindInFiles {
    /// Returns what the window shows: the user's last choices, with the text typed since the last search if there is one.
    pub(crate) fn shown_choices(&self, app: &App) -> SearchChoices {
        let mut choices = SearchChoices::chosen_last(app);
        if let Some(typed) = &self.typed_text {
            choices.query.text.clone_from(typed);
        }
        choices
    }

    /// Changes `choice` to `value` without searching (FINDFILES-061).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the choice does nothing yet, or cannot have the value.
    pub(crate) fn change_choice(service: &Entity<Self>, choice: FindChoice, value: &str, app: &mut App) -> Result<(), String> {
        match choice {
            FindChoice::Text => service.update(app, |this, context| this.show_text(Some(value.to_owned()), context)),
            FindChoice::Option(option) => {
                let is_on = value.parse().map_err(|_| format!("{} is either true or false.", option.name()))?;
                SharedSearch::keep_option(app, option, is_on);
            }
            FindChoice::LookIn => SearchChoices::keep_look_in(app, LookIn::from_argument(value)?),
            FindChoice::IncludeExternalItems | FindChoice::IncludeMiscellaneousFiles | FindChoice::FileTypes | FindChoice::AppendResults => {
                return Err(format!("\"{}\" is not implemented yet.", choice.label()));
            }
        }
        Ok(())
    }

    /// Puts the text into the window that the user most likely looks for: the one selected in the active document, or the word at its caret, or else the last
    /// one (FINDFILES-005). When an agent opens the window, the text stays as the user has it (FINDFILES-064).
    pub(crate) fn begin_with_text_at_hand(&mut self, context: &mut Context<'_, Self>) {
        if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return;
        }
        let documents = self.places.documents().read(context);
        let at_hand = documents.active().and_then(|entry| {
            let (text, selected) = (entry.text_snapshot(context)?, entry.selected_range(context)?);
            text_at_hand(&text, (selected.start, selected.end), MAXIMUM_TEXT_LENGTH)
        });
        self.show_text(at_hand, context);
    }

    /// Puts the text and the options of the search that the results belong to into the window (FINDFILES-038).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: there is no search, or an agent asks, who cannot change the user's choices.
    pub(crate) fn begin_with_last_search(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return Err("This did not run. It puts the search into the user's choices, which AI agents cannot change.".to_owned());
        }
        let search = self.search.as_ref().ok_or_else(|| "There is no search to modify.".to_owned())?;
        search.choices.keep_all_but_text(context);
        let text = search.choices.query.text.clone();
        self.show_text(Some(text), context);
        Ok(())
    }

    /// Shows `text` in the window, or the text that was searched for last.
    fn show_text(&mut self, text: Option<String>, context: &mut Context<'_, Self>) {
        self.typed_text = text;
        context.notify();
    }
}
