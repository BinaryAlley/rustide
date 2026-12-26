//! The completion list of the last line (IMMEDIATE-034 to IMMEDIATE-036): asking the language service of the document that the program is paused in as the user
//! types, and filtering, choosing and taking a row. The list is that of the editor, a [`ShownCompletionList`]; what is here follows the word in the last line.
//!
//! Nothing here waits for the language service (AGENTS.md rule 24). Dropping an awaited request cancels it (AGENTS.md rule 26), and its answer is taken for the
//! line as it is then, or dropped (AGENTS.md rule 25).

use std::ops::Range;

use gpui::{App, Context, Entity, Task};
use rustide_commands::{CommandArguments, Guarded};
use rustide_editor::{CompletionKey, CompletionOpening, KeyDecision};
use rustide_editor_view::{
    CompletionAction, EditorView, ShownCompletionList, answered_completion_list, is_name_character, open_completion_session, opens_after_deleting,
    opens_after_typing, word_end_after, word_start_before,
};
use rustide_language::{CompletionInsertion, CompletionItem, CompletionList, CompletionTrigger, LanguageServiceError};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, StatusMessage};
use serde_json::Value;

use crate::{
    immediate_service::{ImmediateService, TYPING},
    input_text::{check_line, input_start},
};

/// The completion list of the last line, or the request for one. There is one of the two at most.
#[derive(Debug, Default)]
pub(crate) struct SheetCompletion {
    /// The open list.
    open: Option<OpenList>,
    /// The list asked for and not yet given; dropping it cancels the request.
    pending: Option<PendingList>,
}

/// An open completion list, and the word that it completes.
#[derive(Debug)]
struct OpenList {
    /// The list.
    shown: ShownCompletionList,
    /// The last line before the word.
    before: String,
    /// The editor whose language service gave the list and describes its items.
    editor: Entity<EditorView>,
}

/// A list asked for and not yet given.
#[derive(Debug)]
struct PendingList {
    /// The last line before the word at the caret when the list was asked for.
    before: String,
    /// The last line before the input that the list was asked for, and that input.
    asked: (String, String),
    /// How the list was asked for.
    opening: CompletionOpening,
    /// The editor whose language service is asked.
    editor: Entity<EditorView>,
    /// Waits for the answer; dropping it cancels the request.
    _task: Task<()>,
}

impl SheetCompletion {
    /// Returns whether a list is open.
    pub(crate) const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns whether a list was asked for that is not there yet.
    pub(crate) const fn is_awaited(&self) -> bool {
        self.pending.is_some()
    }
}

impl ImmediateService {
    /// Puts `text`, which was typed, at the caret as [`Self::insert`] does. A single character may take the chosen row of the open list first, filter the list,
    /// or ask for one; a longer text closes it.
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text. It stays as it is then.
    pub(crate) fn type_text(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let mut characters = text.chars();
        let typed = characters.next().filter(|_| characters.next().is_none());
        match typed {
            Some(character) => self.before_typing(character, context),
            None => self.close_completion(context),
        }
        self.insert(text, TYPING, context)?;
        if let Some(character) = typed {
            self.after_typing(character, context);
        }
        Ok(())
    }

