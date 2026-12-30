//! The [`NextStatementService`] type: showing where a paused program is (DEBUGRUN-040 to DEBUGRUN-047).

use std::{
    fs,
    path::{Path, PathBuf},
    ptr,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Subscription, Task};
use rustide_commands::{Command, CommandOrigin};
use rustide_debug_adapter::DebuggedThreadId;
use rustide_editor::TextMarks;
use rustide_platform::{can_be_file_in_shared_folder, can_be_local_file};
use rustide_text::{Bias, ByteOffset, TextVersion};
use rustide_theme::ThemeColor;
use rustide_user_interface::{
    CommandDispatcher, DebugService, DocumentWell, FileAccess, HIGHLIGHT_STATEMENTS, MarkWords, RegistrationError, Setting, SettingsRegistry, SolutionService,
    StateRegistry, StatusMessage, TextMarkKind, TextSurfaceHandle, open_at_place,
};
use rustide_workspace::PausedFrames;
use serde_json::{Map, Value, json};

use crate::{
    debug_commands::SHOW_NEXT_STATEMENT,
    loaded_modules::{LoadedModules, SourceState},
    next_statement::{NextStatement, frame_file},
    other_calls::OtherCalls,
    source_comparison::SourceComparison,
};

/// Why the file of a statement is not opened when the path that the debugger tells is not that of an ordinary file on this computer (DEBUGRUN-081).
const NO_ORDINARY_FILE: &str = "the path that the debugger gives is not that of an ordinary file on this computer";

/// Whether the time of the last step stands behind the next statement (DEBUGRUN-042, OPTDEBUG-001).
pub(crate) const SHOW_ELAPSED_TIME: Setting<bool> = Setting {
    name: "debug.show-elapsed-time",
    default: true,
    description: "Whether the editor shows, behind the statement at which the debugged program has paused, how long the last step took at most. The time counts from the step or Continue until the debugger tells of the pause.",
};

/// The tooltip of the arrow. It promises nothing that the debugger cannot do: the arrow cannot be moved to another statement (DEBUGRUN-034, DEBUGRUN-047).
const ARROW_TOOLTIP: &str = "This statement runs next when the program goes on.";

/// The tooltip of the arrow when the statement is of another program or thread than the one shown before (DEBUGRUN-167).
const ELSEWHERE_TOOLTIP: &str = "This statement runs next when the program goes on. It is in another program or thread than the one shown before.";

/// The mark of the statement that a paused program runs next: a yellow fill behind it, black text over it, and a yellow arrow in the margin beside its
/// line (DEBUGRUN-040). It lies over the marks of a search, so that the black text always stands on the yellow fill.
pub(crate) static NEXT_STATEMENT: TextMarkKind = TextMarkKind {
    id: "debug.next-statement",
    order: 30,
    fill: |colors| colors.next_statement_fill,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.next_statement_text),
    margin_icon: Some("next-statement"),
    line_bar: None,
};

/// The mark of the same statement while statements are not highlighted: the arrow alone (OPTDEBUG-026). It has the identifier of [`NEXT_STATEMENT`], so that
/// a text has one of the two.
static NEXT_STATEMENT_WITHOUT_FILL: TextMarkKind = TextMarkKind {
    id: NEXT_STATEMENT.id,
    order: NEXT_STATEMENT.order,
    fill: |_| ThemeColor::TRANSPARENT,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: NEXT_STATEMENT.margin_icon,
    line_bar: None,
};

/// The mark of the same statement when it is of another program or thread than the one shown before: a light brown fill, and a blue mark at the arrow
/// (DEBUGRUN-167). It has the identifier of [`NEXT_STATEMENT`] too.
pub(crate) static NEXT_STATEMENT_ELSEWHERE: TextMarkKind = TextMarkKind {
    id: NEXT_STATEMENT.id,
    order: NEXT_STATEMENT.order,
    fill: |colors| colors.next_statement_elsewhere_fill,
    border: None,
    scroll_bar: None,
    text: NEXT_STATEMENT.text,
    margin_icon: Some("next-statement-elsewhere"),
    line_bar: None,
};

