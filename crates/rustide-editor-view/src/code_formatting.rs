//! Formatting code (specs/editor/formatting.md): Format Document and Format Selection, and the formatting while typing and after a paste. Sort Usings and
//! Remove and Sort Usings (specs/editor/sort-usings.md) go the same way, with a request of their own.
//!
//! The language works out the edits. Nothing here waits for it (AGENTS.md rule 24): each request runs in a task that the editor keeps, and dropping the task
//! cancels the request. A command's answer is used for the text it was made for only; an answer for something typed or pasted is moved along with changes in
//! other lines, and dropped when one of its own lines has changed (FORMAT-023).

use std::{future::Future, iter, ops::Range, pin::Pin, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Task};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_editor::{EditorError, EditorModel, Indentation, PreparedChange, TextToChange};
use rustide_language::{
    FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, ImportsAction, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports,
};
use rustide_text::{Bias, ByteOffset, LineIndex, TextEdit, TextSnapshot, TextVersion};
use rustide_user_interface::{AgentConnections, CommandDispatcher, FileAccess, SolutionService, StatusMessage, drop_in_background};

use crate::{
    EditorView,
    agent_operations::AgentOperations,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{EditAction, EditorAction, KEY_CONTEXT, target_editor},
    formatting_operations::{FormattingOperations, FormattingStatus},
};

/// The edits that a language works out, which arrive later: those that format code, or those for the imports with what they do.
type PendingEdits = Pin<Box<dyn Future<Output = Result<(FormattedCode, Option<ImportsReport>), LanguageServiceError>> + Send>>;

/// What is said before the reason why code could not be formatted.
const CODE_NOT_FORMATTED: &str = "The code could not be formatted";

/// What the step is called that formats what was typed or pasted (FORMAT-013).
const AUTOMATIC_STEP: &str = "Automatic Formatting";

/// A command that formats code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormattingCommand {
    /// Format Document.
    Document,
    /// Format Selection.
    Selection,
    /// Sort Usings.
    SortUsings,
    /// Remove and Sort Usings.
    RemoveAndSortUsings,
}

impl FormattingCommand {
    /// Every command.
    const ALL: [Self; 4] = [Self::Document, Self::Selection, Self::SortUsings, Self::RemoveAndSortUsings];

    /// Returns the command's identifier, its label, which its step has too, and its shortcut (FORMAT-001, USINGS-001).
    const fn description(self) -> (CommandId, &'static str, Option<&'static str>) {
        match self {
            Self::Document => (CommandId::new("edit.format-document"), "Format Document", Some("Ctrl+E, D")),
            Self::Selection => (CommandId::new("edit.format-selection"), "Format Selection", Some("Ctrl+E, F")),
            Self::SortUsings => (CommandId::new("edit.sort-usings"), "Sort Usings", None),
            Self::RemoveAndSortUsings => (CommandId::new("edit.remove-and-sort-usings"), "Remove and Sort Usings", Some("Ctrl+R, Ctrl+G")),
        }
    }

