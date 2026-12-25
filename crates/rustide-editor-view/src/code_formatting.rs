//! Formatting code (specs/editor/formatting.md): Format Document and Format Selection, and the formatting while typing and after a paste.
//!
//! The language works out the edits. Nothing here waits for it (AGENTS.md rule 24): each request runs in a task that the editor keeps, and dropping the task
//! cancels the request. A command's answer is used for the text it was made for only; an answer for something typed or pasted is moved along with changes in
//! other lines, and dropped when one of its own lines has changed (FORMAT-023).

use std::{ops::Range, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Task};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_editor::{EditorError, EditorModel, Indentation, PreparedChange, TextToChange};
use rustide_language::{FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, LanguageServiceError, PendingFormatting};
use rustide_text::{Bias, ByteOffset, LineIndex, TextEdit, TextSnapshot, TextVersion};
use rustide_user_interface::{AgentConnections, CommandDispatcher, StatusMessage, drop_in_background};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{EditAction, EditorAction, KEY_CONTEXT, target_editor},
    formatting_operations::{FormattingOperations, FormattingStatus},
};

/// What the status bar says while a command waits for the language (FORMAT-016).
const WAITING_MESSAGE: &str = "Formatting...";

/// What the step is called that formats what was typed or pasted (FORMAT-013).
const AUTOMATIC_STEP: &str = "Automatic Formatting";

/// A command that formats code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormattingCommand {
    /// Format Document.
    Document,
    /// Format Selection.
    Selection,
}

impl FormattingCommand {
    /// Returns the command's identifier, its label, which its step has too, and its shortcut (FORMAT-001).
    const fn description(self) -> (CommandId, &'static str, &'static str) {
        match self {
            Self::Document => (CommandId::new("edit.format-document"), "Format Document", "Ctrl+E, D"),
            Self::Selection => (CommandId::new("edit.format-selection"), "Format Selection", "Ctrl+E, F"),
        }
    }

    /// Returns what the command formats in `model`: everything, or what is selected in the main selection, and with nothing selected the line of the caret
    /// without its line break (FORMAT-004).
    fn scope(self, model: &EditorModel) -> FormattingScope {
        match self {
            Self::Document => FormattingScope::Document,
            Self::Selection => {
                let selection = model.selection();
                if !selection.is_empty() {
                    return FormattingScope::Range(selection.range());
                }
                let snapshot = model.snapshot();
                let line = snapshot.line_of(selection.head);
                let start = snapshot.line_start(line).unwrap_or(selection.head);
                FormattingScope::Range(start..snapshot.line_end(line).unwrap_or(selection.head))
            }
        }
    }
}

/// What code is formatted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormattingCause {
    /// A command, as the operation with this number.
    Command(FormattingCommand, u64),
    /// Something that was typed.
    Typing,
    /// A paste.
    Paste,
}

/// The requests to format code that an editor has under way.
#[derive(Default)]
pub(crate) struct EditorFormatting {
    /// The one of a command.
    command: Option<WaitingCommand>,
    /// The one for what was typed or pasted last; dropping it cancels the request.
    automatic: Option<Task<()>>,
    /// A character that formats code, whose request waits for the edits of the completion that the character has committed.
    held: Option<HeldCharacter>,
}

/// A command that waits for its answer.
struct WaitingCommand {
    /// The number of its operation.
    operation: u64,
    /// The version of the text that it formats.
    version: TextVersion,
    /// Waits for the answer; dropping it cancels the request.
    _task: Task<()>,
}

/// A typed character that formats code.
#[derive(Debug, Clone, Copy)]
struct HeldCharacter {
    /// The character.
    character: char,
    /// The place behind it.
    end: ByteOffset,
    /// The version of the text that has the place.
    version: TextVersion,
}

/// What an editor action can format once it was done, noted before it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NotedTrigger {
    /// What the action does.
    trigger: FormattingTrigger,
    /// The version of the text before it.
    version: TextVersion,
}

/// What is to be done with an answer.
enum PreparedFormatting {
    /// Nothing, because its lines have changed since.
    Outdated,
    /// Nothing, because the code is in style.
    InStyle,
    /// The change is made. That many lines are not as they were then.
    Change(Box<PreparedChange>, usize),
}

