//! The [`IncrementalSearch`] type, and how [`DocumentSearch`] runs it (QUICKFIND-032, QUICKFIND-037): what is typed in the text goes into the small form of the
//! box, and each letter selects the first match from where the search began.

use gpui::{App, AppContext as _, Context, Entity, Global};
use rustide_commands::Guarded;
use rustide_text::{ByteOffset, ComparedSide};
use rustide_text_search::{TextPattern, TextQuery};
use rustide_user_interface::{AgentPermissions, SharedSearch, TextSurfaceFocus, TypingReceiver};
use serde_json::{Value, json};

use crate::{
    document_search::{DocumentSearch, SeenText},
    joined_layout::TextPlace,
    search_step::{SearchStep, StepDirection, StepGoal, StepStart},
};

/// The word that the key context of the text has while such a search runs.
pub(crate) const INCREMENTAL_KEY_CONTEXT: &str = "IncrementalSearch";

/// An incremental search that runs. Its text is that of the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncrementalSearch {
    /// Which way it goes.
    pub(crate) direction: StepDirection,
    /// Where it began, in the text as the search saw it last.
    pub(crate) origin: TextPlace,
    /// Whether it has selected a match.
    pub(crate) has_selected: bool,
}

/// What ends an incremental search, which decides where the caret is then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncrementalEnd {
    /// Enter, which leaves the match selected and makes the text the last one.
    Accepted,
    /// Esc, which leaves the caret at the end of the match.
    Cancelled,
    /// An arrow key, which goes on from the end of the match.
    CaretMoved,
    /// Anything else, which does what it does with the match selected.
    Other,
}

/// The text of the search that was ended with Enter last, with what an agent needs to read it.
#[derive(Debug)]
struct LastText(Guarded<String>);

impl Global for LastText {}

/// Returns the query for `text`, which goes by none of the options and is as guarded as the text.
fn query_of(text: Guarded<String>) -> Guarded<TextQuery> {
    text.map(|wanted| TextQuery { text: wanted, should_match_case: false, should_match_whole_word: false, should_use_expressions: false })
}

/// Returns the end of what is selected in `seen` that a search in `direction` begins at, which can be in a removed line.
fn edge_of_selection(direction: StepDirection, seen: &SeenText) -> TextPlace {
    let removed = seen.selected_removed().filter(|_| seen.is_in_removed_lines());
    let of_text = || direction.edge_of(&seen.selected).into();
    removed.map_or_else(of_text, |selected| TextPlace { side: ComparedSide::Left, offset: direction.edge_of(selected) })
}

impl DocumentSearch {
    /// Begins a search in `direction`, forwards at the end of the selection and backwards at its start. An open box gives way to the small form.
    pub(crate) fn begin_incremental(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) {
        // What has changed until now is not what ends the search.
        self.follow_text(context);
        if self.open.is_some() {
            self.close(false, context);
        }
        let origin = self.text_now(context).map_or_else(|| ByteOffset::default().into(), |now| edge_of_selection(direction, &now));
        self.incremental = Some(IncrementalSearch { direction, origin, has_selected: false });
        self.open_in(self.text.whole(), (query_of(Guarded::default()), Some(origin)), false, context);
        let search = context.weak_entity();
        let receiver = context.new(|_| {
            TypingReceiver::new(move |typed, app| {
                if search.update(app, |this, typing_context| this.type_incrementally(typed, typing_context)).is_err() {
                    tracing::debug!("something was typed for a search that is gone");
                }
            })
        });
        self.set_typing_receiver(Some(&receiver), context);
        self.surface.focus(TextSurfaceFocus::Text, context);
    }

    /// Gives what is typed in the text, or in the removed lines in it, to `receiver`, or to the text again without one.
    fn set_typing_receiver(&self, receiver: Option<&Entity<TypingReceiver>>, context: &mut Context<'_, Self>) {
        for surface in [ComparedSide::Left, ComparedSide::Right].into_iter().filter_map(|side| self.surface_of(side)) {
            surface.set_typing_receiver(receiver.cloned(), context);
        }
    }

    /// Adds `typed` to the text of the search that runs, and selects the first match of it.
    fn type_incrementally(&mut self, typed: &str, context: &mut Context<'_, Self>) {
        if let Some(query) = self.box_query() {
            self.search_incrementally(format!("{}{typed}", query.unguarded().text), context);
        }
    }

    /// Takes the last letter back, and searches again from where the search began. Without a text nothing happens.
    pub(crate) fn take_letter_back(&mut self, context: &mut Context<'_, Self>) {
        if let Some(mut text) = self.box_query().map(|query| query.unguarded().text.clone())
            && text.pop().is_some()
        {
            self.search_incrementally(text, context);
        }
    }

    /// Makes `text`, which somebody has made of the text of the running search, the one that it looks for, from where it began. It is compared with the texts
    /// that are kept from agents, as in the other boxes ([`SharedSearch::take_typed_text`]).
    pub(crate) fn search_incrementally(&mut self, text: String, context: &mut Context<'_, Self>) {
        if let Some(before) = self.box_query().map(|query| query.clone().map(|known| known.text)) {
            let typed = SharedSearch::take_typed_text(context, &before, text);
            self.look_incrementally(typed, context);
        }
    }

