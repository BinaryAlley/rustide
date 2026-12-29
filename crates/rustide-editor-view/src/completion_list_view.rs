//! The completion list in the text editor (specs/editor/completion-list.md): asking the file's language service for a
//! list as the user types or asks, filtering and selecting it through the [`CompletionSession`] model, committing the
//! chosen item, and describing the selected one.
//!
//! Nothing here waits on the language service (AGENTS.md rule 24): each request runs in a task the editor keeps, and
//! dropping the task, when its answer is no longer needed, cancels the request (AGENTS.md rule 26). Every answer is
//! moved to the current text before it is used, or dropped when it cannot be (AGENTS.md rule 25).

use std::{borrow::Cow, mem, ops::Range};

use gpui::{App, Context, Global, Task, Window};
use rustide_commands::{CommandArguments, CommandError};
use rustide_editor::{CompletionHistory, CompletionKey, CompletionMode, CompletionOpening, EditorModel, KeyDecision};
use rustide_language::{Accessibility, CompletionItemKind, CompletionList, CompletionTrigger, LanguageServiceError};
use rustide_text::{Bias, ByteOffset, TextSnapshot};
use rustide_user_interface::{CommandDispatcher, PopupFocus, SettingsRegistry};
use serde_json::Value;

use crate::{
    EditorView,
    awaited_commits::AwaitedCommits,
    committed_edits::ListOrigin,
    completion_commands::CompletionAction,
    completion_settings::{DEFAULT_COMPLETION_MODE, DefaultCompletionMode, LAST_COMPLETION_MODE, register_completion_settings},
    completion_words::{CompletedWords, WordStart, is_name_character, opens_after_deleting, opens_after_typing, word_start_before},
    editor_commands::{CaretAction, CaretTarget, EditAction, EditorAction},
    editor_view::report,
    rename::give_up_rename_elsewhere,
    shown_completion_list::{ShownCompletionList, answered_completion_list, open_completion_session},
};

/// Why a command that works on the completion list did nothing (AGENTS.md rule 30).
const NO_LIST: &str = "No completion list is open.";

/// The application's completion preferences and memory: the mode lists open in (COMPLETION-080), and the items
/// committed so far, which later lists prefer (COMPLETION-033).
#[derive(Debug, Default)]
pub(crate) struct CompletionPreferences {
    /// In which mode Rustide starts, as the setting said when [`Self::mode`] was last taken from it.
    default_mode: DefaultCompletionMode,
    /// The mode lists open in unless the language requires suggestion mode.
    pub(crate) mode: CompletionMode,
    /// The items committed, for preferring them among equally good matches.
    pub(crate) history: CompletionHistory,
}

impl Global for CompletionPreferences {}

/// An editor's completion list and the requests behind it.
#[derive(Default)]
pub(crate) struct EditorCompletion {
    /// The open list.
    pub(crate) open: Option<OpenList>,
    /// The list asked for and not yet given; dropping it cancels the request.
    pub(crate) pending: Option<PendingList>,
    /// The items committed whose edits the language service still has to give. They outlive the list, which closes as soon as an item commits.
    pub(crate) commits: AwaitedCommits,
    /// Whether the editor had the keyboard when it was drawn last. This outlives the list too.
    had_keyboard: bool,
}

impl EditorCompletion {
    /// Returns whether a list is open, for the key context of the list's commands.
    pub(crate) const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns whether an item was committed whose edits the language service still has to give.
    pub(crate) const fn is_commit_waiting(&self) -> bool {
        !self.commits.is_empty()
    }
}

/// An open completion list, and where its word starts.
pub(crate) struct OpenList {
    /// The list.
    shown: ShownCompletionList,
    /// Where the word being completed starts.
    word: WordStart,
    /// What the list was made for.
    origin: ListOrigin,
}