/// Registers Format Document and Format Selection, and the state of their last runs (FORMAT-001, FORMAT-017).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_code_formatting(app: &mut App) -> Result<(), CommandError> {
    for command in [FormattingCommand::Document, FormattingCommand::Selection] {
        let (id, label, shortcut) = command.description();
        let registered = Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(KEY_CONTEXT).with_parameters(PATH_PARAMETERS);
        CommandDispatcher::set_enablement(
            app,
            id,
            Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).can_format(enabled_app))),
        );
        let start = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
            let editor = target_editor(arguments.get("path"), run_app)?;
            run_app.update_entity(&editor, |view, context| view.start_formatting(command, context))
        });
        CommandDispatcher::register_starting(app, registered, start)?;
    }
    FormattingOperations::register(app).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

impl EditorView {
    /// Returns whether the commands can format the document: it is open and may be changed, and its language has a formatter.
    fn can_format(&self, app: &App) -> bool {
        self.model().is_some() && self.has_formatter() && self.check_access(app).is_ok()
    }

    /// Asks the language for the edits of `command`, and returns the number of the operation. It takes the place of every other request to format the document
    /// that is under way.
    ///
    /// # Errors
    ///
    /// Returns why nothing was asked: the document is closed to the agent that wants this, the file is not open, or its language has no formatter.
    fn start_formatting(&mut self, command: FormattingCommand, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let model = self.model_to_change(context)?;
        let (snapshot, scope, style) = (model.snapshot(), command.scope(model), style_of(model));
        let no_formatter = format!("Rustide cannot format the code of {}.", self.file_path().display());
        if !self.has_formatter() {
            return Err(no_formatter);
        }
        let request = self.language_document().ok_or(no_formatter)?.format(&snapshot, scope, style);
        self.formatting.automatic = None;
        self.formatting.held = None;
        self.cancel_formatting_command(context);
        let operation = FormattingOperations::start(context);
        StatusMessage::set(context, WAITING_MESSAGE);
        let version = snapshot.version();
        let task = Self::follow_formatting_request(request, snapshot, FormattingCause::Command(command, operation), context);
        self.formatting.command = Some(WaitingCommand { operation, version, _task: task });
        Ok(operation)
    }

    /// Cancels the command that waits for its answer, if one does (FORMAT-016).
    fn cancel_formatting_command(&mut self, app: &mut App) {
        if let Some(waiting) = self.formatting.command.take() {
            FormattingOperations::set_status(app, waiting.operation, FormattingStatus::Cancelled);
            StatusMessage::take_back(app, WAITING_MESSAGE);
        }
    }

    /// Cancels the command that waits for its answer when the text has changed since it was asked.
    pub(crate) fn follow_formatting(&mut self, context: &mut Context<'_, Self>) {
        let version = self.model().map(EditorModel::version);
        if self.formatting.command.as_ref().is_some_and(|waiting| Some(waiting.version) != version) {
            self.cancel_formatting_command(context);
        }
    }

    /// Forgets every request to format the document, for one that is closed or has another text.
    pub(crate) fn stop_formatting(&mut self, app: &mut App) {
        self.cancel_formatting_command(app);
        self.formatting = EditorFormatting::default();
    }

    /// Notes what `action`, which types the character `typed` if it types a single one, can format once it was done, or returns `None` when it formats nothing
    /// (FORMAT-010, FORMAT-011, FORMAT-015).
    pub(crate) fn note_formatting_trigger(&self, action: EditorAction, typed: Option<char>) -> Option<NotedTrigger> {
        let model = self.model()?;
        let trigger = if let Some(character) = typed {
            FormattingTrigger::Typed(character)
        } else if action == EditorAction::Edit(EditAction::Paste) {
            FormattingTrigger::Pasted
        } else if action == EditorAction::Edit(EditAction::NewLine) && is_between_braces(model) {
            FormattingTrigger::NewLineBetweenBraces
        } else {
            return None;
        };
        (model.selections().is_single() && self.formats_after(trigger)).then(|| NotedTrigger { trigger, version: model.version() })
    }