    /// Runs `action`, a command of the completion list, with `arguments` for those that take some, or returns `None` when the sheet has no list that it could
    /// act on (IMMEDIATE-036).
    ///
    /// # Errors
    ///
    /// Returns why the command could not run: an argument is missing or wrong, or nothing is chosen.
    pub(crate) fn run_completion_action(
        &mut self,
        action: CompletionAction,
        arguments: &CommandArguments,
        context: &mut Context<'_, Self>,
    ) -> Option<Result<(), String>> {
        if action == CompletionAction::Close && self.completion.is_awaited() {
            self.close_completion(context);
            return Some(Ok(()));
        }
        let open = self.completion.open.as_mut()?;
        Some(match action {
            CompletionAction::CompleteWord | CompletionAction::ListMembers | CompletionAction::ToggleMode => return None,
            CompletionAction::Close => {
                self.close_completion(context);
                Ok(())
            }
            CompletionAction::Commit => self.take_selected(context),
            CompletionAction::CommitOrNewLine => {
                if open.shown.session().decide(CompletionKey::Enter) == KeyDecision::Commit {
                    self.take_selected(context)
                } else {
                    self.close_completion(context);
                    self.run_last_line(context)
                }
            }
            CompletionAction::CommitItem => open.shown.run(action, arguments, context).and_then(|()| self.take_selected(context)),
            CompletionAction::SelectNext
            | CompletionAction::SelectPrevious
            | CompletionAction::SelectNextPage
            | CompletionAction::SelectPreviousPage
            | CompletionAction::SelectItem
            | CompletionAction::Scroll
            | CompletionAction::ToggleExpander
            | CompletionAction::Filter(_) => {
                let outcome = open.shown.run(action, arguments, context);
                self.describe_selected(context);
                context.notify();
                outcome
            }
        })
    }

    /// Asks for the list at the caret, opened as `opening` after `trigger`, in place of the list that is open or asked for.
    ///
    /// # Errors
    ///
    /// Returns why there is no list, as a sentence: the caret is not in the input of the last line, the program is not paused, or the names at its place are
    /// not known (IMMEDIATE-034).
    pub(crate) fn ask_for_completion(&mut self, trigger: CompletionTrigger, opening: CompletionOpening, context: &mut Context<'_, Self>) -> Result<(), String> {
        let caret = self.caret_in_last_line().ok_or_else(|| "The caret has to be in the last line, with nothing selected.".to_owned())?;
        let line = self.sheet().last_line();
        let start = input_start(line);
        let (Some((before_input, input)), Some(caret_in_input)) = (line.split_at_checked(start), caret.checked_sub(start)) else {
            return Err("The caret is in front of what is run.".to_owned());
        };
        let word_start = word_start_before(&snapshot_of(line), ByteOffset::new(caret)).get().max(start);
        let before = line.get(..word_start).unwrap_or_default().to_owned();
        let asked = (before_input.to_owned(), input.to_owned());
        let input = snapshot_of(input);
        let place = self.place_of_pause(context)?;
        let request =
            place.editor.update(context, |view, _| view.complete_input((place.offset, place.version), &input, ByteOffset::new(caret_in_input), trigger))?;
        self.close_completion(context);
        let task = context.spawn(async move |service, task_context| {
            let answer = request.await;
            if let Err(error) = service.update(task_context, |this, update_context| this.take_completion_list(answer, update_context)) {
                tracing::debug!(%error, "the sheet went before its completion list arrived");
            }
        });
        self.completion.pending = Some(PendingList { before, asked, opening, editor: place.editor, _task: task });
        Ok(())
    }

    /// Closes the list and gives up the request for one.
    pub(crate) fn close_completion(&mut self, context: &mut Context<'_, Self>) {
        self.completion.pending = None;
        if self.completion.open.take().is_some() {
            context.notify();
        }
    }

    /// Keeps the open list, or the one asked for, on the word at the caret: filters the open one by the word as it is now, and closes it or gives up the
    /// request once the caret has left the word or the text before it is another one.
    pub(crate) fn follow_word(&mut self, context: &mut Context<'_, Self>) {
        if self.completion.pending.as_ref().is_some_and(|pending| self.word_behind(&pending.before).is_none()) {
            self.completion.pending = None;
        }
        let Some(open) = &self.completion.open else { return };
        let Some(word) = self.word_behind(&open.before) else {
            self.close_completion(context);
            return;
        };
        let filter_text = self.sheet().last_line().get(word).unwrap_or_default().to_owned();
        if let Some(followed) = &mut self.completion.open {
            followed.shown.set_filter_text(&filter_text, context);
        }
        self.describe_selected(context);
        context.notify();
    }

