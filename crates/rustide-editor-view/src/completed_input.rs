//! The completion list of a text that is evaluated in the paused program, such as the last line of the Immediate window (IMMEDIATE-034 to IMMEDIATE-036,
//! VARIABLES-137): asking the language service of the document that the program is paused in as the user types, and filtering, choosing and taking a row. The
//! list is that of the editor, a [`ShownCompletionList`]; what is here follows the word in the text.
//!
//! Nothing here waits for the language service (AGENTS.md rule 24). Dropping an awaited request cancels it (AGENTS.md rule 26), and its answer is taken for the
//! text as it is then, or dropped (AGENTS.md rule 25).

use std::ops::Range;

use gpui::{App, Context, Entity, FocusHandle, Subscription, Task, Window, WindowId};
use rustide_commands::{CommandArguments, Guarded};
use rustide_editor::{CompletionKey, CompletionOpening, KeyDecision};
use rustide_language::{CompletionInsertion, CompletionItem, CompletionList, CompletionTrigger, LanguageServiceError};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, StatusMessage};
use serde_json::Value;

use crate::{
    CompletionAction, EditorView, PlaceInDocument, ShownCompletionList, answered_completion_list, is_name_character, open_completion_session,
    opens_after_deleting, opens_after_typing, word_end_after, word_start_before,
};

/// The completion list of a [`CompletedInput`], or the request for one. There is one of the two at most.
#[derive(Debug, Default)]
pub struct InputCompletion {
    /// The open list.
    open: Option<OpenList>,
    /// The list asked for and not yet given; dropping it cancels the request.
    pending: Option<PendingList>,
    /// Tells when the text loses the keyboard, with the operating system's window that it is for.
    keyboard_loss: Option<(WindowId, Subscription)>,
}

impl InputCompletion {
    /// Returns whether a list is open.
    pub const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns whether a list was asked for that is not there yet.
    pub const fn is_awaited(&self) -> bool {
        self.pending.is_some()
    }
}

/// An open completion list, and the word that it completes.
#[derive(Debug)]
struct OpenList {
    /// The list.
    shown: ShownCompletionList,
    /// The line before the word.
    before: String,
    /// The editor whose language service gave the list and describes its items.
    editor: Entity<EditorView>,
}

/// A list asked for and not yet given.
#[derive(Debug)]
struct PendingList {
    /// The line before the word at the caret when the list was asked for.
    before: String,
    /// The line before the input that the list was asked for, and that input.
    asked: (String, String),
    /// How the list was asked for.
    opening: CompletionOpening,
    /// The editor whose language service is asked.
    editor: Entity<EditorView>,
    /// Waits for the answer; dropping it cancels the request.
    _task: Task<()>,
}

