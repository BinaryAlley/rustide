//! The completion list in the text editor (specs/editor/completion-list.md): asking the file's language service for a
//! list as the user types or asks, filtering and selecting it through the [`CompletionSession`] model, committing the
//! chosen item, and describing the selected one.
//!
//! Nothing here waits on the language service (AGENTS.md rule 24): each request runs in a task the editor keeps, and
//! dropping the task, when its answer is no longer needed, cancels the request (AGENTS.md rule 26). Every answer is
//! moved to the current text before it is used, or dropped when it cannot be (AGENTS.md rule 25).

use std::{borrow::Cow, cell::Cell, ops::Range, rc::Rc, time::Duration};

use gpui::{App, Context, Global, Task};
use rustide_commands::{CommandArguments, CommandError};
use rustide_editor::{
    COMPLETION_PAGE_ROWS, CompletionHistory, CompletionKey, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession, EditorModel, KeyDecision,
};
use rustide_language::{
    Accessibility, CompletionCommit, CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind, CompletionList,
    CompletionTrigger, LanguageServiceError,
};
use rustide_text::{Bias, ByteOffset, TextEdit, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::CompletionAction,
    completion_settings::{DEFAULT_COMPLETION_MODE, DefaultCompletionMode, LAST_COMPLETION_MODE, SHOW_UNIMPORTED_ITEMS, register_completion_settings},
    editor_commands::{CaretAction, CaretTarget, EditAction, EditorAction},
    editor_view::report,
};

/// How long the selection must stay on an item before its description is asked for (COMPLETION-140).
const DESCRIPTION_DELAY: Duration = Duration::from_millis(400);

/// Why a command that works on the completion list did nothing (AGENTS.md rule 30).
const NO_LIST: &str = "No completion list is open.";

/// The application's completion preferences and memory: the mode lists open in (COMPLETION-080), and the items
/// committed so far, which later lists prefer (COMPLETION-033).
#[derive(Debug, Default)]
pub(crate) struct CompletionPreferences {
    /// In which mode Rustide starts, as the setting said when [`Self::mode`] was last taken from it.
    default_mode: DefaultCompletionMode,
    /// The mode lists open in unless the language requires suggestion mode.
    mode: CompletionMode,
    /// The items committed, for preferring them among equally good matches.
    history: CompletionHistory,
}

impl Global for CompletionPreferences {}

/// An editor's completion list and the requests behind it.
#[derive(Default)]
pub(crate) struct EditorCompletion {
    /// The open list.
    open: Option<OpenList>,
    /// The list asked for and not yet given; dropping it cancels the request.
    pending: Option<PendingList>,
    /// The item whose description is shown or asked for.
    described: Option<CompletionItemId>,
    /// The selected item's description, once the language service gave it.
    description: Option<CompletionDescription>,
    /// The wait before asking for the description, then the request; dropping it cancels the request.
    description_task: Option<Task<()>>,
    /// The request for the edits that commit an item; it outlives the list, which closes as soon as the item commits.
    commit_task: Option<Task<()>>,
    /// Whether that request has not been answered yet.
    is_commit_waiting: bool,
}

impl EditorCompletion {
    /// Returns whether a list is open, for the key context of the list's commands.
    pub(crate) const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns whether an item was committed whose edits the language service still has to give.
    pub(crate) const fn is_commit_waiting(&self) -> bool {
        self.is_commit_waiting
    }
}

/// An open completion list: the model that filters and selects it, and where its word starts.
struct OpenList {
    /// Filters, orders and selects the items.
    session: CompletionSession,
    /// Where the word being completed starts.
    word: WordStart,
    /// How wide the list has been drawn since it opened, as it is at 100% zoom (COMPLETION-104).
    width: Rc<Cell<f32>>,
    /// How many rows below the first row in view the selected item was when the selection or the items changed last. Its description stays there while the
    /// wheel scrolls the list (COMPLETION-064).
    described_row: usize,
}

impl OpenList {
    /// Returns the list just opened, with `session`, for the word that starts at `word`.
    fn new(session: CompletionSession, word: WordStart) -> Self {
        let mut open = Self { session, word, width: Rc::default(), described_row: 0 };
        open.place_description();
        open
    }

