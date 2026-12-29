//! Committing an item of the completion list, and waiting for the edits of one that the language has to make (COMPLETION-023, COMPLETION-183 to
//! COMPLETION-185, COMPLETION-187).

use async_channel::{Receiver, Sender};
use gpui::{Context, Subscription, Task};
use rustide_editor::{CompletionOpening, EditorModel, Selection, Selections};
use rustide_language::{CompletionCommit, CompletionInsertion, CompletionItem, CompletionTrigger, LanguageServiceError};
use rustide_text::{Bias, TextEdit};
use rustide_user_interface::CommandDispatcher;

use crate::{
    EditorView,
    committed_edits::{CommittedEdits, CommittedWords, ListOrigin, MovedPlaces},
    completion_list_view::CompletionPreferences,
    completion_words::{CompletedWords, WordStart, is_name_character, word_start_before},
    editor_view::report,
};

/// What the language answers to a request for the edits of an item.
type CommitAnswer = Result<CompletionCommit, LanguageServiceError>;

/// The items committed whose edits the language still has to give, oldest first.
#[derive(Default)]
pub(crate) struct AwaitedCommits {
    /// The items.
    commits: Vec<AwaitedCommit>,
    /// How many items were awaited so far.
    count: u64,
    /// Tells the edits that have come while an input method composes text when that has ended.
    composition: Option<CompositionEnd>,
}

impl AwaitedCommits {
    /// Returns whether no item is awaited.
    pub(crate) const fn is_empty(&self) -> bool {
        self.commits.is_empty()
    }

    /// Returns the number of the item that was committed last, or 0 when there was none.
    pub(crate) const fn newest(&self) -> u64 {
        self.count
    }
}

/// An item that was committed and whose edits the language still has to give.
struct AwaitedCommit {
    /// Its number.
    number: u64,
    /// What its list was made for.
    origin: ListOrigin,
    /// The words that it replaces.
    words: CommittedWords,
    /// Whether the blanks of an empty line were written for it, which are part of its step (COMPLETION-187).
    has_blanks: bool,
    /// The character that has committed it, if one did.
    character: Option<char>,
    /// The place behind that character, where the list is asked for once the edits were made.
    asks_at: Option<WordStart>,
    /// Waits for the edits; dropping it cancels the request.
    _task: Task<()>,
}

/// Tells when an input method has ended its composition.
struct CompositionEnd {
    /// Dropped then, which ends every wait for [`Self::ended`].
    _sender: Sender<()>,
    /// What the edits wait for.
    ended: Receiver<()>,
    /// Looks at the editor whenever it changes.
    _subscription: Subscription,
}

impl EditorView {
    /// Commits `item` of the list made for `origin` over `words`, closing the list: an item written as text replaces them at once (AGENTS.md rule 24); any
    /// other asks the language service for its edits, given `character` when one was typed to commit it, and applies them when they arrive (COMPLETION-023,
    /// COMPLETION-065), on behalf of whoever commits it.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: the document is closed to the agent that wants this, or the text could not be replaced.
    pub(crate) fn commit_item(
        &mut self,
        item: &CompletionItem,
        words: CompletedWords,
        origin: ListOrigin,
        character: Option<char>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        self.check_access(context)?;
        context.default_global::<CompletionPreferences>().history.record_commit(item);
        self.close_completion(context);
        let whole_text = match &item.insertion {
            CompletionInsertion::Text(text) => Some(text.clone()),
            CompletionInsertion::Complex => None,
        };
        let (words, has_blanks) = self.change_here(context, |view, change_context| view.put_item_at_words(whole_text, words, change_context))?;
        if matches!(item.insertion, CompletionInsertion::Text(_)) {
            return Ok(());
        }
        let snapshot = self.model_mut()?.snapshot();
        let text = snapshot.text_in(words.main).map_err(|error| error.to_string())?.into_owned();
        let committed = CommittedWords { version: snapshot.version(), ranges: words.ranges, text };
        if let Some(commit) = self.await_commit(item, committed, origin, character, context) {
            self.completion.commits.commits.push(AwaitedCommit { has_blanks, ..commit });
        }
        Ok(())
    }