/// A list asked for and not yet given.
pub(crate) struct PendingList {
    /// Where the word at the caret started when the list was asked for.
    word: WordStart,
    /// The text that the list was asked for.
    asked: TextSnapshot,
    /// How the list was asked for.
    opening: CompletionOpening,
    /// Waits for the answer; dropping it cancels the request.
    _task: Task<()>,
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
                let decision = self.completion.open.as_ref().ok_or_else(|| NO_LIST.to_owned())?.shown.session().decide(CompletionKey::Enter);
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
                open.shown.run(action, arguments, context)?;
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
        self.completion.open.as_mut().ok_or_else(|| NO_LIST.to_owned())?.shown.run(action, arguments, context)?;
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
        // In the row for folded lines Enter changes nothing, so it works in a text too that nobody can type in (COMPARE-055).
        if action == EditorAction::Edit(EditAction::NewLine)
            && let Some(line) = self.model().filter(|model| model.selection().is_empty()).map(EditorModel::caret_line)
            && self.open_folded_lines(line, context)
        {
            return Ok(());
        }
        if action.changes_text() {
            // Before the list does anything, so that an agent that is refused does not disturb what the user is doing.
            self.check_access(context)?;
        }
        let awaited_before = self.completion.commits.newest();
        let had_parameters = self.parameter_info.is_wanted();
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
                    let has_committed = self.completion.commits.newest() != awaited_before;
                    self.after_typing(character, previous, has_committed, context);
                }
            }
            EditorAction::Caret(CaretAction::Move(CaretTarget::Left | CaretTarget::Right)) => self.follow_word(context),
            EditorAction::Edit(EditAction::DeleteBackward | EditAction::DeleteForward) => {
                self.follow_word(context);
                self.after_deleting(context);
            }
            EditorAction::View(_) | EditorAction::Outlining(_) => {}
            EditorAction::Caret(_) | EditorAction::Edit(_) => self.close_completion(context),
        }
        if matches!(action, EditorAction::Caret(CaretAction::Move(CaretTarget::Up | CaretTarget::Down))) {
            self.close_parameter_info(context);
        }
        self.follow_parameter_info(context);
        if let Some(character) = typed {
            self.ask_after_typing(character, had_parameters, context);
        }
        if let Some(noted) = formats {
            self.format_after(noted, context);
        }
        Ok(())
    }

    /// Lets the open list decide what the character about to be typed does: filter it, commit its selected item first
    /// (COMPLETION-066), or close it. A character that cannot be part of a name drops a list still on its way.
    fn before_typing(&mut self, character: char, context: &mut Context<'_, Self>) {
        let decision = self.completion.open.as_ref().map(|open| open.shown.session().decide(CompletionKey::Character(character)));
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
    /// name or starts one, after `previous`, the character before it (COMPLETION-001, COMPLETION-002). When the character `has_committed` an item whose
    /// edits are awaited, a list that depends on the item is asked for after them (COMPLETION-185).
    fn after_typing(&mut self, character: char, previous: Option<char>, has_committed: bool, context: &mut Context<'_, Self>) {
        if self.completion.open.is_some() || self.completion.pending.is_some() {
            self.follow_word(context);
            return;
        }
        if self.list_waits_for_commit(character, has_committed) {
            return;
        }
        if opens_after_typing(character, previous)
            && let Err(message) = self.ask_for_completion(CompletionTrigger::Typed(character), CompletionOpening::Typed, context)
        {
            tracing::debug!(%message, "no completion list was asked for");
        }
    }

    /// Asks for a list after a character was deleted, when the user wants that, none is open or on its way, no item is awaited, and the caret is beside or in
    /// a word (COMPLETION-012).
    fn after_deleting(&mut self, context: &mut Context<'_, Self>) {
        if self.completion.open.is_some() || self.completion.pending.is_some() || !self.completion.commits.is_empty() {
            return;
        }
        let is_at_word = self.model().is_some_and(|model| {
            let selection = model.selection();
            selection.is_empty() && opens_after_deleting(&model.snapshot(), selection.head, context)
        });
        if is_at_word && let Err(message) = self.ask_for_completion(CompletionTrigger::Invoked, CompletionOpening::Typed, context) {
            tracing::debug!(%message, "no completion list was asked for after deleting");
        }
    }

    /// Asks the language service for the list at the caret, dropping the list open or asked for before.
    ///
    /// # Errors
    ///
    /// Returns why no list can be asked for: the file is not open, something is selected or the words at the carets differ, or no language service gives
    /// completions for it.
    pub(crate) fn ask_for_completion(&mut self, trigger: CompletionTrigger, opening: CompletionOpening, context: &mut Context<'_, Self>) -> Result<(), String> {
        // Nobody can type into the earlier text of a comparison (COMPARE-048).
        if self.compared_side().is_some() {
            self.embedding.check_writable(self.file_path())?;
        }
        let model = self.model().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let snapshot = model.snapshot();
        let caret = model.selection().head;
        let word = WordStart { offset: word_start_before(&snapshot, caret), version: snapshot.version() };
        if !model.selections().is_single() && CompletedWords::at_carets(model, word).is_none() {
            self.close_completion(context);
            return Err("With several carets, a completion list needs the same word at each of them.".to_owned());
        }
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
        self.completion.pending = Some(PendingList { word, asked: snapshot, opening, _task: task });
        Ok(())
    }

    /// Opens the list the language service gave, after moving it to the current text, filtered by the word as it is
    /// now (AGENTS.md rule 25); or, for Complete Word, commits the one item that matches the word (COMPLETION-010).
    fn take_completion_list(&mut self, answer: Result<Option<CompletionList>, LanguageServiceError>, context: &mut Context<'_, Self>) {
        let Some(pending) = self.completion.pending.take() else { return };
        let list = match answered_completion_list(answer, pending.opening) {
            Ok(Some(list)) => list,
            Ok(None) => return,
            Err(message) => {
                report(context, message);
                return;
            }
        };
        let Some((word, words)) = self.current_words_of_list(&list) else {
            tracing::debug!("a completion list was dropped: its span does not fit the text, or the caret left its word, or the words at the carets differ");
            return;
        };
        let Some(model) = self.model() else { return };
        let filter_text = model.snapshot().text_in(words.main.clone()).ok().map_or_else(String::new, Cow::into_owned);
        let origin = ListOrigin { text: pending.asked, span: list.span.clone() };
        let Some(session) = open_completion_session(list, &filter_text, pending.opening, context) else { return };
        if pending.opening == CompletionOpening::CompleteWord
            && let Some(item) = session.sole_match().cloned()
        {
            if let Err(message) = self.commit_item(&item, words, origin, None, context) {
                report(context, message);
            }
            return;
        }
        self.completion.open = Some(OpenList { shown: ShownCompletionList::new(session), word, origin });
        self.close_information(context);
        self.refresh_description(context);
        context.notify();
    }

    /// Returns where the word of `list` starts and the words at the carets now, or `None` when the list's span is not a range of the text at its version, or a
    /// caret is no longer in its word.
    fn current_words_of_list(&self, list: &CompletionList) -> Option<(WordStart, CompletedWords)> {
        let model = self.model()?;
        if list.span.start > list.span.end {
            return None;
        }
        let snapshot = model.snapshot();
        let start = model.map_offset(list.span.start, list.version, Bias::Left).ok()?;
        let end = model.map_offset(list.span.end, list.version, Bias::Left).ok()?;
        snapshot.text_in(start..end.max(start)).ok()?;
        let word = WordStart { offset: start, version: snapshot.version() };
        Some((word, CompletedWords::at_carets(model, word)?))
    }

    /// Returns the range of the word at the main caret that started at `word`, as the text is now, or `None` when it is not the word at every caret any more.
    fn word_range(&self, word: WordStart) -> Option<Range<ByteOffset>> {
        Some(CompletedWords::at_carets(self.model()?, word)?.main)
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
        open.shown.set_filter_text(&filter_text, context);
        self.refresh_description(context);
        context.notify();
    }

    /// Commits the selected item over the word, then types `character` when one was typed to commit it.
    ///
    /// # Errors
    ///
    /// Returns why nothing was committed: no list is open, nothing is selected, the caret left the word, or the document is closed to the agent that wants
    /// this.
    pub(crate) fn commit_selected(&mut self, character: Option<char>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.completion.open.as_ref().ok_or_else(|| NO_LIST.to_owned())?;
        let item = open.shown.session().selected_item().cloned().ok_or_else(|| "No item of the completion list is selected.".to_owned())?;
        let words = self.model().and_then(|model| CompletedWords::at_carets(model, open.word));
        let words = words.ok_or_else(|| "The caret is no longer in the word being completed.".to_owned())?;
        let origin = open.origin.clone();
        self.commit_item(&item, words, origin, character, context)
    }

    /// Has the selected item described once the selection has stayed on it, by the language service's view of the document.
    fn refresh_description(&mut self, context: &Context<'_, Self>) {
        if let Some(open) = self.completion.open.as_mut() {
            open.shown.describe_selected(
                |this: &mut Self| this.completion.open.as_mut().map(|described| &mut described.shown),
                |this, id, _| this.language_document().map(|document| document.describe_completion(id)),
                context,
            );
        }
    }

    /// Closes the list, dropping the requests for a list and a description, which cancels them.
    pub(crate) fn close_completion(&mut self, context: &mut Context<'_, Self>) {
        let commits = mem::take(&mut self.completion.commits);
        let was_open = self.completion.is_open();
        self.completion = EditorCompletion { commits, had_keyboard: self.completion.had_keyboard, ..EditorCompletion::default() };
        if was_open {
            context.notify();
        }
    }

    /// Closes the list and the box about parameters when the editor has lost the keyboard since it was drawn last (PARAMINFO-003). While a menu or another
    /// popup is open in window, neither the list nor the box about a symbol is open or on its way, so that none of them lies above it (COMPLETION-070,
    /// SYMINFO-002). This runs before they are drawn. A list in an editor that never had the keyboard, such as one that an agent asked for, stays. An editor
    /// that gets the keyboard gives up the rename that a person has open in another one (RENAME-035), unless it shows the code in the preview of that rename
    /// (RENAME-038).
    pub(crate) fn make_way_for_menus(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let has_keyboard = self.focus_handle.is_focused(window);
        let was_in_use = mem::replace(&mut self.completion.had_keyboard, has_keyboard);
        let has_lost_keyboard = was_in_use && !has_keyboard;
        if has_keyboard && !was_in_use && !self.embedding.is_after_change() {
            give_up_rename_elsewhere(context);
        }
        let is_menu_open = window.focused(context).is_some_and(|focus| PopupFocus::is_popup(&focus, context));
        if has_lost_keyboard || is_menu_open {
            self.close_completion(context);
            self.close_parameter_info(context);
        }
        if is_menu_open {
            self.close_information(context);
        }
    }

    /// Returns what automation shows of the completion list (AGENTS.md rule 61), `null` while none is open.
    pub(crate) fn completion_state(&self) -> Value {
        let Some(open) = self.completion.open.as_ref() else { return Value::Null };
        open.shown.state(self.word_range(open.word).map(|range| range.start.get()..range.end.get()))
    }

    /// Returns the open list with the range of the word that it completes.
    pub(crate) fn open_completion_list(&self) -> Option<(&ShownCompletionList, Range<ByteOffset>)> {
        let open = self.completion.open.as_ref()?;
        Some((&open.shown, self.word_range(open.word)?))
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
pub(crate) fn with_history<Answer>(app: &App, action: impl FnOnce(&CompletionHistory) -> Answer) -> Answer {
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

/// Returns the name automation shows for `mode`.
pub(crate) const fn mode_name(mode: CompletionMode) -> &'static str {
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