    /// Returns what the status bar says while the command waits for the language (FORMAT-016, USINGS-032).
    const fn waiting_message(self) -> &'static str {
        match self {
            Self::Document | Self::Selection => "Formatting...",
            Self::SortUsings => "Sorting using directives...",
            Self::RemoveAndSortUsings => "Removing and sorting using directives...",
        }
    }

    /// Returns what the command could not do, for the message with the reason.
    const fn failure(self) -> &'static str {
        match self {
            Self::Document | Self::Selection => CODE_NOT_FORMATTED,
            Self::SortUsings | Self::RemoveAndSortUsings => "The using directives could not be changed",
        }
    }

    /// Returns what the command does with the imports, or `None` when it formats code.
    const fn imports_action(self) -> Option<ImportsAction> {
        match self {
            Self::Document | Self::Selection => None,
            Self::SortUsings => Some(ImportsAction::Sort),
            Self::RemoveAndSortUsings => Some(ImportsAction::RemoveAndSort),
        }
    }

    /// Returns what the command is about in `model`: everything, or for Format Selection what is selected in the main selection, and with nothing selected the
    /// line of the caret without its line break (FORMAT-004).
    fn scope(self, model: &EditorModel) -> FormattingScope {
        let selection = model.selection();
        if self != Self::Selection {
            return FormattingScope::Document;
        }
        if !selection.is_empty() {
            return FormattingScope::Range(selection.range());
        }
        let snapshot = model.snapshot();
        let line = snapshot.line_of(selection.head);
        let start = snapshot.line_start(line).unwrap_or(selection.head);
        FormattingScope::Range(start..snapshot.line_end(line).unwrap_or(selection.head))
    }

    /// Asks the language of `view` for the edits of the command, and returns the text they are for with the request.
    ///
    /// # Errors
    ///
    /// Returns why nothing was asked: the file is not open, or the language cannot do it.
    fn ask(self, view: &mut EditorView) -> Result<(TextSnapshot, PendingEdits), String> {
        let model = view.model_mut()?;
        let (snapshot, scope, style) = (model.snapshot(), self.scope(model), style_of(model));
        if let Some(action) = self.imports_action() {
            let unable = format!("Rustide cannot sort the using directives of {}.", view.file_path().display());
            if !view.organizes_imports() {
                return Err(unable);
            }
            let request = view.language_document().ok_or(unable)?.organize_imports(&snapshot, action);
            return Ok((snapshot, Box::pin(async move { request.await.map(|OrganizedImports { code, report }| (code, Some(report))) })));
        }
        let unable = format!("Rustide cannot format the code of {}.", view.file_path().display());
        if !view.has_formatter() {
            return Err(unable);
        }
        let request = view.language_document().ok_or(unable)?.format(&snapshot, scope, style);
        Ok((snapshot, Box::pin(async move { request.await.map(|code| (code, None)) })))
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
    /// What the status bar says meanwhile.
    message: &'static str,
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

/// Registers the commands that format code and those that sort using directives, and the state of their last runs (FORMAT-001, FORMAT-017, USINGS-001,
/// USINGS-034).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_code_formatting(app: &mut App) -> Result<(), CommandError> {
    for command in FormattingCommand::ALL {
        let (id, label, shortcut) = command.description();
        let described = Command::new(id, label).with_parameters(PATH_PARAMETERS);
        let registered = match shortcut {
            Some(shortcut) => described.with_shortcut(shortcut).with_shortcut_context(KEY_CONTEXT),
            None => described,
        };
        CommandDispatcher::set_enablement(
            app,
            id,
            Rc::new(move |enabled_app| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).can_run_formatting(command, enabled_app))),
        );
        let start = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
            let editor = target_editor(arguments.get("path"), run_app)?;
            run_app.update_entity(&editor, |view, context| view.start_formatting(command, context))
        });
        CommandDispatcher::register_starting(app, registered, start)?;
    }
    let registered = FormattingOperations::register(app).and_then(|()| AgentOperations::register(app));
    registered.map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

impl EditorView {
    /// Returns whether `command` can run: the document is open and may be changed, its language can do it, and for using directives its file belongs to a
    /// loaded project (FORMAT-012, USINGS-002). It also can when the document is closed to the agent that asks, so that the run is refused with that reason
    /// (MCPOPTIONS-059).
    fn can_run_formatting(&self, command: FormattingCommand, app: &App) -> bool {
        if FileAccess::now(app).check(self.file_path(), self.destination.as_ref()).is_err() {
            return true;
        }
        let is_able = match command.imports_action() {
            None => self.has_formatter(),
            Some(_) => self.organizes_imports() && self.is_in_loaded_project(app),
        };
        is_able && self.model().is_some() && self.check_access(app).is_ok()
    }

    /// Returns whether the file belongs to a project of the open solution. One that is not loaded has no files there.
    fn is_in_loaded_project(&self, app: &App) -> bool {
        let tree = SolutionService::main(app).and_then(|solution| solution.read(app).tree());
        tree.is_some_and(|tree| tree.project_of(self.file_path()).is_some())
    }

    /// Asks the language for the edits of `command`, and returns the number of the operation. It takes the place of every other request to format the document
    /// that is under way.
    ///
    /// # Errors
    ///
    /// Returns why nothing was asked: the document is closed to the agent that wants this, the file is not open, its language cannot do it, or its file is in
    /// no loaded project although the command needs one.
    fn start_formatting(&mut self, command: FormattingCommand, context: &mut Context<'_, Self>) -> Result<u64, String> {
        self.check_access(context)?;
        if command.imports_action().is_some() && self.organizes_imports() && !self.is_in_loaded_project(context) {
            return Err(format!("{} belongs to no loaded project.", self.file_path().display()));
        }
        let (snapshot, request) = command.ask(self)?;
        self.formatting.automatic = None;
        self.formatting.held = None;
        self.cancel_formatting_command(context);
        let operation = FormattingOperations::start(context);
        let message = command.waiting_message();
        StatusMessage::set(context, message);
        let version = snapshot.version();
        let task = Self::follow_formatting_request(request, snapshot, FormattingCause::Command(command, operation), context);
        self.formatting.command = Some(WaitingCommand { operation, message, version, _task: task });
        Ok(operation)
    }