/// The mark of a statement elsewhere while statements are not highlighted: its arrow alone (OPTDEBUG-026, DEBUGRUN-167).
static NEXT_STATEMENT_ELSEWHERE_WITHOUT_FILL: TextMarkKind = TextMarkKind {
    id: NEXT_STATEMENT.id,
    order: NEXT_STATEMENT.order,
    fill: |_| ThemeColor::TRANSPARENT,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: NEXT_STATEMENT_ELSEWHERE.margin_icon,
    line_bar: None,
};

/// Shows the statement that a paused program runs next: it brings the statement's document to the front with the caret at the statement, marks the
/// statement there and the calls that led to it in every open document, and takes the marks away when the program runs on or the session ends. It follows the
/// debugging session and the open documents, and asks the debugger nothing.
pub(crate) struct NextStatementService {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The debugging session.
    debug: Entity<DebugService>,
    /// What the program has loaded, which tells whether a source file is the one that it was built from.
    modules: Entity<LoadedModules>,
    /// The kind of mark that the statement gets, by the option as it is now and by where the program has paused.
    kind: &'static TextMarkKind,
    /// The pause that was shown last in this session.
    last_pause: Option<PauseOrigin>,
    /// What is shown of the pause that the program is in, once the debugger has told where it is or why it does not.
    shown: Option<ShownPause>,
    /// The subscriptions to the session, to the open documents and to the settings.
    _subscriptions: Vec<Subscription>,
}