    /// Puts the carets behind `words`, over which an item was committed, and writes the blanks before them when they stand in the indentation of an empty line.
    /// Replaces the words by `text` when the item has one. Returns the words where they are before that, and whether blanks were written.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: the document is closed to the agent that wants this, or the text could not be replaced.
    fn put_item_at_words(&mut self, text: Option<String>, words: CompletedWords, context: &mut Context<'_, Self>) -> Result<(CompletedWords, bool), String> {
        let model = self.model_to_change(context)?;
        let has_blanks = model.write_blanks_before_carets().map_err(|error| error.to_string())?;
        let words = if has_blanks { words_at_carets(model).unwrap_or(words) } else { words };
        // What is typed next, such as the character that commits, comes behind the word.
        let behind_words = Selections::from_selections(words.ranges.iter().map(|word| Selection::caret(word.end)), model.selections().primary_index());
        model.set_selections(&behind_words);
        let replaced = text.map(|text| {
            let edits: Vec<TextEdit> = words.ranges.iter().map(|word| TextEdit::new(word.clone(), text.clone())).collect();
            let moved = MovedPlaces::new(&edits);
            model.replace_text_around_carets(edits, has_blanks, |offset| moved.after(offset))
        });
        if has_blanks || replaced.is_some() {
            self.text_replaced(context);
        }
        replaced.transpose().map_err(|error| error.to_string())?;
        Ok((words, has_blanks))
    }

    /// Asks the language service for the edits of `item` of the list made for `origin`, which was committed over `words`, and returns what waits for them, or
    /// `None` when there is no language service any more.
    fn await_commit(
        &mut self,
        item: &CompletionItem,
        words: CommittedWords,
        origin: ListOrigin,
        character: Option<char>,
        context: &mut Context<'_, Self>,
    ) -> Option<AwaitedCommit> {
        let document = self.language_document()?;
        let request = document.commit_completion(&origin.text, item.id, character);
        let command_origin = CommandDispatcher::origin(context);
        let commits = &mut self.completion.commits;
        commits.count = commits.count.saturating_add(1);
        let number = commits.count;
        let task = context.spawn(async move |view, task_context| {
            let mut answer = Some(request.await);
            while let Some(current) = answer.take() {
                let taken = task_context.update(|app| {
                    CommandDispatcher::run_for(app, command_origin, |origin_app| {
                        view.update(origin_app, |this, view_context| this.take_commit(number, current, view_context))
                    })
                });
                match taken {
                    Ok(None) => {}
                    Ok(Some((kept, composition_ended))) => {
                        // Nothing is ever sent: the wait is over when the other side is gone.
                        _ = composition_ended.recv().await;
                        answer = Some(kept);
                    }
                    Err(error) => tracing::debug!(%error, "an editor closed before the edits of a completion arrived"),
                }
            }
        });
        Some(AwaitedCommit { number, origin, words, has_blanks: false, character, asks_at: None, _task: task })
    }

    /// Forgets the items that are awaited, which cancels their requests, with the character that waits to be formatted after them (COMPLETION-185).
    pub(crate) fn drop_awaited_commits(&mut self) {
        self.completion.commits.commits.clear();
        self.forget_held_character();
    }

    /// Returns whether the list that the typed `character` would ask for has to wait for the edits of an item, since it depends on that (COMPLETION-185): the
    /// character opens a list and `has_committed` the item, or it belongs to a name behind such a `.`.
    pub(crate) fn list_waits_for_commit(&mut self, character: char, has_committed: bool) -> bool {
        let Some(place) = self.model().map(|model| WordStart { offset: model.selection().head, version: model.version() }) else { return false };
        if has_committed && matches!(character, '.' | '(' | '[') {
            if let Some(commit) = self.completion.commits.commits.last_mut() {
                commit.asks_at = Some(place);
            }
            return true;
        }
        is_name_character(character)
            && self.completion.commits.commits.iter().any(|commit| commit.character == Some('.') && self.is_in_name_at(commit.asks_at).is_some())
    }