    /// Follows what was deleted: filters the open list, or asks for one when the user wants that and the caret is at a word (COMPLETION-012).
    pub(crate) fn after_deleting(&mut self, context: &mut Context<'_, Self>) {
        self.follow_word(context);
        if self.completion.is_open() || self.completion.is_awaited() {
            return;
        }
        let Some(caret) = self.caret_in_last_line() else { return };
        if opens_after_deleting(&snapshot_of(self.sheet().last_line()), ByteOffset::new(caret), context) {
            self.ask_for_typing(CompletionTrigger::Invoked, context);
        }
    }

    /// Returns the open list with the range of its word in the last line.
    pub(crate) fn open_completion_list(&self) -> Option<(&ShownCompletionList, Range<usize>)> {
        let open = self.completion.open.as_ref()?;
        Some((&open.shown, self.word_behind(&open.before)?))
    }

    /// Returns what automation shows of the list, `null` while none is open. It is for a person only (IMMEDIATE-036).
    pub(crate) fn completion_state(&self) -> Value {
        self.completion.open.as_ref().map_or(Value::Null, |open| open.shown.state(self.word_behind(&open.before)))
    }

    /// Lets the open list decide what `character`, which is about to be typed, does: filter the list, take the chosen row first, or close it. A character that
    /// cannot be part of a name gives up a list that is still awaited.
    fn before_typing(&mut self, character: char, context: &mut Context<'_, Self>) {
        match self.completion.open.as_ref().map(|open| open.shown.session().decide(CompletionKey::Character(character))) {
            Some(KeyDecision::Commit) => {
                if let Err(reason) = self.take_selected(context) {
                    tell(reason, context);
                }
            }
            Some(KeyDecision::Close) => self.close_completion(context),
            None if !is_name_character(character) => self.completion.pending = None,
            Some(KeyDecision::Filter) | None => {}
        }
    }

    /// Follows `character`, which was typed: filters the open list, or asks for one when the character is no part of a name or begins one. White space and the
    /// question mark in front of the input ask for nothing.
    ///
    /// A list that is awaited follows the word too, unless the word only begins now: what was asked before, such as after a space, may have no list.
    fn after_typing(&mut self, character: char, context: &mut Context<'_, Self>) {
        self.follow_word(context);
        if self.completion.is_open() {
            return;
        }
        let Some(caret) = self.caret_in_last_line() else { return };
        let line = self.sheet().last_line();
        let typed_at = caret.saturating_sub(character.len_utf8());
        let previous = line.get(..typed_at).and_then(|before| before.chars().next_back());
        let is_wanted = typed_at >= input_start(line) && opens_after_typing(character, previous);
        if is_wanted && (!self.completion.is_awaited() || is_name_character(character)) {
            self.ask_for_typing(CompletionTrigger::Typed(character), context);
        }
    }

    /// Asks for a list because of what was typed. Why there is none is not told: whoever types did not ask (IMMEDIATE-034).
    fn ask_for_typing(&mut self, trigger: CompletionTrigger, context: &mut Context<'_, Self>) {
        if let Err(reason) = self.ask_for_completion(trigger, CompletionOpening::Typed, context) {
            tracing::debug!(%reason, "no completion list was asked for");
        }
    }