impl NextStatementService {
    /// Creates the service that shows the next statement in `documents`, with the one that follows what the program loads.
    fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let modules = LoadedModules::follow_session(context);
        let subscriptions = vec![
            context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context)),
            context.observe(documents, |this, _, observer_context| this.mark(observer_context)),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                this.follow_highlighting(observer_context);
                this.tell_words(observer_context);
            }),
        ];
        Self { documents: documents.clone(), debug, modules, kind: kind_of_mark(false, context), last_pause: None, shown: None, _subscriptions: subscriptions }
    }

    /// Gives the marked statement the mark that the option asks for now, also while the program is paused (OPTDEBUG-026).
    fn follow_highlighting(&mut self, context: &mut Context<'_, Self>) {
        let kind = kind_of_mark(self.is_elsewhere(), context);
        if ptr::eq(kind, self.kind) {
            return;
        }
        self.kind = kind;
        if let Some(marked) = self.shown.as_ref().and_then(|shown| shown.marked.as_ref()) {
            marked.surface.set_marks(kind, Some(marked.marks.clone()), context);
        }
    }

    /// Takes what the session tells: shows the next statement of a new pause once the debugger has listed the frames or refused to, and takes the mark
    /// away when the program runs on or the session ends (DEBUGRUN-040, DEBUGRUN-043).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let Some((number, frames)) = self.debug.read(context).paused_frames() else {
            self.forget(context);
            if self.debug.read(context).programs().is_empty() {
                self.last_pause = None;
            }
            return;
        };
        // What the session tells again of a pause that is shown must not bring its document to the front once more. When the frames are asked for only now,
        // because no thread of the pause was known before, what is shown is no more than the reason (DEBUGRUN-056).
        if self.shown.as_ref().is_some_and(|shown| shown.number == number) && *frames != PausedFrames::Unknown {
            self.tell_note(context);
            return;
        }
        let told = statement_of(frames).map(|statement| (statement, newest_file(frames), OtherCalls::of(frames)));
        self.forget(context);
        if let Some((statement, file, other_calls)) = told {
            self.note_pause(number, context);
            self.show(number, statement, file, other_calls, context);
        }
    }

    /// Takes note of which program and thread the pause `number` is of, which decides the look of the statement (DEBUGRUN-167).
    fn note_pause(&mut self, number: u64, context: &App) {
        let Some((program, thread)) = self.debug.read(context).paused_thread() else { return };
        let is_elsewhere = match &self.last_pause {
            // The calls of a pause can be told twice.
            Some(last) if last.number == number => last.is_elsewhere,
            Some(last) => last.program != program || matches!((last.thread, thread), (Some(before), Some(now)) if before != now),
            None => false,
        };
        self.last_pause = Some(PauseOrigin { number, program, thread, is_elsewhere });
        self.kind = kind_of_mark(is_elsewhere, context);
    }

    /// Returns whether the pause that was shown last is of another program or thread than the one before it.
    fn is_elsewhere(&self) -> bool {
        self.last_pause.as_ref().is_some_and(|last| last.is_elsewhere)
    }

    /// Takes the marks away and forgets the pause that they belonged to. The status bar stops saying why nothing was marked (DEBUGRUN-043, DEBUGRUN-044).
    fn forget(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = self.shown.take() else { return };
        if let Some(marked) = &shown.marked {
            marked.surface.set_marks(self.kind, None, context);
        }
        if let Some(reason) = shown.reason() {
            StatusMessage::take_back(context, reason);
        }
        shown.other_calls.unmark(context);
    }

    /// Shows `statement` of the pause `number`: brings its document to the front with the caret where the statement begins and marks it there, or says
    /// in the status bar why nothing is marked (DEBUGRUN-040, DEBUGRUN-044). The `file` is the source of the newest frame, if it has one. The `other_calls` of
    /// the pause are marked in the documents that are open.
    fn show(&mut self, number: u64, statement: Result<NextStatement, String>, file: Option<PathBuf>, other_calls: OtherCalls, context: &mut Context<'_, Self>) {
        let origin = self.debug.read(context).pauses_for();
        let looking = statement.as_ref().ok().map(|told| self.look_at_file(told, origin, context));
        let (opening, obstacle) = match looking {
            Some(Ok(task)) => (Some(task), None),
            Some(Err(obstacle)) => (None, Some(obstacle)),
            None => (None, None),
        };
        let elapsed_milliseconds = self.debug.read(context).elapsed_time().map(in_milliseconds);
        // Nothing is marked before the file was compared, because a mark at a wrong statement must not even flash up.
        let source = if opening.is_some() { SourceCheck::Comparing } else { SourceCheck::Matching };
        let shown = ShownPause { number, statement, file, elapsed_milliseconds, source, looked_at: None, marked: None, obstacle, other_calls, opening };
        if let Some(reason) = shown.reason() {
            StatusMessage::set_about_frame(context, reason.to_owned(), shown.file.as_deref());
        }
        self.shown = Some(shown);
        self.mark(context);
    }

    /// Brings the next statement into view for whoever runs the command (DEBUGRUN-046): where its mark is now, or, when it has none, where the debugger told
    /// it, in its file, which is opened by the rules of [`Self::look_at_file`]. An agent is refused a file that it may not use, also an open one, and one of
    /// which nobody has found out yet where its path leads. What only the disk tells of the file comes after this has returned, in the status bar and in the
    /// state.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, why there is no statement to show or its file is not opened.
    pub(crate) fn show_statement(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.shown.as_ref().ok_or_else(|| "The debugger has not told yet where the program has paused.".to_owned())?;
        let file = shown.file.clone();
        if let Some(path) = &file {
            // An agent is refused in the same words whether the file is open or not, and before it is told why nothing can be shown.
            self.debug.read(context).check_frame_file(path, &FileAccess::now(context))?;
        }
        self.show_told_statement(context).map_err(|reason| CommandDispatcher::reason_about_frame(context, reason, file.as_deref()))
    }

    /// Does what [`Self::show_statement`] does, for somebody who may be told where the statement is.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, why there is no statement to show or its file is not opened.
    fn show_told_statement(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(shown) = &self.shown else { return Ok(()) };
        let statement = shown.statement.clone()?;
        if let Some(marked) = shown.marked.clone().filter(|marked| marked.surface.is_open()) {
            let now = marked.surface.map_offset(marked.start, marked.version, Bias::Right, context);
            open_at_place(&self.documents, statement.path(), None, context)?;
            if let Some(start) = now {
                marked.surface.select_range(start..start, context);
            }
            return Ok(());
        }
        let opening = self.look_at_file(&statement, CommandDispatcher::origin(context), context)?;
        if let Some(waiting) = &mut self.shown {
            drop(waiting.opening.replace(opening));
        }
        Ok(())
    }

    /// Finds out whether the file of `statement` may be opened for `origin` ([`look_up_file`]), and returns the task that opens it then. The file that is
    /// opened is then compared with the one that the program was built from (OPTDEBUG-025).
    ///
    /// # Errors
    ///
    /// Returns why the file is not opened, as a sentence for the user, when the name tells it.
    fn look_at_file(&self, statement: &NextStatement, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<Task<()>, String> {
        let looking = look_up_file(statement.path(), origin, &self.documents, context).map_err(|cause| not_opened(statement, &cause))?;
        let told = statement.clone();
        Ok(context.spawn(async move |service, task_context| {
            let found = looking.await;
            let opening = service.update(task_context, |this, update_context| {
                let start = told.start();
                let opened = found.and_then(|()| {
                    CommandDispatcher::run_for(update_context, origin, |app| open_at_place(&this.documents, told.path(), Some(start..start), app))
                });
                if let Err(refusal) = opened {
                    this.tell_obstacle(not_opened(&told, &refusal), update_context);
                    this.take_source_check(SourceCheck::Matching, update_context);
                    return None;
                }
                this.check_source(told.path(), update_context)
            });
            let Ok(comparison) = opening else {
                tracing::debug!("the file of the next statement was found after Rustide had let go of the debugging session");
                return;
            };
            let Some(comparison) = comparison else { return };
            let is_changed = task_context.background_executor().spawn(async move { comparison.is_changed() }).await;
            let compared = service.update(task_context, |this, update_context| {
                this.modules.update(update_context, |modules, _| modules.keep(told.path().to_path_buf(), is_changed));
                this.take_source_check(if is_changed { SourceCheck::Changed } else { SourceCheck::Matching }, update_context);
            });
            if compared.is_err() {
                tracing::debug!("the file of the next statement was compared after Rustide had let go of the debugging session");
            }
        }))
    }

    /// Takes what is known already of whether the source file at `path` is the one that the program was built from, or returns the comparison that tells it,
    /// which belongs on a background thread (OPTDEBUG-025).
    fn check_source(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Option<SourceComparison> {
        let check = match self.modules.read(context).state_of(path, context) {
            SourceState::Matching => SourceCheck::Matching,
            SourceState::Changed => SourceCheck::Changed,
            SourceState::Unknown(comparison) => return Some(comparison),
        };
        self.take_source_check(check, context);
        None
    }

    /// Keeps `check` for the pause that is shown, and marks the statement if it can be marked now.
    fn take_source_check(&mut self, check: SourceCheck, context: &mut Context<'_, Self>) {
        if let Some(shown) = &mut self.shown {
            shown.source = check;
        }
        self.mark(context);
    }

    /// Keeps `obstacle` as why the statement of the pause has no mark, and says so in the status bar.
    fn tell_obstacle(&mut self, obstacle: String, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        StatusMessage::set_about_frame(context, obstacle.clone(), shown.file.as_deref());
        shown.obstacle = Some(obstacle);
    }

    /// Marks the other calls of the pause in the open documents, and gives the mark to the statement's document, if it is open and was not asked yet. A
    /// document that is still being read gets the mark once it has loaded, and one that was closed gets it when it is opened again; so this runs whenever the
    /// open documents change. The mark is set on the text that the document has then, and moves with it from there on (DEBUGRUN-044). A file that was changed
    /// after the program was built gets none, and none has one before that is known (OPTDEBUG-025).
    ///
    /// While a program is paused this runs with every change of an open document, typing included, so until there is something to mark it only looks
    /// the document up by its path.
    fn mark(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        shown.other_calls.mark(&self.documents, context);
        let Ok(statement) = &shown.statement else { return };
        let Some(entry) = self.documents.read(context).find(statement.path()) else {
            shown.looked_at = None;
            // The document may have become that of another file, which has no statement to mark (FILECMD-049).
            if let Some(left) = shown.marked.take() {
                left.surface.set_marks(self.kind, None, context);
            }
            return;
        };
        let view = entry.view().entity_id();
        if shown.looked_at == Some(view) || shown.source == SourceCheck::Comparing || entry.is_loading(context) {
            return;
        }
        // A document that is closed to whoever acts right now is asked again with the next change.
        let Ok(surface) = entry.text_surface(context) else { return };
        shown.looked_at = Some(view);
        if shown.source == SourceCheck::Changed {
            let name = statement.file_name();
            self.tell_obstacle(format!("The next statement is in {name}, which was changed after the program was built, so it is not marked."), context);
            return;
        }
        match marks_in(surface, statement, context) {
            Ok(marked) => {
                marked.surface.set_marks(self.kind, Some(marked.marks.clone()), context);
                shown.marked = Some(marked);
                if let Some(earlier) = shown.obstacle.take() {
                    StatusMessage::take_back(context, &earlier);
                }
                self.tell_words(context);
                self.tell_note(context);
            }
            Err(reason) => self.tell_obstacle(reason, context),
        }
    }

    /// Gives the mark the note that the pause has now, such as the one that tells the exception (DEBUGRUN-060).
    fn tell_note(&self, context: &mut Context<'_, Self>) {
        let Some(marked) = self.shown.as_ref().and_then(|shown| shown.marked.as_ref()) else { return };
        let note = self.debug.read(context).pause_note().cloned();
        marked.surface.set_mark_note(&NEXT_STATEMENT, note, context);
    }

    /// Gives the mark its words: the tooltip of the arrow, and the time of the last step when there is one and the setting says so (DEBUGRUN-042,
    /// DEBUGRUN-047).
    fn tell_words(&self, context: &mut Context<'_, Self>) {
        let Some(shown) = &self.shown else { return };
        let Some(marked) = &shown.marked else { return };
        let told_time = shown.elapsed_milliseconds.filter(|_| SettingsRegistry::get(context, &SHOW_ELAPSED_TIME));
        let after_line = told_time.map(|milliseconds| format!("\u{2264} {milliseconds}ms elapsed").into());
        let tooltip = if self.is_elsewhere() { ELSEWHERE_TOOLTIP } else { ARROW_TOOLTIP };
        marked.surface.set_mark_words(&NEXT_STATEMENT, Some(MarkWords { after_line, icon_tooltip: Some(tooltip.into()), bar_tooltip: None }), context);
    }

    /// Returns the state `debug.next-statement` for whoever reads it now (DEBUGRUN-045). An agent that is not told of the newest frame gets at most the time of
    /// the last step (DEBUGRUN-117).
    fn state(&self, app: &App) -> Value {
        let mut state = Map::new();
        let debug = self.debug.read(app);
        let pause = debug.paused_frames().map(|(number, _)| number);
        // What is shown of the pause before says nothing of one whose frames are not listed yet.
        let Some(shown) = self.shown.as_ref().filter(|shown| Some(shown.number) == pause) else { return Value::Object(state) };
        let access = FileAccess::now(app);
        if shown.file.as_ref().is_none_or(|file| debug.check_frame_file(file, &access).is_ok()) {
            if let Ok(statement) = &shown.statement {
                state.extend(statement.to_json());
                state.insert("isMarked".to_owned(), json!(shown.marked.is_some()));
                state.extend(self.is_elsewhere().then(|| ("isElsewhere".to_owned(), json!(true))));
            }
            state.extend(shown.reason().map(|reason| ("reason".to_owned(), json!(reason))));
        }
        state.extend(shown.elapsed_milliseconds.map(|milliseconds| ("elapsedMilliseconds".to_owned(), json!(milliseconds))));
        Value::Object(state)
    }
}

/// The mark of a statement in a document.
#[derive(Debug, Clone)]
struct MarkedStatement {
    /// The text that has the mark.
    surface: TextSurfaceHandle,
    /// Where the statement began when it was marked.
    start: ByteOffset,
    /// The version of the text for which that holds.
    version: TextVersion,
    /// The mark, for that version of the text.
    marks: TextMarks,
}

/// Whether the statement's file is the one that the program was built from (OPTDEBUG-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceCheck {
    /// It is not known yet.
    Comparing,
    /// It is, or nothing says that it is not.
    Matching,
    /// It was changed since then.
    Changed,
}