    /// Returns whether the main caret is right at `place`, or `false` when it is in a name that starts there; `None` when it is elsewhere.
    fn is_in_name_at(&self, place: Option<WordStart>) -> Option<bool> {
        let (model, place) = (self.model()?, place?);
        let start = model.map_offset(place.offset, place.version, Bias::Left).ok()?;
        let caret = model.selection().head;
        (model.selection().is_empty() && word_start_before(&model.snapshot(), caret) == start).then_some(caret == start)
    }

    /// Takes the edits `answer` of the awaited item `number`, puts them into the text, and does what has waited for them. While an input method composes text,
    /// which a change would end, it returns them with what tells its end.
    fn take_commit(&mut self, number: u64, answer: CommitAnswer, context: &mut Context<'_, Self>) -> Option<(CommitAnswer, Receiver<()>)> {
        let index = self.completion.commits.commits.iter().position(|commit| commit.number == number)?;
        if self.marked.is_some() {
            return Some((answer, self.composition_end(context)));
        }
        let commit = self.completion.commits.commits.remove(index);
        self.apply_commit(&commit, answer, context);
        self.format_after_commit(context);
        if let Some(character) = commit.character {
            self.ask_after_commit(character, context);
        }
        if self.completion.open.is_none()
            && self.completion.pending.is_none()
            && let (Some(is_right_behind), Some(character)) = (self.is_in_name_at(commit.asks_at), commit.character)
        {
            let trigger = if is_right_behind { CompletionTrigger::Typed(character) } else { CompletionTrigger::Invoked };
            if let Err(message) = self.ask_for_completion(trigger, CompletionOpening::Typed, context) {
                tracing::debug!(%message, "no completion list was asked for after the edits of an item");
            }
        }
        None
    }

    /// Returns what tells the end of the composition that is under way.
    fn composition_end(&mut self, context: &mut Context<'_, Self>) -> Receiver<()> {
        let composition = self.completion.commits.composition.get_or_insert_with(|| {
            let (sender, ended) = async_channel::bounded(1);
            let subscription = context.observe_self(|this, _| {
                if this.marked.is_none() {
                    this.completion.commits.composition = None;
                }
            });
            CompositionEnd { _sender: sender, ended, _subscription: subscription }
        });
        composition.ended.clone()
    }

    /// Applies the edits of `answer` that commit an item, moved to the current text, as one undo step. Edits that do not fit the text are not applied at all,
    /// and the text stays as typed, as it does without a word when the word is not there any more.
    fn apply_commit(&mut self, awaited: &AwaitedCommit, answer: CommitAnswer, context: &mut Context<'_, Self>) {
        let Some(words) = self.model().map(|model| awaited.words.places_in(model)).filter(|words| !words.is_empty()) else { return };
        let commit = match answer {
            Ok(commit) => commit,
            Err(error) => {
                report(context, format!("The completion could not be committed: {error}"));
                return;
            }
        };
        let change = self.model().and_then(|model| CommittedEdits::new(&commit, &awaited.origin, words, awaited.character.is_none(), model));
        let Some(mut change) = change else {
            report(context, "The language service's edits for the completion do not fit the text, so none was made.".to_owned());
            return;
        };
        let edits = change.take_edits();
        // When something was typed since, the step with the blanks is not the last one any more.
        let continues_step = awaited.has_blanks && self.model().is_some_and(|model| model.version() == awaited.words.version);
        let replaced = self.change_here(context, |view, change_context| {
            let model = view.model_to_change(change_context)?;
            model.replace_text_around_carets(edits, continues_step, |offset| change.place(offset)).map_err(|error| error.to_string())?;
            view.text_replaced(change_context);
            Ok(())
        });
        match replaced {
            Ok(()) => {
                // A list that has opened since stays at its word.
                self.follow_word(context);
            }
            Err(message) => report(context, format!("The language service's edits for the completion were not made: {message}")),
        }
    }
}

/// Returns the words at the carets of `model`, which are where the names there start.
fn words_at_carets(model: &EditorModel) -> Option<CompletedWords> {
    let word = WordStart { offset: word_start_before(&model.snapshot(), model.selection().head), version: model.version() };
    CompletedWords::at_carets(model, word)
}

#[cfg(test)]
#[path = "../tests/unit/awaited_commits.rs"]
mod tests;