    /// Puts the description beside the selected item, wherever that is in the view now.
    fn place_description(&mut self) {
        let selected = self.session.selection().map_or(0, |selection| match selection {
            CompletionSelection::Full(index) | CompletionSelection::Soft(index) => index,
        });
        self.described_row = selected.saturating_sub(self.session.first_visible_row()).min(COMPLETION_PAGE_ROWS - 1);
    }
}

/// What the completion list is drawn from.
pub(crate) struct CompletionDrawing<'view> {
    /// The open list's model.
    pub(crate) session: &'view CompletionSession,
    /// The range of the word being completed.
    pub(crate) word: Range<ByteOffset>,
    /// The selected item's description, once it is known.
    pub(crate) description: Option<&'view CompletionDescription>,
    /// How many rows below the first row in view the description's top is.
    pub(crate) described_row: usize,
    /// How wide the list has been drawn since it opened, as it is at 100% zoom. Drawing it writes this.
    pub(crate) width: &'view Rc<Cell<f32>>,
}

/// A list asked for and not yet given.
struct PendingList {
    /// Where the word at the caret started when the list was asked for.
    word: WordStart,
    /// How the list was asked for.
    opening: CompletionOpening,
    /// Waits for the answer; dropping it cancels the request.
    _task: Task<()>,
}

/// Where the word being completed starts, in the text at a version: moved forward as the text changes.
#[derive(Debug, Clone, Copy)]
struct WordStart {
    /// The start's offset.
    offset: ByteOffset,
    /// The version of the text the offset refers to.
    version: TextVersion,
}

impl EditorView {
    /// Runs `action`, a completion command, with `arguments` for the commands that take some.
    ///
    /// # Errors
    ///
    /// Returns why the command could not run: no list is open for a command on the list, an argument is missing or
    /// wrong, or no language service gives completions for the file.
    pub(crate) fn run_completion_action(
        &mut self,
        action: CompletionAction,
        arguments: &CommandArguments,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        match action {
            CompletionAction::CompleteWord => return self.ask_for_completion(CompletionTrigger::Invoked, CompletionOpening::CompleteWord, context),
            CompletionAction::ListMembers => return self.ask_for_completion(CompletionTrigger::Invoked, CompletionOpening::ListMembers, context),
            CompletionAction::ToggleMode => {
                let preferences = context.default_global::<CompletionPreferences>();
                preferences.mode = match preferences.mode {
                    CompletionMode::Completion => CompletionMode::Suggestion,
                    CompletionMode::Suggestion => CompletionMode::Completion,
                };
                if preferences.default_mode == DefaultCompletionMode::LastUsed {
                    let mode = preferences.mode;
                    SettingsRegistry::set(context, &LAST_COMPLETION_MODE, mode);
                }
                context.notify();
                return Ok(());
            }
            CompletionAction::Commit => return self.commit_selected(None, context),
            CompletionAction::CommitOrNewLine => {
                let decision = self.completion.open.as_ref().ok_or_else(|| NO_LIST.to_owned())?.session.decide(CompletionKey::Enter);
                if decision == KeyDecision::Commit {
                    return self.commit_selected(None, context);
                }
                self.close_completion(context);
                return self.run_action(EditorAction::Edit(EditAction::NewLine), &CommandArguments::default(), context);
            }
            CompletionAction::Close => {
                self.completion.open.as_ref().ok_or_else(|| NO_LIST.to_owned())?;
                self.close_completion(context);
                return Ok(());
            }
            CompletionAction::CommitItem => {
                let open = self.completion.open.as_mut().ok_or_else(|| NO_LIST.to_owned())?;
                let index = index_argument(arguments, open.session.shown_items().len())?;
                open.session.select_shown(index);
                return self.commit_selected(None, context);
            }
            CompletionAction::SelectNext
            | CompletionAction::SelectPrevious
            | CompletionAction::SelectNextPage
            | CompletionAction::SelectPreviousPage
            | CompletionAction::SelectItem
            | CompletionAction::Scroll
            | CompletionAction::ToggleExpander
            | CompletionAction::Filter(_) => {}
        }
        self.run_list_action(action, arguments, context)
    }