/// Which program and thread a pause is of (DEBUGRUN-167).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PauseOrigin {
    /// The number of the pause.
    number: u64,
    /// The number of the start of its program.
    program: u64,
    /// The thread that is paused, if the debugger has named one.
    thread: Option<DebuggedThreadId>,
    /// Whether the pause shown before it was of another program or thread.
    is_elsewhere: bool,
}

/// What is shown of one pause of the program.
struct ShownPause {
    /// The number of the pause, which tells it from the one before.
    number: u64,
    /// The next statement, or why the debugger told none.
    statement: Result<NextStatement, String>,
    /// The source of the newest frame, also when the debugger told no line in it; `None` for external code and without a frame.
    file: Option<PathBuf>,
    /// How many milliseconds the step or the Continue before the pause took at most; `None` when none came before it (DEBUGRUN-042).
    elapsed_milliseconds: Option<u64>,
    /// Whether the statement's file is the one that the program was built from.
    source: SourceCheck,
    /// The view of the statement's document that was asked for its text, so that each opening of the document is asked once.
    looked_at: Option<EntityId>,
    /// The mark, while the document that shows it is open.
    marked: Option<MarkedStatement>,
    /// Why the statement has no mark, though the debugger told where it is; `None` while it has one, and when it has none only because the user has
    /// closed its document.
    obstacle: Option<String>,
    /// The calls that led to the statement.
    other_calls: OtherCalls,
    /// Looks at the statement's file, opens and compares it, until that is done; it is given up with the pause.
    opening: Option<Task<()>>,
}