    /// Asks the language to format what the action that `noted` tells about has done. A character that has committed an item of the completion list, whose
    /// edits the language still has to give, waits for them (FORMAT-015).
    pub(crate) fn format_after(&mut self, noted: NotedTrigger, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let end = model.selection().head;
        let (scope, cause) = match noted.trigger {
            FormattingTrigger::Typed(character) => {
                if model.snapshot().character_before(end) != Some(character) {
                    return;
                }
                if self.completion.is_commit_waiting() {
                    self.formatting.held = Some(HeldCharacter { character, end, version: model.version() });
                    return;
                }
                (FormattingScope::Typed { character, end }, FormattingCause::Typing)
            }
            FormattingTrigger::NewLineBetweenBraces => (FormattingScope::Typed { character: '\n', end }, FormattingCause::Typing),
            FormattingTrigger::Pasted => {
                let Some(pasted) = model.edits_since(noted.version).ok().and_then(|edits| place_of_new_text(&edits)) else { return };
                (FormattingScope::Pasted(pasted), FormattingCause::Paste)
            }
        };
        self.ask_to_format(scope, cause, context);
    }

    /// Forgets the character that waits for the edits of a completion.
    pub(crate) const fn forget_held_character(&mut self) {
        self.formatting.held = None;
    }

    /// Asks the language to format what belongs to the character that waited for the edits of completions, now that the last of these were made or will not
    /// come.
    pub(crate) fn format_after_commit(&mut self, context: &mut Context<'_, Self>) {
        if self.completion.is_commit_waiting() {
            return;
        }
        let Some(HeldCharacter { character, end, version }) = self.formatting.held.take() else { return };
        let Some(model) = self.model().filter(|model| model.selections().is_single()) else { return };
        let Ok(end_now) = model.map_offset(end, version, Bias::Left) else { return };
        if model.snapshot().character_before(end_now) == Some(character) {
            self.ask_to_format(FormattingScope::Typed { character, end: end_now }, FormattingCause::Typing, context);
        }
    }

    /// Asks the language to format `scope`, which was typed or pasted, in place of the request of this kind that is under way (FORMAT-023).
    fn ask_to_format(&mut self, scope: FormattingScope, cause: FormattingCause, context: &mut Context<'_, Self>) {
        let Some((snapshot, style)) = self.model().map(|model| (model.snapshot(), style_of(model))) else { return };
        let Some(request) = self.language_document().map(|document| document.format(&snapshot, scope, style)) else { return };
        self.formatting.held = None;
        self.formatting.automatic = Some(Self::follow_formatting_request(request, snapshot, cause, context));
    }

    /// Returns the task that waits for the answer to `request` about the text `asked`, works out in the background what it changes, and puts that into the text
    /// on behalf of whoever runs this. What changed beside the text meanwhile, such as a region that was collapsed, makes it work the change out again.
    fn follow_formatting_request(request: PendingFormatting, asked: TextSnapshot, cause: FormattingCause, context: &Context<'_, Self>) -> Task<()> {
        let origin = CommandDispatcher::origin(context);
        let answered = context.background_spawn(request);
        context.spawn(async move |view, task_context| {
            let mut answer = Some(answered.await.map(Arc::new));
            while let Some(current) = answer.take() {
                let prepared = match &current {
                    Ok(code) => {
                        let Ok(Some((document, changes))) = view.update(task_context, |this, _| this.text_to_format(code)) else { return };
                        let (code, asked) = (Arc::clone(code), asked.clone());
                        task_context.background_spawn(async move { prepare(document, &changes, &asked, &code, cause).map_err(|error| error.to_string()) }).await
                    }
                    Err(LanguageServiceError::Outdated) => Ok(PreparedFormatting::Outdated),
                    Err(error) => Err(error.to_string()),
                };
                let is_over = task_context.update(|app| {
                    CommandDispatcher::run_for(app, origin, |origin_app| {
                        view.update(origin_app, |this, view_context| this.finish_formatting(prepared, cause, origin, view_context))
                    })
                });
                if is_over.is_ok_and(|is_over| !is_over) {
                    answer = Some(current);
                }
            }
        })
    }

    /// Returns the text as it is now, with what changed in it since the text that `code` is for; `None` when there is none any more.
    fn text_to_format(&self, code: &FormattedCode) -> Option<(TextToChange, Vec<TextEdit>)> {
        let model = self.model()?;
        Some((model.text_to_change(), model.edits_since(code.version).ok()?))
    }