    /// Runs `action`, a command that selects, scrolls or filters the open list, with `arguments` for the commands that
    /// take some.
    ///
    /// # Errors
    ///
    /// Returns why the command could not run: no list is open, or an argument is missing or wrong.
    fn run_list_action(&mut self, action: CompletionAction, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.completion.open.as_mut().ok_or_else(|| NO_LIST.to_owned())?;
        let session = &mut open.session;
        match action {
            CompletionAction::SelectNext => session.select_next(),
            CompletionAction::SelectPrevious => session.select_previous(),
            CompletionAction::SelectNextPage => session.select_next_page(),
            CompletionAction::SelectPreviousPage => session.select_previous_page(),
            CompletionAction::SelectItem => session.select_shown(index_argument(arguments, session.shown_items().len())?),
            CompletionAction::Scroll => session.scroll_by(rows_argument(arguments)?),
            CompletionAction::ToggleExpander => with_history(context, |history| session.toggle_expander(history)),
            CompletionAction::Filter(kind) => with_history(context, |history| session.toggle_kind_filter(kind, history)),
            CompletionAction::CompleteWord
            | CompletionAction::ListMembers
            | CompletionAction::ToggleMode
            | CompletionAction::Commit
            | CompletionAction::CommitOrNewLine
            | CompletionAction::Close
            | CompletionAction::CommitItem => {}
        }
        if action != CompletionAction::Scroll {
            open.place_description();
        }
        self.refresh_description(context);
        context.notify();
        Ok(())
    }

    /// Runs `action`, an editor command, keeping the completion list in step: a typed character may commit the list's
    /// item, filter the list or ask for a new one; moving the caret out of the word, or any other edit, closes it.
    ///
    /// # Errors
    ///
    /// Returns why the action could not run: the document is closed to the agent that wants this, the file is not open, an
    /// argument is missing or wrong, or the edit was rejected.
    pub(crate) fn run_action(&mut self, action: EditorAction, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        if action.changes_text() {
            // Before the list does anything, so that an agent that is refused does not disturb what the user is doing.
            self.check_access(context)?;
        }
        let typed = typed_character(action, arguments);
        let formats = self.note_formatting_trigger(action, typed);
        let previous = typed.and_then(|_| self.model()).and_then(|model| model.snapshot().character_before(model.selection().start()));
        if action == EditorAction::Edit(EditAction::InsertText) {
            match typed {
                Some(character) => self.before_typing(character, context),
                None => self.close_completion(context),
            }
        }
        self.run_editor_action(action, arguments, context)?;
        match action {
            EditorAction::Edit(EditAction::InsertText) => {
                if let Some(character) = typed {
                    self.after_typing(character, previous, context);
                }
            }
            EditorAction::Caret(CaretAction::Move(CaretTarget::Left | CaretTarget::Right))
            | EditorAction::Edit(EditAction::DeleteBackward | EditAction::DeleteForward) => self.follow_word(context),
            EditorAction::View(_) | EditorAction::Outlining(_) => {}
            EditorAction::Caret(_) | EditorAction::Edit(_) => self.close_completion(context),
        }
        if let Some(noted) = formats {
            self.format_after(noted, context);
        }
        Ok(())
    }

    /// Lets the open list decide what the character about to be typed does: filter it, commit its selected item first
    /// (COMPLETION-066), or close it. A character that cannot be part of a name drops a list still on its way.
    fn before_typing(&mut self, character: char, context: &mut Context<'_, Self>) {
        let decision = self.completion.open.as_ref().map(|open| open.session.decide(CompletionKey::Character(character)));
        match decision {
            Some(KeyDecision::Commit) => {
                if let Err(message) = self.commit_selected(Some(character), context) {
                    report(context, message);
                }
            }
            Some(KeyDecision::Close) => self.close_completion(context),
            None if !is_name_character(character) => self.completion.pending = None,
            Some(KeyDecision::Filter) | None => {}
        }
    }