    /// Makes `text` the one that the running search looks for, from where it began. The same text changes nothing.
    fn look_incrementally(&mut self, text: Guarded<String>, context: &mut Context<'_, Self>) {
        let Some(direction) = self.incremental.as_ref().map(|search| search.direction) else { return };
        let query = query_of(text);
        if self.box_query() == Some(&query) {
            return;
        }
        self.look_for(query.clone(), false, context);
        if !query.unguarded().text.is_empty() {
            self.add_incremental_step(direction, query, StepStart::Incremental, context);
        }
    }

    /// Goes to the next match in `direction`. A search without a text takes the last one, and goes the way in which it began.
    pub(crate) fn go_on_incrementally(&mut self, direction: StepDirection, context: &mut Context<'_, Self>) {
        let Some(query) = self.box_query().cloned() else { return };
        if !query.unguarded().text.is_empty() {
            self.add_incremental_step(direction, query, StepStart::Caret, context);
        } else if let Some(last) = context.try_global::<LastText>().map(|last| last.0.clone()) {
            self.look_incrementally(last, context);
        }
    }

    /// Adds the step to a match of `query` that lies in `direction` from `start`.
    fn add_incremental_step(&mut self, direction: StepDirection, query: Guarded<TextQuery>, start: StepStart, context: &mut Context<'_, Self>) {
        // Letters are not an expression, so nothing can be wrong with them.
        if let Ok(pattern) = TextPattern::new(query.unguarded()) {
            SharedSearch::take_message_back(context);
            self.steps.push_back(SearchStep::new(StepGoal::SelectIncrementally(direction), (query, pattern), start));
            self.go_on(context);
        }
    }

    /// Ends the search as `end` says, with the small form of the box. Its text joins the earlier ones (QUICKFIND-005).
    pub(crate) fn end_incremental(&mut self, end: IncrementalEnd, context: &mut Context<'_, Self>) {
        let Some(search) = self.incremental.take() else { return };
        if let Some(text) = self.box_query().map(|query| query.clone().map(|known| known.text)).filter(|text| !text.unguarded().is_empty()) {
            SharedSearch::keep_text(context, text.clone());
            if end == IncrementalEnd::Accepted {
                context.set_global(LastText(text));
            }
        }
        self.set_typing_receiver(None, context);
        let leaves_the_match = matches!(end, IncrementalEnd::Cancelled | IncrementalEnd::CaretMoved);
        if let Some((surface, selected)) = self.selected_text(context).filter(|_| leaves_the_match && search.has_selected) {
            surface.select_range(selected.end..selected.end, context);
        }
        self.close(false, context);
    }

    /// Follows what changed from `before` to `now`. With an edit the place where the search began moves along. Where only the selection changed, which the
    /// search itself does not tell, or the user clicked, the search ends.
    pub(crate) fn follow_incremental(&mut self, before: Option<&SeenText>, now: Option<&SeenText>, context: &mut Context<'_, Self>) {
        let Some((search, seen)) = self.incremental.as_ref().zip(now) else { return };
        let origin = match before {
            Some(earlier) if earlier.has_selection_of(seen) => self.place_now(search.origin, earlier, context),
            Some(earlier) if earlier.version == seen.version => return self.end_incremental(IncrementalEnd::Other, context),
            Some(earlier) => self.place_now(search.origin, earlier, context),
            // An output can be searched only a moment after it got the focus.
            None => Some(edge_of_selection(search.direction, seen)),
        };
        if let Some((running, moved)) = self.incremental.as_mut().zip(origin) {
            running.origin = moved;
        }
    }

    /// Returns whether the search that runs finds its text, or `None` when none runs. Without a text it does not, and while that is not known yet nothing says
    /// that it does not.
    pub(crate) fn finds_incrementally(&self, app: &App) -> Option<bool> {
        self.incremental.as_ref()?;
        let open = self.open.as_ref()?;
        let matches = self.text_now(app).and_then(|now| open.matches_at(&now));
        Some(!open.query.unguarded().text.is_empty() && matches.is_none_or(|found| !found.ranges().is_empty()))
    }

    /// Returns the state of the search that runs, or `None` when none does. Of a text that is kept from whoever reads it has only the words that say so.
    pub(crate) fn incremental_state(&self, app: &App) -> Option<Value> {
        let search = self.incremental.as_ref()?;
        let withheld = self.box_query().and_then(|query| AgentPermissions::check_needs(app, query.needs()).err());
        let is_told = withheld.is_none();
        let mut state = json!({
            "path": self.text.path().map(|path| path.display().to_string()),
            "text": is_told.then(|| self.box_query().map_or_default(|query| query.unguarded().text.as_str())),
            "isBackwards": search.direction == StepDirection::Previous,
            "isFound": self.finds_incrementally(app).filter(|_| is_told),
        });
        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
            fields.insert("withheld".to_owned(), words.into());
        }
        Some(state)
    }
}