impl ShownPause {
    /// Returns why nothing is marked, if something keeps the statement from being marked.
    fn reason(&self) -> Option<&str> {
        match &self.statement {
            Ok(_) => self.obstacle.as_deref(),
            Err(reason) => Some(reason),
        }
    }
}

/// Returns the kind of mark that the next statement gets by the option as it is now (OPTDEBUG-026), and by whether it is of another program or thread than the
/// one shown before (DEBUGRUN-167).
fn kind_of_mark(is_elsewhere: bool, app: &App) -> &'static TextMarkKind {
    match (SettingsRegistry::get(app, &HIGHLIGHT_STATEMENTS), is_elsewhere) {
        (true, false) => &NEXT_STATEMENT,
        (false, false) => &NEXT_STATEMENT_WITHOUT_FILL,
        (true, true) => &NEXT_STATEMENT_ELSEWHERE,
        (false, true) => &NEXT_STATEMENT_ELSEWHERE_WITHOUT_FILL,
    }
}

/// Returns the next statement that `frames` of a paused thread tell, or why they tell none; `None` while the debugger has not answered.
fn statement_of(frames: &PausedFrames) -> Option<Result<NextStatement, String>> {
    match frames {
        PausedFrames::Unknown => None,
        PausedFrames::Listed { frames, .. } => {
            let no_frame = || Err("The debugger listed no call of the paused thread, so the next statement is not known.".to_owned());
            Some(frames.first().map_or_else(no_frame, NextStatement::of_frame))
        }
        PausedFrames::Refused { reason } => Some(Err(reason.clone())),
    }
}