    /// Follows the typed character: filters the open list, or asks for a list when the character is not part of a
    /// name or starts one, after `previous`, the character before it (COMPLETION-001, COMPLETION-002).
    fn after_typing(&mut self, character: char, previous: Option<char>, context: &mut Context<'_, Self>) {
        if self.completion.open.is_some() || self.completion.pending.is_some() {
            self.follow_word(context);
            return;
        }
        let starts_name = is_name_character(character) && !previous.is_some_and(is_name_character);
        if (!is_name_character(character) || starts_name)
            && let Err(message) = self.ask_for_completion(CompletionTrigger::Typed(character), CompletionOpening::Typed, context)
        {
            tracing::debug!(%message, "no completion list was asked for");
        }
    }

    /// Asks the language service for the list at the caret, dropping the list open or asked for before.
    ///
    /// # Errors
    ///
    /// Returns why no list can be asked for: the file is not open, or no language service gives completions for it.
    fn ask_for_completion(&mut self, trigger: CompletionTrigger, opening: CompletionOpening, context: &mut Context<'_, Self>) -> Result<(), String> {
        let model = self.model().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let snapshot = model.snapshot();
        let caret = model.selection().head;
        let word = WordStart { offset: word_start_before(&snapshot, caret), version: snapshot.version() };
        let document = self.language_document().ok_or_else(|| "No language service gives completions for this file.".to_owned())?;
        let request = document.complete(&snapshot, caret, trigger);
        self.close_completion(context);
        let origin = CommandDispatcher::origin(context);
        let task = context.spawn(async move |view, task_context| {
            let answer = request.await;
            let taken = task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |origin_app| {
                    view.update(origin_app, |this, view_context| this.take_completion_list(answer, view_context))
                })
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before its completion list arrived");
            }
        });
        self.completion.pending = Some(PendingList { word, opening, _task: task });
        Ok(())
    }

    /// Opens the list the language service gave, after moving it to the current text, filtered by the word as it is
    /// now (AGENTS.md rule 25); or, for Complete Word, commits the one item that matches the word (COMPLETION-010).
    fn take_completion_list(&mut self, answer: Result<Option<CompletionList>, LanguageServiceError>, context: &mut Context<'_, Self>) {
        let Some(pending) = self.completion.pending.take() else { return };
        let list = match answer {
            Ok(Some(list)) => list,
            Ok(None) | Err(LanguageServiceError::Outdated) => return,
            Err(error) => {
                report(context, format!("The completion list could not be made: {error}"));
                return;
            }
        };
        let Some((word, range)) = self.current_word_of_list(&list) else {
            tracing::debug!("a completion list was dropped: its span does not fit the text, or the caret left its word");
            return;
        };
        let Some(model) = self.model() else { return };
        let filter_text = model.snapshot().text_in(range.clone()).ok().map_or_else(String::new, Cow::into_owned);
        let mode = context.try_global::<CompletionPreferences>().map_or_else(CompletionMode::default, |preferences| preferences.mode);
        let has_unimported_items = SettingsRegistry::get(context, &SHOW_UNIMPORTED_ITEMS);
        let session = with_history(context, |history| {
            let mut opened = CompletionSession::open(list, &filter_text, pending.opening, mode, history);
            if !has_unimported_items {
                opened.turn_expander_off(history);
            }
            opened
        });
        if session.shown_items().is_empty() {
            return;
        }
        if pending.opening == CompletionOpening::CompleteWord
            && let Some(item) = session.sole_match().cloned()
        {
            if let Err(message) = self.commit_item(item, range, None, context) {
                report(context, message);
            }
            return;
        }
        self.completion.open = Some(OpenList::new(session, word));
        self.close_information(context);
        self.refresh_description(context);
        context.notify();
    }

    /// Returns where the word of `list` starts and its range now, or `None` when the list's span is not a range of the
    /// text at its version or the caret is no longer in the word.
    fn current_word_of_list(&self, list: &CompletionList) -> Option<(WordStart, Range<ByteOffset>)> {
        let model = self.model()?;
        if list.span.start > list.span.end {
            return None;
        }
        let snapshot = model.snapshot();
        let start = model.map_offset(list.span.start, list.version, Bias::Left).ok()?;
        let end = model.map_offset(list.span.end, list.version, Bias::Left).ok()?;
        snapshot.text_in(start..end.max(start)).ok()?;
        let word = WordStart { offset: start, version: snapshot.version() };
        let range = start..word_end_after(&snapshot, start);
        let caret = model.selection().head;
        (model.selection().is_empty() && range.start <= caret && caret <= range.end).then_some((word, range))
    }

    /// Returns the range of the word that starts at `word` as the text is now, or `None` when the text just before it
    /// was edited, or the caret is not in it or selects text (COMPLETION-045, COMPLETION-070).
    fn word_range(&self, word: WordStart) -> Option<Range<ByteOffset>> {
        let model = self.model()?;
        let snapshot = model.snapshot();
        if let Ok(Some(change)) = model.changed_since(word.version)
            && change.start < word.offset
            && change.old_end >= word.offset
        {
            return None;
        }
        let start = model.map_offset(word.offset, word.version, Bias::Left).ok()?;
        let range = start..word_end_after(&snapshot, start);
        let caret = model.selection().head;
        (model.selection().is_empty() && range.start <= caret && caret <= range.end).then_some(range)
    }

    /// Keeps the open list, or the list asked for, on the word at the caret: filters the open list by the word as it is
    /// now (COMPLETION-040, COMPLETION-044, COMPLETION-045), and closes the list or drops the request once the caret
    /// leaves the word.
    pub(crate) fn follow_word(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.model().map(EditorModel::version) else { return };
        if let Some(pending) = self.completion.pending.as_ref() {
            match self.word_range(pending.word) {
                Some(range) => {
                    if let Some(still_pending) = self.completion.pending.as_mut() {
                        still_pending.word = WordStart { offset: range.start, version };
                    }
                }
                None => self.completion.pending = None,
            }
        }
        let Some(word) = self.completion.open.as_ref().map(|open| open.word) else { return };
        let Some(range) = self.word_range(word) else {
            self.close_completion(context);
            return;
        };
        let filter_text = self.model().and_then(|model| model.snapshot().text_in(range.clone()).ok().map(Cow::into_owned)).unwrap_or_default();
        let Some(open) = self.completion.open.as_mut() else { return };
        open.word = WordStart { offset: range.start, version };
        if open.session.filter_text() != filter_text {
            let session = &mut open.session;
            with_history(context, |history| session.set_filter_text(&filter_text, history));
            open.place_description();
        }
        self.refresh_description(context);
        context.notify();
    }

    /// Commits the selected item over the word, then types `character` when one was typed to commit it.
    ///
    /// # Errors
    ///
    /// Returns why nothing was committed: no list is open, nothing is selected, the caret left the word, or the document is closed to the agent that wants
    /// this.
    fn commit_selected(&mut self, character: Option<char>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.completion.open.as_ref().ok_or_else(|| NO_LIST.to_owned())?;
        let item = open.session.selected_item().cloned().ok_or_else(|| "No item of the completion list is selected.".to_owned())?;
        let range = self.word_range(open.word).ok_or_else(|| "The caret is no longer in the word being completed.".to_owned())?;
        self.commit_item(item, range, character, context)
    }

    /// Commits `item` over `range`, closing the list: an item written as text replaces the word at once (rule 24); any
    /// other asks the language service for its edits, given `character` when one was typed to commit it, and applies
    /// them when they arrive (COMPLETION-023, COMPLETION-065), on behalf of whoever commits it.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: the document is closed to the agent that wants this, or the text could not be replaced.
    fn commit_item(&mut self, item: CompletionItem, range: Range<ByteOffset>, character: Option<char>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        context.default_global::<CompletionPreferences>().history.record_commit(&item);
        self.close_completion(context);
        match item.insertion {
            CompletionInsertion::Text(text) => {
                let model = self.model_to_change(context)?;
                let replaced = model.replace_text(vec![TextEdit::new(range, text)], None).map_err(|error| error.to_string());
                self.text_replaced(context);
                replaced
            }
            CompletionInsertion::Complex => {
                let Some(snapshot) = self.model().map(EditorModel::snapshot) else { return Ok(()) };
                let Some(document) = self.language_document() else { return Ok(()) };
                let request = document.commit_completion(&snapshot, item.id, character);
                let origin = CommandDispatcher::origin(context);
                self.completion.is_commit_waiting = true;
                self.completion.commit_task = Some(context.spawn(async move |view, task_context| {
                    let answer = request.await;
                    let applied = task_context.update(|app| {
                        CommandDispatcher::run_for(app, origin, |origin_app| {
                            view.update(origin_app, |this, view_context| {
                                this.completion.is_commit_waiting = false;
                                this.apply_commit(answer, view_context);
                                this.format_after_commit(view_context);
                            })
                        })
                    });
                    if let Err(error) = applied {
                        tracing::debug!(%error, "an editor closed before the edits of a completion arrived");
                    }
                }));
                Ok(())
            }
        }
    }

    /// Applies the edits that commit an item, moved to the current text, as one undo step; edits that do not fit the
    /// text are not applied at all, and the text stays as typed.
    fn apply_commit(&mut self, answer: Result<CompletionCommit, LanguageServiceError>, context: &mut Context<'_, Self>) {
        let commit = match answer {
            Ok(commit) => commit,
            Err(error) => {
                report(context, format!("The completion could not be committed: {error}"));
                return;
            }
        };
        let Some(model) = self.model() else { return };
        let is_in_order = commit.edits.iter().try_fold(ByteOffset::default(), |previous_end, edit| {
            (edit.range.start >= previous_end && edit.range.start <= edit.range.end).then_some(edit.range.end)
        });
        let moved: Option<Vec<TextEdit>> = is_in_order.and_then(|_| {
            commit
                .edits
                .into_iter()
                .map(|edit| {
                    let start = model.map_offset(edit.range.start, commit.version, Bias::Left).ok()?;
                    let end = model.map_offset(edit.range.end, commit.version, Bias::Left).ok()?;
                    Some(TextEdit::new(start..end.max(start), edit.text))
                })
                .collect()
        });
        let (is_same_text, head) = (commit.version == model.version(), model.selection().head);
        let Some(edits) = moved else {
            report(context, "The language service's edits for the completion do not fit the text, so none was made.".to_owned());
            return;
        };
        // What was typed since, such as the character that commits the item, stays before the caret.
        let caret = if is_same_text { commit.caret } else { Some(offset_after(&edits, head)) };
        let replaced = self.model_to_change(context).and_then(|current| current.replace_text(edits, caret).map_err(|error| error.to_string()));
        match replaced {
            Ok(()) => self.text_replaced(context),
            Err(message) => report(context, format!("The language service's edits for the completion were not made: {message}")),
        }
    }

    /// Asks for the selected item's description once the selection has stayed on it for [`DESCRIPTION_DELAY`], and
    /// hides the description shown at once when the selection moves (COMPLETION-140).
    fn refresh_description(&mut self, context: &mut Context<'_, Self>) {
        let selected = self.completion.open.as_ref().and_then(|open| open.session.selected_item()).map(|item| item.id);
        if selected == self.completion.described {
            return;
        }
        self.completion.described = selected;
        self.completion.description = None;
        self.completion.description_task = None;
        let Some(id) = selected else { return };
        let executor = context.background_executor().clone();
        self.completion.description_task = Some(context.spawn(async move |view, task_context| {
            executor.timer(DESCRIPTION_DELAY).await;
            let Ok(Some(request)) = view.update(task_context, |this, _| this.language_document().map(|document| document.describe_completion(id))) else {
                return;
            };
            let answer = request.await;
            let shown = view.update(task_context, |this, update_context| {
                if this.completion.described != Some(id) {
                    return;
                }
                match answer {
                    Ok(description) => this.completion.description = Some(description),
                    Err(error) => tracing::debug!(%error, "the selected item was not described"),
                }
                update_context.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "an editor closed before the selected item was described");
            }
        }));
    }

    /// Closes the list, dropping the requests for a list and a description, which cancels them.
    pub(crate) fn close_completion(&mut self, context: &mut Context<'_, Self>) {
        let commit_task = self.completion.commit_task.take();
        let is_commit_waiting = self.completion.is_commit_waiting;
        let was_open = self.completion.is_open();
        self.completion = EditorCompletion { commit_task, is_commit_waiting, ..EditorCompletion::default() };
        if was_open {
            context.notify();
        }
    }

    /// Returns what automation shows of the completion list (AGENTS.md rule 61), `null` while none is open.
    pub(crate) fn completion_state(&self) -> Value {
        let Some(open) = self.completion.open.as_ref() else { return Value::Null };
        let session = &open.session;
        let span = self.word_range(open.word).map_or(Value::Null, |range| json!({ "start": range.start.get(), "end": range.end.get() }));
        let items: Vec<Value> = session
            .shown_items()
            .iter()
            .filter_map(|shown| {
                let item = session.item(shown)?;
                let matched: Vec<Value> = shown.matched_ranges.iter().map(|range| json!([range.start, range.end])).collect();
                Some(json!({
                    "id": item.id.get(),
                    "text": item.display_text,
                    "suffix": item.display_suffix,
                    "secondaryText": item.secondary_text,
                    "kind": kind_name(item.kind),
                    "accessibility": accessibility_name(item.accessibility),
                    "matchedRanges": matched,
                }))
            })
            .collect();
        let selection = session.selection().map_or(Value::Null, |selection| match selection {
            CompletionSelection::Full(index) => json!({ "index": index, "isSoft": false }),
            CompletionSelection::Soft(index) => json!({ "index": index, "isSoft": true }),
        });
        let kind_buttons: Vec<Value> =
            session.kind_buttons().iter().map(|button| json!({ "kind": kind_name(button.kind), "isOn": button.is_on, "isDimmed": button.is_dimmed })).collect();
        let description = self.completion.description.as_ref().map_or(Value::Null, |description| {
            let parts: Vec<Value> = description
                .parts
                .iter()
                .map(|part| json!({ "text": part.text, "classification": part.classification.as_ref().map(|classification| classification.name()) }))
                .collect();
            json!({ "parts": parts })
        });
        json!({
            "mode": mode_name(session.mode()),
            "filterText": session.filter_text(),
            "typedTextRow": session.typed_text_row(),
            "span": span,
            "items": items,
            "selection": selection,
            "firstVisibleRow": session.first_visible_row(),
            "kindButtons": kind_buttons,
            "expander": { "isEnabled": session.is_expander_enabled(), "isFilled": session.is_expander_filled() },
            "description": description,
        })
    }

    /// Returns what the open list is drawn from.
    pub(crate) fn completion_for_drawing(&self) -> Option<CompletionDrawing<'_>> {
        let open = self.completion.open.as_ref()?;
        let word = self.word_range(open.word)?;
        let description = self.completion.description.as_ref();
        Some(CompletionDrawing { session: &open.session, word, description, described_row: open.described_row, width: &open.width })
    }
}