    /// Opens the list that the language service gave, filtered by the word as it is now, or takes the one row that fits when Complete Word asked.
    fn take_completion_list(&mut self, answer: Result<Option<CompletionList>, LanguageServiceError>, context: &mut Context<'_, Self>) {
        let Some(pending) = self.completion.pending.take() else { return };
        let list = match answered_completion_list(answer, pending.opening) {
            Ok(Some(list)) => list,
            Ok(None) => return,
            Err(reason) => {
                tell(reason, context);
                return;
            }
        };
        let (before_input, input) = &pending.asked;
        let word = list.span.start.get()..list.span.end.get();
        let Some(before) = input.get(word.clone()).and_then(|_| input.get(..word.start)).map(|before| format!("{before_input}{before}")) else {
            tracing::debug!("a completion list was dropped: its span does not fit the input");
            return;
        };
        let Some(filter_text) = self.word_behind(&before).and_then(|current| self.sheet().last_line().get(current)) else { return };
        let Some(session) = open_completion_session(list, filter_text, pending.opening, context) else { return };
        let session = session.outlining_only();
        if pending.opening == CompletionOpening::CompleteWord
            && let Some(item) = session.sole_match().cloned()
        {
            if let Err(reason) = self.take_item(&item, &before, context) {
                tell(reason, context);
            }
            return;
        }
        self.completion.open = Some(OpenList { shown: ShownCompletionList::new(session), before, editor: pending.editor });
        self.describe_selected(context);
        context.notify();
    }

    /// Puts the row that is outlined or chosen in the place of the word.
    ///
    /// # Errors
    ///
    /// Returns why not. The line stays as it is then.
    fn take_selected(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.completion.open.as_ref().ok_or_else(|| "No completion list is open.".to_owned())?;
        let item = open.shown.session().selected_item().cloned().ok_or_else(|| "No item of the completion list is selected.".to_owned())?;
        let before = open.before.clone();
        self.take_item(&item, &before, context)
    }

    /// Puts `item` in the place of the word behind `before`, with the caret behind it, and closes the list. Nothing is run. What is taken is not remembered for
    /// later lists, because an agent reads those of the editor, and their order would tell what a person has typed here (IMMEDIATE-035).
    ///
    /// # Errors
    ///
    /// Returns why not. The line stays as it is then.
    fn take_item(&mut self, item: &CompletionItem, before: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let word = self.word_behind(before).ok_or_else(|| "The caret is no longer in the word being completed.".to_owned())?;
        let CompletionInsertion::Text(text) = &item.insertion else {
            return Err("This item can only be written into a document.".to_owned());
        };
        let after = self.sheet().last_line().get(word.end..).unwrap_or_default();
        let line = format!("{before}{text}{after}");
        check_line(&line)?;
        self.close_completion(context);
        self.show_last_line(line, before.len().saturating_add(text.len()), "Completion", context);
        Ok(())
    }

    /// Has the marked row described once it has stayed the same for a while (COMPLETION-140).
    fn describe_selected(&mut self, context: &Context<'_, Self>) {
        if let Some(open) = &mut self.completion.open {
            open.shown.describe_selected(
                |this: &mut Self| this.completion.open.as_mut().map(|described| &mut described.shown),
                |this, item, ask_context| {
                    let editor = this.completion.open.as_ref()?.editor.clone();
                    editor.update(ask_context, |view, _| view.describe_completion_item(item))
                },
                context,
            );
        }
    }

    /// Returns where the word behind `before` is in the last line, or `None` when the line does not begin with that any more or the caret is not in the word.
    fn word_behind(&self, before: &str) -> Option<Range<usize>> {
        let caret = self.caret_in_last_line()?;
        let line = self.sheet().last_line();
        if caret < before.len() || !line.starts_with(before) {
            return None;
        }
        let word = before.len()..word_end_after(&snapshot_of(line), ByteOffset::new(before.len())).get();
        (caret <= word.end).then_some(word)
    }

    /// Returns where the caret is in the last line, or `None` when it is above that or something is selected.
    fn caret_in_last_line(&self) -> Option<usize> {
        let caret = self.reading().caret(self.sheet());
        (caret.line == self.sheet().last_index() && !self.has_selection()).then_some(caret.offset)
    }
}

/// Returns `text` for the functions that find words in it, and for the language service. A line has no versions: its list is followed by its text.
fn snapshot_of(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Says `reason` in the status bar. It can tell something of the sheet, so it is kept from an agent that may not read that (IMMEDIATE-023).
fn tell(reason: String, app: &mut App) {
    StatusMessage::set_guarded(app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT)));
}