/// Returns the source of the newest of `frames`, if there is one and it has a source.
fn newest_file(frames: &PausedFrames) -> Option<PathBuf> {
    match frames {
        PausedFrames::Listed { frames: listed, .. } => listed.first().and_then(frame_file),
        PausedFrames::Unknown | PausedFrames::Refused { .. } => None,
    }
}

/// Returns `elapsed` in whole milliseconds, rounded up, and at least one, since the time is told as what the step took at most (DEBUGRUN-042).
fn in_milliseconds(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_nanos().div_ceil(1_000_000)).unwrap_or(u64::MAX).max(1)
}

/// Returns the sentence that says that the file of `statement` is not opened because of `cause`.
fn not_opened(statement: &NextStatement, cause: &str) -> String {
    format!("The next statement is in {}, which cannot be opened: {}.", statement.file_name(), cause.trim_end_matches('.'))
}

/// Finds out whether the file at `path`, which the debugger told, may be opened for `origin` (DEBUGRUN-081), and returns the task that tells it. The path is a
/// word of another program: its name decides first, and for a name that no ordinary file on this computer can have neither the disk nor the network is asked.
/// What is there is looked up on a background thread (AGENTS.md rule 24). A file in the folder of an open solution that lies on another computer counts as one
/// on this computer, also by its name alone. An agent gets no file that is closed to it (MCPOPTIONS-055), unless one of the `documents` shows it.
///
/// # Errors
///
/// Returns why the file is not opened, when the name tells it. The task does so when the disk does.
pub(crate) fn look_up_file(path: &Path, origin: CommandOrigin, documents: &Entity<DocumentWell>, app: &App) -> Result<Task<Result<(), String>>, String> {
    if !can_be_local_file(path) && !is_in_shared_solution(path, app) {
        return Err(NO_ORDINARY_FILE.to_owned());
    }
    let access = FileAccess::of(app, origin);
    // What is open already is no secret from agents (MCPOPTIONS-059).
    let is_open = documents.read(app).find(path).is_some();
    if !is_open {
        access.check(path, None)?;
    }
    let looked_up = path.to_path_buf();
    Ok(app.background_executor().spawn(async move {
        check_is_file(&looked_up)?;
        if is_open { Ok(()) } else { access.check_on_disk(&looked_up) }
    }))
}