/// Returns the name automation shows for the application's completion mode (COMPLETION-080).
pub(crate) fn completion_mode_name(app: &App) -> &'static str {
    mode_name(app.try_global::<CompletionPreferences>().map_or_else(CompletionMode::default, |preferences| preferences.mode))
}

/// Makes the application's completion preferences, with nothing committed yet, and registers their settings. Lists open in the mode that the default asks for,
/// from now on and again whenever another default is chosen (COMPLETION-080).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the settings is already registered.
pub(crate) fn register_completion_preferences(app: &mut App) -> Result<(), CommandError> {
    register_completion_settings(app)?;
    app.default_global::<CompletionPreferences>();
    follow_default_mode(app);
    app.observe_global::<SettingsRegistry>(follow_default_mode).detach();
    Ok(())
}

/// Starts in the mode that the default asks for when that is another default than before. After a change of any other setting, the mode that the user switched
/// to stays.
fn follow_default_mode(app: &mut App) {
    let default_mode = SettingsRegistry::get(app, &DEFAULT_COMPLETION_MODE);
    let mode = default_mode.starting_mode(app);
    let preferences = app.default_global::<CompletionPreferences>();
    if preferences.default_mode != default_mode {
        preferences.default_mode = default_mode;
        preferences.mode = mode;
    }
}

