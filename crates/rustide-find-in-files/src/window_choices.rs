//! What the window "Find and Replace" shows and how the user changes it (FINDFILES-003, FINDFILES-005, FINDFILES-061).

use gpui::{App, Context, Entity};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_editor::text_at_hand;
use rustide_text_search::MAXIMUM_TEXT_LENGTH;
use rustide_user_interface::{CommandDispatcher, NewText, SharedSearch};

use crate::{
    FindInFiles, chosen_part::ChosenPart, current_parts::MissingPart, file_types::FileTypes, find_choice::FindChoice, find_page::FindPage, look_in::LookIn,
    places_to_look_in::PlacesToLookIn, search_choices::SearchChoices,
};

impl FindInFiles {
    /// Returns what the window shows: the user's last choices, with the text typed since the last search if there is one.
    pub(crate) fn shown_choices(&self, app: &App) -> SearchChoices {
        let mut choices = SearchChoices::chosen_last(app);
        if let Some(typed) = &self.typed_text {
            choices.set_text(typed.clone());
        }
        if let Some(typed) = &self.typed_file_types {
            choices.file_types.clone_from(typed);
        }
        choices
    }

    /// Returns what the window shows of the new text: that of the user's last replacement, or the one typed since.
    pub(crate) fn shown_new_text(&self, app: &App) -> NewText {
        let mut new_text = NewText::chosen_last(app);
        if let Some(typed) = &self.typed_new_text {
            new_text.text.clone_from(typed);
        }
        new_text
    }

    /// Returns the text in the box Look in, and what that stands for, or why it stands for nothing (FINDFILES-082).
    pub(crate) fn shown_look_in(&self, app: &App) -> (String, Result<LookIn, String>) {
        let chosen = SearchChoices::chosen_last(app).look_in;
        if let Some(typed) = &self.typed_look_in {
            let written = PlacesToLookIn::written(typed);
            // Something else was chosen since, or the typed label has the path of a folder that is not the current one any more.
            let is_old = written.as_ref().is_ok_and(|look_in| *look_in != chosen || (chosen == LookIn::CurrentDirectory && typed.contains('(')));
            if !is_old {
                return (typed.clone(), written);
            }
        }
        (self.places.label(&chosen, app), Ok(chosen))
    }

    /// Takes over `text`, which the user typed into Look in. What it stands for is the choice for the next search at once (FINDFILES-082).
    pub(crate) fn type_look_in(service: &Entity<Self>, text: &str, app: &mut App) {
        if let Ok(look_in) = PlacesToLookIn::written(text) {
            SearchChoices::keep_look_in(app, look_in);
        }
        service.update(app, |this, context| {
            this.typed_look_in = Some(text.to_owned());
            context.notify();
        });
    }

    /// Chooses `look_in` in place of what the user chose or typed before.
    pub(crate) fn choose_look_in(service: &Entity<Self>, look_in: LookIn, app: &mut App) {
        SearchChoices::keep_look_in(app, look_in);
        service.update(app, |this, context| {
            this.typed_look_in = None;
            context.notify();
        });
    }

    /// Shows `page` in the window.
    pub(crate) fn show_page(&mut self, page: FindPage, context: &mut Context<'_, Self>) {
        self.page = page;
        context.notify();
    }