/// A line of text that is evaluated in the paused program and has the completion list of the editor while a person types in it.
///
/// The owner of the line keeps an [`InputCompletion`] and says how its line is read and changed. It gives each text that is typed to [`Self::type_text`], and
/// calls [`Self::after_deleting`], [`Self::follow_word`] or [`Self::close_completion`] after every other change of the line or its caret. It closes the list
/// when another call of the program becomes the current one ([`crate::CurrentCall`]). While the list is open it draws [`Self::open_completion_list`] and has
/// [`crate::HOSTED_LIST_KEY_CONTEXT`] among its key contexts, and its [`crate::CompletionHost`] calls [`Self::run_completion_action`].
pub trait CompletedInput: Sized + 'static {
    /// Why no list can be asked for while [`Self::line_at_caret`] has none, as a sentence.
    const CARET_ELSEWHERE: &'static str;

    /// Returns the list of the line.
    fn completion(&self) -> &InputCompletion;

    /// Returns the list of the line, to change it.
    fn completion_mut(&mut self) -> &mut InputCompletion;

    /// Returns the line and where the caret is in it, in bytes, or `None` when the caret is elsewhere or something is selected.
    fn line_at_caret<'text>(&'text self, app: &'text App) -> Option<(&'text str, usize)>;

    /// Returns where in `line` that begins which is evaluated.
    fn input_start(line: &str) -> usize;

    /// Returns where the program is paused that the line is evaluated in.
    ///
    /// # Errors
    ///
    /// Returns why there is no such place, as a sentence.
    fn place_of_input(&self, app: &App) -> Result<PlaceInDocument, String>;

    /// Puts `text`, which was typed, at the caret.
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text. It stays as it is then.
    fn insert_typed(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String>;

    /// Puts `text` in the place of the bytes `word` of the line, with the caret behind it, as one step that can be taken back.
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text. It stays as it is then.
    fn replace_word(&mut self, word: Range<usize>, text: &str, context: &mut Context<'_, Self>) -> Result<(), String>;

    /// Does what Enter does in the line without a list.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done.
    fn apply_input(&mut self, context: &mut Context<'_, Self>) -> Result<(), String>;

    /// Puts `text`, which was typed, at the caret as [`Self::insert_typed`] does. A single character may take the chosen row of the open list first, filter the
    /// list, or ask for one; a longer text closes it.
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text. It stays as it is then.
    fn type_text(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let mut characters = text.chars();
        let typed = characters.next().filter(|_| characters.next().is_none());
        match typed {
            Some(character) => before_typing(self, character, context),
            None => self.close_completion(context),
        }
        self.insert_typed(text, context)?;
        if let Some(character) = typed {
            self.after_typing(character, context);
        }
        Ok(())
    }

    /// Follows `character`, which was typed: filters the open list, or asks for one when the character is no part of a name or begins one. What is typed in
    /// front of the input asks for nothing.
    ///
    /// A list that is awaited follows the word too, unless the word only begins now: what was asked before, such as after a space, may have no list.
    fn after_typing(&mut self, character: char, context: &mut Context<'_, Self>) {
        self.follow_word(context);
        if self.completion().is_open() {
            return;
        }
        let Some((line, caret)) = self.line_at_caret(context) else { return };
        let typed_at = caret.saturating_sub(character.len_utf8());
        let previous = line.get(..typed_at).and_then(|before| before.chars().next_back());
        let is_wanted = typed_at >= Self::input_start(line) && opens_after_typing(character, previous);
        if is_wanted && (!self.completion().is_awaited() || is_name_character(character)) {
            ask_for_typing(self, CompletionTrigger::Typed(character), context);
        }
    }

    /// Follows what was deleted: filters the open list, or asks for one when the user wants that and the caret is at a word (COMPLETION-012).
    fn after_deleting(&mut self, context: &mut Context<'_, Self>) {
        self.follow_word(context);
        if self.completion().is_open() || self.completion().is_awaited() {
            return;
        }
        let Some((line, caret)) = self.line_at_caret(context) else { return };
        if opens_after_deleting(&snapshot_of(line), ByteOffset::new(caret), context) {
            ask_for_typing(self, CompletionTrigger::Invoked, context);
        }
    }

    /// Runs `action`, a command of the completion list, with `arguments` for those that take some, or returns `None` when the line has no list that it could
    /// act on (IMMEDIATE-036).
    ///
    /// # Errors
    ///
    /// Returns why the command could not run: an argument is missing or wrong, or nothing is chosen.
    fn run_completion_action(&mut self, action: CompletionAction, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Option<Result<(), String>> {
        if action == CompletionAction::Close && self.completion().is_awaited() {
            self.close_completion(context);
            return Some(Ok(()));
        }
        let open = self.completion_mut().open.as_mut()?;
        Some(match action {
            CompletionAction::CompleteWord | CompletionAction::ListMembers | CompletionAction::ToggleMode => return None,
            CompletionAction::Close => {
                self.close_completion(context);
                Ok(())
            }
            CompletionAction::Commit => take_selected(self, context),
            CompletionAction::CommitOrNewLine => {
                if open.shown.session().decide(CompletionKey::Enter) == KeyDecision::Commit {
                    take_selected(self, context)
                } else {
                    self.close_completion(context);
                    self.apply_input(context)
                }
            }
            CompletionAction::CommitItem => open.shown.run(action, arguments, context).and_then(|()| take_selected(self, context)),
            CompletionAction::SelectNext
            | CompletionAction::SelectPrevious
            | CompletionAction::SelectNextPage
            | CompletionAction::SelectPreviousPage
            | CompletionAction::SelectItem
            | CompletionAction::Scroll
            | CompletionAction::ToggleExpander
            | CompletionAction::Filter(_) => {
                let outcome = open.shown.run(action, arguments, context);
                describe_selected(self, context);
                context.notify();
                outcome
            }
        })
    }

    /// Asks for the list at the caret, opened as `opening` after `trigger`, in place of the list that is open or asked for.
    ///
    /// # Errors
    ///
    /// Returns why there is no list, as a sentence: the caret is not in the input of the line, the program is not paused, or the names at its place are not
    /// known (IMMEDIATE-034).
    fn ask_for_completion(&mut self, trigger: CompletionTrigger, opening: CompletionOpening, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (line, caret) = self.line_at_caret(context).ok_or_else(|| Self::CARET_ELSEWHERE.to_owned())?;
        let start = Self::input_start(line);
        let (Some((before_input, input)), Some(caret_in_input)) = (line.split_at_checked(start), caret.checked_sub(start)) else {
            return Err("The caret is in front of what is run.".to_owned());
        };
        let word_start = word_start_before(&snapshot_of(line), ByteOffset::new(caret)).get().max(start);
        let before = line.get(..word_start).unwrap_or_default().to_owned();
        let asked = (before_input.to_owned(), input.to_owned());
        let input = snapshot_of(input);
        let place = self.place_of_input(context)?;
        let request =
            place.editor.update(context, |view, _| view.complete_input((place.offset, place.version), &input, ByteOffset::new(caret_in_input), trigger))?;
        self.close_completion(context);
        let task = context.spawn(async move |owner, task_context| {
            let answer = request.await;
            if let Err(error) = owner.update(task_context, |this, update_context| take_completion_list(this, answer, update_context)) {
                tracing::debug!(%error, "a line went before its completion list arrived");
            }
        });
        self.completion_mut().pending = Some(PendingList { before, asked, opening, editor: place.editor, _task: task });
        Ok(())
    }

    /// Closes the list and gives up the request for one.
    fn close_completion(&mut self, context: &mut Context<'_, Self>) {
        let completion = self.completion_mut();
        completion.pending = None;
        if completion.open.take().is_some() {
            context.notify();
        }
    }

    /// Closes the list, or gives up the one that is awaited, whenever `focus`, that of the line in `window`, loses the keyboard from now on (IMMEDIATE-034).
    /// The view with the line calls this each time it is drawn.
    fn follow_keyboard_loss(&mut self, focus: &FocusHandle, window: &mut Window, context: &mut Context<'_, Self>) {
        let id = window.window_handle().window_id();
        if self.completion().keyboard_loss.as_ref().is_none_or(|(followed, _)| *followed != id) {
            let loss = context.on_blur(focus, window, |this, _, blur_context| this.close_completion(blur_context));
            self.completion_mut().keyboard_loss = Some((id, loss));
        }
    }

    /// Keeps the open list, or the one asked for, on the word at the caret: filters the open one by the word as it is now, and closes it or gives up the
    /// request once the caret has left the word or the text before it is another one.
    fn follow_word(&mut self, context: &mut Context<'_, Self>) {
        if self.completion().pending.as_ref().is_some_and(|pending| word_behind(self, &pending.before, context).is_none()) {
            self.completion_mut().pending = None;
        }
        let Some(open) = &self.completion().open else { return };
        let Some(word) = word_behind(self, &open.before, context) else {
            self.close_completion(context);
            return;
        };
        let filter_text = text_at(self, word, context).unwrap_or_default().to_owned();
        if let Some(followed) = &mut self.completion_mut().open {
            followed.shown.set_filter_text(&filter_text, context);
        }
        describe_selected(self, context);
        context.notify();
    }

    /// Returns the open list with the range of its word in the line.
    fn open_completion_list(&self, app: &App) -> Option<(&ShownCompletionList, Range<usize>)> {
        let open = self.completion().open.as_ref()?;
        Some((&open.shown, word_behind(self, &open.before, app)?))
    }

    /// Returns what automation shows of the list, `null` while none is open. It is for a person only (IMMEDIATE-036).
    fn completion_state(&self, app: &App) -> Value {
        self.completion().open.as_ref().map_or(Value::Null, |open| open.shown.state(word_behind(self, &open.before, app)))
    }
}

/// Lets the open list of `owner` decide what `character`, which is about to be typed, does: filter the list, take the chosen row first, or close it. A
/// character that cannot be part of a name gives up a list that is still awaited.
fn before_typing<Owner: CompletedInput>(owner: &mut Owner, character: char, context: &mut Context<'_, Owner>) {
    match owner.completion().open.as_ref().map(|open| open.shown.session().decide(CompletionKey::Character(character))) {
        Some(KeyDecision::Commit) => {
            if let Err(reason) = take_selected(owner, context) {
                tell(reason, context);
            }
        }
        Some(KeyDecision::Close) => owner.close_completion(context),
        None if !is_name_character(character) => owner.completion_mut().pending = None,
        Some(KeyDecision::Filter) | None => {}
    }
}

/// Asks for a list in the line of `owner` because of what was typed. Why there is none is not told: whoever types did not ask (IMMEDIATE-034).
fn ask_for_typing<Owner: CompletedInput>(owner: &mut Owner, trigger: CompletionTrigger, context: &mut Context<'_, Owner>) {
    if let Err(reason) = owner.ask_for_completion(trigger, CompletionOpening::Typed, context) {
        tracing::debug!(%reason, "no completion list was asked for");
    }
}

/// Opens the list that the language service gave `owner`, filtered by the word as it is now, or takes the one row that fits when Complete Word asked.
fn take_completion_list<Owner: CompletedInput>(
    owner: &mut Owner,
    answer: Result<Option<CompletionList>, LanguageServiceError>,
    context: &mut Context<'_, Owner>,
) {
    let Some(pending) = owner.completion_mut().pending.take() else { return };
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
    let Some(filter_text) = word_behind(owner, &before, context).and_then(|current| text_at(owner, current, context)) else { return };
    let Some(session) = open_completion_session(list, filter_text, pending.opening, context) else { return };
    let session = session.outlining_only();
    if pending.opening == CompletionOpening::CompleteWord
        && let Some(item) = session.sole_match().cloned()
    {
        if let Err(reason) = take_item(owner, &item, &before, context) {
            tell(reason, context);
        }
        return;
    }
    owner.completion_mut().open = Some(OpenList { shown: ShownCompletionList::new(session), before, editor: pending.editor });
    describe_selected(owner, context);
    context.notify();
}

/// Puts the row of the list of `owner` that is outlined or chosen in the place of the word.
///
/// # Errors
///
/// Returns why not. The line stays as it is then.
fn take_selected<Owner: CompletedInput>(owner: &mut Owner, context: &mut Context<'_, Owner>) -> Result<(), String> {
    let open = owner.completion().open.as_ref().ok_or_else(|| "No completion list is open.".to_owned())?;
    let item = open.shown.session().selected_item().cloned().ok_or_else(|| "No item of the completion list is selected.".to_owned())?;
    let before = open.before.clone();
    take_item(owner, &item, &before, context)
}

/// Puts `item` in the place of the word behind `before` in the line of `owner`, with the caret behind it, and closes the list. Nothing is run. What is taken is
/// not remembered for later lists, because an agent reads those of the editor, and their order would tell what a person has typed here (IMMEDIATE-035).
///
/// # Errors
///
/// Returns why not. The line stays as it is then.
fn take_item<Owner: CompletedInput>(owner: &mut Owner, item: &CompletionItem, before: &str, context: &mut Context<'_, Owner>) -> Result<(), String> {
    let word = word_behind(owner, before, context).ok_or_else(|| "The caret is no longer in the word being completed.".to_owned())?;
    let CompletionInsertion::Text(text) = &item.insertion else {
        return Err("This item can only be written into a document.".to_owned());
    };
    owner.replace_word(word, text, context)?;
    owner.close_completion(context);
    Ok(())
}

/// Has the marked row of the list of `owner` described once it has stayed the same for a while (COMPLETION-140).
fn describe_selected<Owner: CompletedInput>(owner: &mut Owner, context: &Context<'_, Owner>) {
    if let Some(open) = &mut owner.completion_mut().open {
        open.shown.describe_selected(
            |this: &mut Owner| this.completion_mut().open.as_mut().map(|described| &mut described.shown),
            |this, item, ask_context| {
                let editor = this.completion().open.as_ref()?.editor.clone();
                editor.update(ask_context, |view, _| view.describe_completion_item(item))
            },
            context,
        );
    }
}

/// Returns where the word behind `before` is in the line of `owner`, or `None` when the line does not begin with that any more or the caret is not in the word.
fn word_behind(owner: &impl CompletedInput, before: &str, app: &App) -> Option<Range<usize>> {
    let (line, caret) = owner.line_at_caret(app)?;
    if caret < before.len() || !line.starts_with(before) {
        return None;
    }
    let word = before.len()..word_end_after(&snapshot_of(line), ByteOffset::new(before.len())).get();
    (caret <= word.end).then_some(word)
}

/// Returns the bytes `range` of the line of `owner`.
fn text_at<'text>(owner: &'text impl CompletedInput, range: Range<usize>, app: &'text App) -> Option<&'text str> {
    owner.line_at_caret(app)?.0.get(range)
}

/// Returns `text` for the functions that find words in it, and for the language service. A line has no versions: its list is followed by its text.
fn snapshot_of(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Says `reason` in the status bar. It can tell something of the line, so it is kept from an agent that may not read that (IMMEDIATE-023).
fn tell(reason: String, app: &mut App) {
    StatusMessage::set_guarded(app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT)));
}