/// Runs `action` with the application's completion history.
fn with_history<Answer>(app: &App, action: impl FnOnce(&CompletionHistory) -> Answer) -> Answer {
    match app.try_global::<CompletionPreferences>() {
        Some(preferences) => action(&preferences.history),
        None => action(&CompletionHistory::new()),
    }
}

/// Returns the character `action` types, when it is `editor.insert-text` with exactly one character.
fn typed_character(action: EditorAction, arguments: &CommandArguments) -> Option<char> {
    if action != EditorAction::Edit(EditAction::InsertText) {
        return None;
    }
    let mut characters = arguments.get("text")?.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}

/// Returns where `offset` is once `edits`, which are in order, were made: beside the same text as before, and behind the new text of an edit that ends there or
/// that it was inside of.
fn offset_after(edits: &[TextEdit], offset: ByteOffset) -> ByteOffset {
    let (mut added, mut removed) = (0_usize, 0_usize);
    for edit in edits.iter().take_while(|edit| edit.range.start < offset || edit.range.end == offset) {
        added = added.saturating_add(edit.text.len());
        removed = removed.saturating_add(edit.range.end.min(offset).get().saturating_sub(edit.range.start.get()));
    }
    ByteOffset::new(offset.get().saturating_add(added).saturating_sub(removed))
}