    /// Cancels the command that waits for its answer, if one does (FORMAT-016).
    fn cancel_formatting_command(&mut self, app: &mut App) {
        if let Some(waiting) = self.formatting.command.take() {
            FormattingOperations::set_status(app, waiting.operation, FormattingStatus::Cancelled);
            StatusMessage::take_back(app, waiting.message);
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
        } else if matches!(action, EditorAction::Edit(EditAction::Paste | EditAction::PasteFromHistory)) {
            FormattingTrigger::Pasted
        } else if action == EditorAction::Edit(EditAction::NewLine) && model.is_between_braces() {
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
        let request = Box::pin(async move { request.await.map(|code| (code, None)) });
        self.formatting.automatic = Some(Self::follow_formatting_request(request, snapshot, cause, context));
    }

    /// Returns the task that waits for the answer to `request` about the text `asked`, works out in the background what it changes, and puts that into the text
    /// on behalf of whoever runs this. What changed beside the text meanwhile, such as a region that was collapsed, makes it work the change out again.
    fn follow_formatting_request(request: PendingEdits, asked: TextSnapshot, cause: FormattingCause, context: &Context<'_, Self>) -> Task<()> {
        let origin = CommandDispatcher::origin(context);
        let answered = context.background_spawn(request);
        context.spawn(async move |view, task_context| {
            let (answer, report) = match answered.await {
                Ok((code, report)) => (Ok(Arc::new(code)), report),
                Err(error) => (Err(error), None),
            };
            let mut answer = Some(answer);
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
                        view.update(origin_app, |this, view_context| this.finish_formatting(prepared, report.as_ref(), cause, origin, view_context))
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

    /// Does what `prepared` says for `cause`, on behalf of `origin`, and tells how that went, with `report` when it was about imports. Returns `false` when the
    /// document has changed meanwhile, so that the change has to be worked out again; nothing has happened then.
    fn finish_formatting(
        &mut self,
        prepared: Result<PreparedFormatting, String>,
        report: Option<&ImportsReport>,
        cause: FormattingCause,
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) -> bool {
        // Nobody is left who wanted it, or an input method is composing text, which a change of the text would end.
        let is_unwanted = AgentConnections::has_ended(context, origin) || (self.marked.is_some() && !matches!(cause, FormattingCause::Command(..)));
        let failure = match cause {
            FormattingCause::Command(command, _) => command.failure(),
            FormattingCause::Typing | FormattingCause::Paste => CODE_NOT_FORMATTED,
        };
        let finished = |changed_lines| match report {
            Some(report) => FormattingStatus::Organized(changed_lines, report.clone()),
            None => FormattingStatus::Finished(changed_lines),
        };
        let status = match prepared {
            Err(reason) => FormattingStatus::Failed(format!("{failure}: {reason}")),
            Ok(PreparedFormatting::InStyle) => finished(0),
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
                    Ok(()) => finished(changed_lines),
                    Err(reason) => FormattingStatus::Failed(format!("{failure}: {reason}")),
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
        let FormattingCause::Command(command, operation) = cause else {
            self.formatting.automatic = None;
            tracing::debug!(?status, ?cause, "code was formatted without being asked");
            return;
        };
        self.formatting.command = None;
        match &status {
            FormattingStatus::Finished(0) => StatusMessage::set(app, "Nothing had to be formatted."),
            FormattingStatus::Finished(1) => StatusMessage::set(app, "1 line was formatted."),
            FormattingStatus::Finished(count) => StatusMessage::set(app, format!("{count} lines were formatted.")),
            FormattingStatus::Organized(changed_lines, report) => StatusMessage::set(app, imports_message(*changed_lines, report)),
            FormattingStatus::Failed(message) => StatusMessage::set(app, message.clone()),
            FormattingStatus::Cancelled | FormattingStatus::Running => StatusMessage::take_back(app, command.waiting_message()),
        }
        FormattingOperations::set_status(app, operation, status);
    }
}

/// Returns what the status bar says when a command for using directives has changed `changed_lines` lines as `report` tells (USINGS-032).
fn imports_message(changed_lines: usize, report: &ImportsReport) -> String {
    let done = match (changed_lines, report.removed_count) {
        (0, 0) => "No using directive had to be changed.".to_owned(),
        (_, 0) => "The using directives were sorted.".to_owned(),
        (_, 1) => "1 using directive was removed.".to_owned(),
        (_, count) => format!("{count} using directives were removed."),
    };
    let reasons = report.left_undone.iter().map(|left_undone| match left_undone {
        ImportsLeftUndone::NoProject => " None was removed, because the project of the file is not loaded yet.",
        ImportsLeftUndone::MissingReferences => " None was removed, because the project lacks references. Restore its packages first.",
        ImportsLeftUndone::Errors => " Some were kept, because they have errors themselves.",
        ImportsLeftUndone::OtherProjects => " None was removed, because the projects or target frameworks of the file need different ones.",
        ImportsLeftUndone::PreprocessorDirectives => " Some were not sorted, because preprocessor directives stand between them.",
    });
    iter::once(done.as_str()).chain(reasons).collect()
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