/// Returns whether `path` is by its name that of a file in the folder of the open solution, and that folder is on another computer (DEBUGRUN-081).
fn is_in_shared_solution(path: &Path, app: &App) -> bool {
    let solution = SolutionService::main(app);
    let session = solution.as_ref().and_then(|open| open.read(app).session());
    session.is_some_and(|open| can_be_file_in_shared_folder(path, open.solution().folder()))
}

/// Checks that nothing but a file is at `path`, which can be the path of one. When nothing is there or nobody can say what, the document that is opened says
/// why it cannot be read. This reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns that it is no file, such as a folder.
fn check_is_file(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => Err(NO_ORDINARY_FILE.to_owned()),
        Ok(_) | Err(_) => Ok(()),
    }
}

/// Returns where `statement` is marked in the text of a document, which is `surface` if the document shows one, with the mark for it.
///
/// # Errors
///
/// Returns why the document cannot have the mark, as a sentence for the user: it shows no text, or its text has no such line.
fn marks_in(surface: Option<TextSurfaceHandle>, statement: &NextStatement, app: &App) -> Result<MarkedStatement, String> {
    let name = statement.file_name();
    let text = surface.as_ref().and_then(|shown| shown.text_snapshot(app));
    let (Some(surface), Some(text)) = (surface, text) else {
        return Err(format!("The next statement is in {name}, which is not open as text."));
    };
    let Some(range) = statement.range_in(&text) else {
        return Err(format!("The next statement is in line {} of {name}, which has no such line.", statement.start().line));
    };
    let (start, version) = (range.start, text.version());
    let marks = TextMarks::new(Arc::from([range]), version);
    marks
        .map(|made| MarkedStatement { surface, start, version, marks: made })
        .map_err(|error| format!("The next statement in {name} cannot be marked: {error}."))
}

/// Adds what shows the next statement of a paused program and the calls that led to it in `documents`, with the state `debug.next-statement`, the setting for
/// the time of the last step and the command Show Next Statement (DEBUGRUN-040, DEBUGRUN-041, DEBUGRUN-042, DEBUGRUN-045, DEBUGRUN-046). The statement is
/// marked only in a file that is the one that the program was built from, if the option says so, and the user is warned of a program without symbols
/// (OPTDEBUG-022, OPTDEBUG-025). Returns the service, by which the statement can be shown again.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the state, the setting or the command is registered already.
pub(crate) fn register_next_statement(app: &mut App, documents: &Entity<DocumentWell>) -> Result<Entity<NextStatementService>, RegistrationError> {
    SettingsRegistry::register(app, &SHOW_ELAPSED_TIME).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(|context| NextStatementService::new(documents, context));
    let (shown_by_command, registered) = (service.clone(), service.clone());
    CommandDispatcher::register(
        app,
        Command::new(SHOW_NEXT_STATEMENT, "Show Next Statement").with_shortcut("Alt+Num *").with_icon("show-next-statement"),
        Some(Rc::new(move |_, handler_app| shown_by_command.update(handler_app, NextStatementService::show_statement))),
    )?;
    StateRegistry::register(
        app,
        "debug.next-statement",
        "The statement that the paused program runs next. While the program is paused and the debugger has told the place: the path of the file, the line, the column when the debugger told it, and the line and the column of the end when it told them, all counted from one as the debugger counts, the columns in UTF-16 code units; and whether an open document shows the mark; isElsewhere is there and true when the program or the thread is another one than at the pause shown before. After a step or Continue also elapsedMilliseconds: how long it took at most until the program had paused, in whole milliseconds, rounded up. While the program is paused and nothing can be marked: the reason. No fields while no program is paused, and until the debugger has told where the program is. An AI agent gets at most elapsedMilliseconds while the place lies outside the folders that it may use.",
        Rc::new(move |reader_app| service.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    Ok(registered)
}

#[cfg(test)]
#[path = "../tests/unit/next_statement_service.rs"]
mod tests;