    /// Changes `choice` to `value` without searching (FINDFILES-061).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the choice does nothing yet, or cannot have the value.
    pub(crate) fn change_choice(service: &Entity<Self>, choice: FindChoice, value: &str, app: &mut App) -> Result<(), String> {
        match choice {
            FindChoice::Page => {
                let page = FindPage::from_name(value).ok_or_else(|| format!("There is no page called \"{value}\"."))?;
                service.update(app, |this, context| this.show_page(page, context));
            }
            FindChoice::Text => Self::change_text(service, Guarded::open(value.to_owned()), app),
            FindChoice::NewText => service.update(app, |this, context| {
                this.typed_new_text = Some(value.to_owned());
                context.notify();
            }),
            FindChoice::Option(option) => SharedSearch::keep_option(app, option, parse_flag(choice, value)?),
            FindChoice::PreserveCase => NewText::keep_preserve_case(app, parse_flag(choice, value)?),
            FindChoice::LookIn => Self::choose_look_in(service, LookIn::from_argument(value)?, app),
            FindChoice::DocumentPart => {
                let part = ChosenPart::from_name(value)?;
                if let Err(missing @ MissingPart::Nowhere(_)) = service.read(app).parts.read(app).find(part, app) {
                    return Err(missing.into_reason());
                }
                part.keep(app);
                // It is no setting, so nobody hears of it by itself.
                service.update(app, |_, context| context.notify());
            }
            FindChoice::IncludeMiscellaneousFiles => SearchChoices::keep_include_miscellaneous_files(app, parse_flag(choice, value)?),
            FindChoice::IncludeSubfolders => SearchChoices::keep_include_subfolders(app, parse_flag(choice, value)?),
            FindChoice::FileTypes => {
                let file_types = FileTypes::new(value);
                let is_usable = file_types.check().is_ok();
                if is_usable {
                    file_types.keep_choice(app);
                }
                service.update(app, |this, context| {
                    this.typed_file_types = (!is_usable).then_some(file_types);
                    context.notify();
                });
            }
            FindChoice::AppendResults => {
                let is_on = parse_flag(choice, value)?;
                service.update(app, |this, context| {
                    this.should_append = is_on;
                    context.notify();
                });
            }
            FindChoice::AppendWindow => {
                let number = service.read(app).open_set_named(value, app)?.read(app).number;
                service.update(app, |this, context| {
                    this.append_window = Some(number);
                    context.notify();
                });
            }
            FindChoice::IncludeExternalItems => {
                return Err(format!("\"{}\" is not implemented yet.", choice.label()));
            }
        }
        Ok(())
    }

    /// Changes the text to search for without searching. One that comes guarded from another feature stays so, and any other is what the user made of the text
    /// that the window shows ([`SharedSearch::take_typed_text`]).
    pub(crate) fn change_text(service: &Entity<Self>, text: Guarded<String>, app: &mut App) {
        let shown = service.read(app).shown_choices(app).text();
        let changed = if text.needs().is_empty() { SharedSearch::take_typed_text(app, &shown, text.unguarded().clone()) } else { text };
        service.update(app, |this, context| this.show_text(Some(changed), context));
    }

    /// Puts the text into the window that the user most likely looks for: the one selected in the active document, or the word at its caret, or else the last
    /// one (FINDFILES-005), which it also is when the user does not want it from the editor (FINDFILES-077). When an agent opens the window, the text stays as
    /// the user has it (FINDFILES-064).
    pub(crate) fn begin_with_text_at_hand(&mut self, context: &mut Context<'_, Self>) {
        if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return;
        }
        if !SharedSearch::fills_from_editor(context) {
            self.show_text(None, context);
            return;
        }
        let documents = self.places.documents().read(context);
        let at_hand = documents.active().and_then(|entry| {
            let (text, selected) = (entry.text_snapshot(context)?, entry.selected_range(context)?);
            let words = text_at_hand(&text, (selected.start, selected.end), MAXIMUM_TEXT_LENGTH)?;
            Some(Guarded::new(words, entry.reading_needs(context)))
        });
        // What the user makes of a text from a closed file is compared with it (MCPOPTIONS-054).
        let known = at_hand.map(|text| SharedSearch::note_withheld(context, &text));
        self.show_text(known, context);
    }

    /// Puts the text and the options of the search that the results belong to into the window, on the page for finding, or on that for replacing with the new
    /// text when it was a replacement (FINDFILES-038, FINDFILES-080).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: there is no search, or an agent asks, who cannot change the user's choices.
    pub(crate) fn begin_with_last_search(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return Err("This did not run. It puts the search into the user's choices, which AI agents cannot change.".to_owned());
        }
        let last = self.used_last().read(context).search.as_ref().map(|search| (search.choices.clone(), search.new_text.clone()));
        let (choices, replaced_by) = last.ok_or_else(|| "There is no search to modify.".to_owned())?;
        choices.keep_all_but_text(context);
        self.typed_look_in = None;
        self.typed_file_types = None;
        self.page = FindPage::Find;
        if let Some(new_text) = replaced_by {
            NewText::keep_preserve_case(context, new_text.should_preserve_case);
            self.typed_new_text = Some(new_text.text);
            self.page = FindPage::Replace;
        }
        self.show_text(Some(choices.text()), context);
        Ok(())
    }

    /// Shows `text` in the window, or the text that was searched for last.
    fn show_text(&mut self, text: Option<Guarded<String>>, context: &mut Context<'_, Self>) {
        self.typed_text = text;
        context.notify();
    }
}

/// Returns whether `value` switches `choice` on.
///
/// # Errors
///
/// Returns that it switches it neither on nor off.
fn parse_flag(choice: FindChoice, value: &str) -> Result<bool, String> {
    value.parse().map_err(|_| format!("{} is either true or false.", choice.name()))
}