/// Returns whether `character` can be part of a name, so typing it filters the list rather than committing it.
fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Returns where the word that ends at `caret` starts.
fn word_start_before(snapshot: &TextSnapshot, caret: ByteOffset) -> ByteOffset {
    let length: usize = snapshot.chars_before(caret).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    ByteOffset::new(caret.get().saturating_sub(length))
}

/// Returns where the word that starts at `start` ends.
fn word_end_after(snapshot: &TextSnapshot, start: ByteOffset) -> ByteOffset {
    let length: usize = snapshot.chars_after(start).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    ByteOffset::new(start.get().saturating_add(length))
}

/// Returns the shown item the argument `index` names, when it is below `shown`.
fn index_argument(arguments: &CommandArguments, shown: usize) -> Result<usize, String> {
    let text = arguments.get("index").ok_or_else(|| "The argument index is missing.".to_owned())?;
    match text.parse::<usize>() {
        Ok(index) if index < shown => Ok(index),
        _ => Err(format!("The argument index must be the position of a shown item, from 0 to {}, not {text}.", shown.saturating_sub(1))),
    }
}

/// Returns the rows the argument `rows` scrolls by.
fn rows_argument(arguments: &CommandArguments) -> Result<isize, String> {
    let text = arguments.get("rows").ok_or_else(|| "The argument rows is missing.".to_owned())?;
    text.parse::<isize>().map_err(|_| format!("The argument rows must be a whole number of rows, not {text}."))
}