    /// Does what `prepared` says for `cause`, on behalf of `origin`, and tells how that went. Returns `false` when the document has changed meanwhile, so that
    /// the change has to be worked out again; nothing has happened then.
    fn finish_formatting(
        &mut self,
        prepared: Result<PreparedFormatting, String>,
        cause: FormattingCause,
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) -> bool {
        // Nobody is left who wanted it, or an input method is composing text, which a change of the text would end.
        let is_unwanted = AgentConnections::has_ended(context, origin) || (self.marked.is_some() && !matches!(cause, FormattingCause::Command(..)));
        let status = match prepared {
            Err(reason) => FormattingStatus::Failed(format!("The code could not be formatted: {reason}")),
            Ok(PreparedFormatting::InStyle) => FormattingStatus::Finished(0),
            Ok(PreparedFormatting::Change(change, _)) if is_unwanted => {
                drop_in_background(change, context);
                FormattingStatus::Cancelled
            }
            Ok(PreparedFormatting::Change(change, _)) if self.model().is_some_and(|model| !model.takes(&change)) => {
                drop_in_background(change, context);
                return false;
            }
            Ok(PreparedFormatting::Change(change, changed_lines)) => {
                let (name, is_asked_for) = match cause {
                    FormattingCause::Command(command, _) => (command.description().1, true),
                    FormattingCause::Typing | FormattingCause::Paste => (AUTOMATIC_STEP, false),
                };
                if is_asked_for {
                    // It waits no longer, so the change of the text that comes now does not cancel it.
                    self.formatting.command = None;
                }
                match self.put_formatting(*change, name, is_asked_for, context) {
                    Ok(()) => FormattingStatus::Finished(changed_lines),
                    Err(reason) => FormattingStatus::Failed(format!("The code could not be formatted: {reason}")),
                }
            }
            Ok(PreparedFormatting::Outdated) => FormattingStatus::Cancelled,
        };
        self.tell_formatting_end(status, cause, context);
        true
    }

    /// Records that the formatting for `cause` has come to its end with `status`. For a command the status bar says so; while somebody types nothing is said,
    /// and the log has the reason (FORMAT-016, FORMAT-022).
    fn tell_formatting_end(&mut self, status: FormattingStatus, cause: FormattingCause, app: &mut App) {
        let FormattingCause::Command(_, operation) = cause else {
            self.formatting.automatic = None;
            tracing::debug!(?status, ?cause, "code was formatted without being asked");
            return;
        };
        self.formatting.command = None;
        match &status {
            FormattingStatus::Finished(0) => StatusMessage::set(app, "Nothing had to be formatted."),
            FormattingStatus::Finished(1) => StatusMessage::set(app, "1 line was formatted."),
            FormattingStatus::Finished(count) => StatusMessage::set(app, format!("{count} lines were formatted.")),
            FormattingStatus::Failed(message) => StatusMessage::set(app, message.clone()),
            FormattingStatus::Cancelled | FormattingStatus::Running => StatusMessage::take_back(app, WAITING_MESSAGE),
        }
        FormattingOperations::set_status(app, operation, status);
    }
}

/// Works out what the edits of `code`, which are for the text `asked`, change in `document`, in which `changes` were made since.
///
/// # Errors
///
/// Returns [`EditorError::EditRejected`] when the edits do not fit the text.
fn prepare(
    document: TextToChange,
    changes: &[TextEdit],
    asked: &TextSnapshot,
    code: &FormattedCode,
    cause: FormattingCause,
) -> Result<PreparedFormatting, EditorError> {
    if code.version != asked.version() {
        return Ok(PreparedFormatting::Outdated);
    }
    // After a paste the caret goes to the indentation of its line also when no code changes (FORMAT-013).
    let places_caret = cause == FormattingCause::Paste && changes.is_empty();
    if code.edits.is_empty() && !places_caret {
        return Ok(PreparedFormatting::InStyle);
    }
    let Some(edits) = moved_edits(&code.edits, changes, asked) else { return Ok(PreparedFormatting::Outdated) };
    let change = document.change(edits)?;
    Ok(PreparedFormatting::Change(Box::new(change), changed_line_count(&code.edits, asked)))
}