/// Returns the name automation shows for `mode`.
const fn mode_name(mode: CompletionMode) -> &'static str {
    match mode {
        CompletionMode::Completion => "completion",
        CompletionMode::Suggestion => "suggestion",
    }
}

/// Returns the name automation shows for `kind`.
pub(crate) const fn kind_name(kind: CompletionItemKind) -> &'static str {
    match kind {
        CompletionItemKind::Namespace => "namespace",
        CompletionItemKind::Class => "class",
        CompletionItemKind::Structure => "structure",
        CompletionItemKind::Interface => "interface",
        CompletionItemKind::Enum => "enum",
        CompletionItemKind::Delegate => "delegate",
        CompletionItemKind::Constant => "constant",
        CompletionItemKind::Field => "field",
        CompletionItemKind::Event => "event",
        CompletionItemKind::Property => "property",
        CompletionItemKind::Method => "method",
        CompletionItemKind::ExtensionMethod => "extensionMethod",
        CompletionItemKind::LocalOrParameter => "localOrParameter",
        CompletionItemKind::Keyword => "keyword",
        CompletionItemKind::Snippet => "snippet",
        CompletionItemKind::EnumMember => "enumMember",
        CompletionItemKind::Other => "other",
    }
}

/// Returns the name automation shows for `accessibility`.
pub(crate) const fn accessibility_name(accessibility: Accessibility) -> &'static str {
    match accessibility {
        Accessibility::Public => "public",
        Accessibility::Protected => "protected",
        Accessibility::Internal => "internal",
        Accessibility::Private => "private",
    }
}