/// Returns `edits` of the text `asked` as edits of the text that `changes` have made of it since, or `None` when one of these is in a line that the edits are
/// in (FORMAT-023). Both are in order.
fn moved_edits(edits: &[TextEdit], changes: &[TextEdit], asked: &TextSnapshot) -> Option<Vec<TextEdit>> {
    if changes.is_empty() {
        return Some(edits.to_vec());
    }
    let mut coming = changes.iter().peekable();
    let (mut added, mut removed) = (0_usize, 0_usize);
    let mut moved = Vec::with_capacity(edits.len());
    for edit in edits {
        let first = asked.line_start(asked.line_of(edit.range.start))?;
        let last = asked.line_end(asked.line_of(edit.range.end))?;
        while let Some(change) = coming.next_if(|change| change.range.end < first) {
            added = added.saturating_add(change.text.len());
            removed = removed.saturating_add(change.range.end.get().saturating_sub(change.range.start.get()));
        }
        if coming.peek().is_some_and(|change| change.range.start <= last) {
            return None;
        }
        let place = |offset: ByteOffset| ByteOffset::new(offset.get().saturating_add(added).saturating_sub(removed));
        moved.push(TextEdit::new(place(edit.range.start)..place(edit.range.end), edit.text.clone()));
    }
    Some(moved)
}

/// Returns how many lines of the text that `edits` make of `asked` are not as they were (FORMAT-017). The edits are in order.
fn changed_line_count(edits: &[TextEdit], asked: &TextSnapshot) -> usize {
    let mut count = 0_usize;
    let mut last_changed: Option<LineIndex> = None;
    for edit in edits {
        let Ok(old) = asked.text_in(edit.range.clone()) else { continue };
        // What an edit leaves as it was at its beginning, such as the line break before a new indentation, is no change.
        let common = |(before, after): &(char, char)| before == after;
        let same: usize = old.chars().zip(edit.text.chars()).take_while(common).map(|(character, _)| character.len_utf8()).sum();
        let new = edit.text.get(same..).unwrap_or_default();
        if new.is_empty() && old.len() == same {
            continue;
        }
        let first = asked.line_of(ByteOffset::new(edit.range.start.get().saturating_add(same)));
        if last_changed != Some(first) {
            count = count.saturating_add(1);
        }
        count = count.saturating_add(line_break_count(new));
        last_changed = Some(asked.line_of(edit.range.end));
    }
    count
}

/// Returns how many line breaks `text` has.
fn line_break_count(text: &str) -> usize {
    let returns = text.matches('\r').count();
    let feeds = text.matches('\n').count();
    returns.saturating_add(feeds).saturating_sub(text.matches("\r\n").count())
}

/// Returns where the new text of `edits`, which are in order, is after them: from the beginning of the first to the end of the last; `None` when they add no
/// text.
fn place_of_new_text(edits: &[TextEdit]) -> Option<Range<ByteOffset>> {
    let start = edits.first()?.range.start;
    let last = edits.last()?;
    let length = |edit: &TextEdit| edit.range.end.get().saturating_sub(edit.range.start.get());
    let added: usize = edits.iter().map(|edit| edit.text.len()).sum();
    let removed: usize = edits.iter().map(length).sum();
    let end = ByteOffset::new(last.range.end.get().saturating_add(added).saturating_sub(removed));
    (start < end).then_some(start..end)
}

/// Returns whether nothing is selected in `model` and the caret is between a `{` and a `}` in the same line, with at most spaces and tabs beside it.
fn is_between_braces(model: &EditorModel) -> bool {
    let selection = model.selection();
    let snapshot = model.snapshot();
    let is_blank = |character: &char| matches!(character, ' ' | '\t');
    selection.is_empty()
        && snapshot.chars_before(selection.head).find(|character| !is_blank(character)) == Some('{')
        && snapshot.chars_after(selection.head).find(|character| !is_blank(character)) == Some('}')
}

/// Returns how the editor writes the white space of the document of `model` (FORMAT-019).
fn style_of(model: &EditorModel) -> FormattingStyle {
    let settings = model.settings();
    FormattingStyle {
        indent_size: settings.indent_size,
        tab_size: settings.tab_size,
        uses_tabs: settings.indentation == Indentation::Tabs,
        line_ending: model.line_ending(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/code_formatting.rs"]
mod tests;
