//! The [`NextStatementService`] type: showing where a paused program is (DEBUGRUN-040, DEBUGRUN-041, DEBUGRUN-043, DEBUGRUN-044, DEBUGRUN-045).

use std::{fs, path::Path, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Subscription, Task};
use rustide_editor::TextMarks;
use rustide_platform::{can_be_file_in_shared_folder, can_be_local_file};
use rustide_user_interface::{
    CommandDispatcher, DebugService, DocumentWell, FileAccess, RegistrationError, SolutionService, StateRegistry, StatusMessage, TextMarkKind,
    TextSurfaceHandle, open_at_place,
};
use rustide_workspace::PausedFrames;
use serde_json::{Map, Value, json};

use crate::{next_statement::NextStatement, other_calls::OtherCalls};

/// Why the file of a statement is not opened when the path that the debugger tells is not that of an ordinary file on this computer (DEBUGRUN-081).
const NO_ORDINARY_FILE: &str = "the path that the debugger gives is not that of an ordinary file on this computer";

/// The mark of the statement that a paused program runs next: a yellow fill behind it, black text over it, and the arrow of Show Next Statement in the
/// margin beside its line (DEBUGRUN-040). It lies over the marks of a search, so that the black text always stands on the yellow fill.
static NEXT_STATEMENT: TextMarkKind = TextMarkKind {
    id: "debug.next-statement",
    order: 30,
    fill: |colors| colors.next_statement_fill,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.next_statement_text),
    margin_icon: Some("show-next-statement"),
};

/// Shows the statement that a paused program runs next: it brings the statement's document to the front with the caret at the statement, marks the
/// statement there and the calls that led to it in every open document, and takes the marks away when the program runs on or the session ends. It follows the
/// debugging session and the open documents, and asks the debugger nothing.
pub(crate) struct NextStatementService {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The debugging session.
    debug: Entity<DebugService>,
    /// What is shown of the pause that the program is in, once the debugger has told where it is or why it does not.
    shown: Option<ShownPause>,
    /// The subscriptions to the session and to the open documents.
    _subscriptions: Vec<Subscription>,
}

impl NextStatementService {
    /// Creates the service that shows the next statement in `documents`.
    fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let subscriptions = vec![
            context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context)),
            context.observe(documents, |this, _, observer_context| this.mark(observer_context)),
        ];
        Self { documents: documents.clone(), debug, shown: None, _subscriptions: subscriptions }
    }

    /// Takes what the session tells: shows the next statement of a new pause once the debugger has listed the frames or refused to, and takes the mark
    /// away when the program runs on or the session ends (DEBUGRUN-040, DEBUGRUN-043).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let Some((number, frames)) = self.debug.read(context).paused_frames() else {
            self.forget(context);
            return;
        };
        // What the session tells again of a pause that is shown must not bring its document to the front once more.
        if self.shown.as_ref().is_some_and(|shown| shown.number == number) {
            return;
        }
        let told = statement_of(frames).map(|statement| (statement, OtherCalls::of(frames)));
        self.forget(context);
        if let Some((statement, other_calls)) = told {
            self.show(number, statement, other_calls, context);
        }
    }

    /// Takes the marks away and forgets the pause that they belonged to. The status bar stops saying why nothing was marked (DEBUGRUN-043, DEBUGRUN-044).
    fn forget(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = self.shown.take() else { return };
        if let Some(surface) = &shown.marked {
            surface.set_marks(&NEXT_STATEMENT, None, context);
        }
        if let Some(reason) = shown.reason() {
            StatusMessage::take_back(context, reason);
        }
        shown.other_calls.unmark(context);
    }

    /// Shows `statement` of the pause `number`: brings its document to the front with the caret where the statement begins and marks it there, or says
    /// in the status bar why nothing is marked (DEBUGRUN-040, DEBUGRUN-044). The `other_calls` of the pause are marked in the documents that are open.
    fn show(&mut self, number: u64, statement: Result<NextStatement, String>, other_calls: OtherCalls, context: &mut Context<'_, Self>) {
        let looking = statement.as_ref().ok().map(|told| self.look_at_file(told, context));
        let (opening, obstacle) = match looking {
            Some(Ok(task)) => (Some(task), None),
            Some(Err(obstacle)) => (None, Some(obstacle)),
            None => (None, None),
        };
        let shown = ShownPause { number, statement, looked_at: None, marked: None, obstacle, other_calls, _opening: opening };
        if let Some(reason) = shown.reason() {
            StatusMessage::set(context, reason.to_owned());
        }
        self.shown = Some(shown);
        self.mark(context);
    }

    /// Finds out whether the file of `statement` may be opened, and returns the task that opens it then. The path is a word of another program: its name
    /// decides first, and for a name that no ordinary file on this computer can have neither the disk nor the network is asked. What is there is looked up on
    /// a background thread (AGENTS.md rule 24). A file in the folder of an open solution that lies on another computer counts as one on this computer, also by
    /// its name alone. An agent that is behind the pause gets no file that is closed to it (DEBUGRUN-081, MCPOPTIONS-055).
    ///
    /// # Errors
    ///
    /// Returns why the file is not opened, as a sentence for the user, when the name tells it.
    fn look_at_file(&self, statement: &NextStatement, context: &mut Context<'_, Self>) -> Result<Task<()>, String> {
        let path = statement.path();
        if !can_be_local_file(path) && !is_in_shared_solution(path, context) {
            return Err(not_opened(statement, NO_ORDINARY_FILE));
        }
        let origin = self.debug.read(context).pauses_for();
        let access = FileAccess::of(context, origin);
        // What is open already is no secret from agents (MCPOPTIONS-059).
        let is_open = self.documents.read(context).find(path).is_some();
        if !is_open {
            access.check(path, None).map_err(|refusal| not_opened(statement, &refusal))?;
        }
        let told = statement.clone();
        let looked_up = path.to_path_buf();
        let looking = context.background_executor().spawn(async move {
            check_is_file(&looked_up)?;
            if is_open { Ok(()) } else { access.check_on_disk(&looked_up) }
        });
        Ok(context.spawn(async move |service, task_context| {
            let found = looking.await;
            let opening = service.update(task_context, |this, update_context| {
                let start = told.start();
                let opened = found.and_then(|()| {
                    CommandDispatcher::run_for(update_context, origin, |app| open_at_place(&this.documents, told.path(), Some(start..start), app))
                });
                if let Err(refusal) = opened {
                    this.tell_obstacle(not_opened(&told, &refusal), update_context);
                }
                this.mark(update_context);
            });
            if opening.is_err() {
                tracing::debug!("the file of the next statement was found after Rustide had let go of the debugging session");
            }
        }))
    }

    /// Keeps `obstacle` as why the statement of the pause has no mark, and says so in the status bar.
    fn tell_obstacle(&mut self, obstacle: String, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        StatusMessage::set(context, obstacle.clone());
        shown.obstacle = Some(obstacle);
    }

    /// Marks the other calls of the pause in the open documents, and gives the mark to the statement's document, if it is open and was not asked yet. A
    /// document that is still being read gets the mark once it has loaded, and one that was closed gets it when it is opened again; so this runs whenever the
    /// open documents change. The mark is set on the text that the document has then, and moves with it from there on (DEBUGRUN-044).
    ///
    /// While a program is paused this runs with every change of an open document, typing included, so until there is something to mark it only looks
    /// the document up by its path.
    fn mark(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        shown.other_calls.mark(&self.documents, context);
        let Ok(statement) = &shown.statement else { return };
        let Some(entry) = self.documents.read(context).find(statement.path()) else {
            shown.looked_at = None;
            shown.marked = None;
            return;
        };
        let view = entry.view().entity_id();
        if shown.looked_at == Some(view) || entry.is_loading(context) {
            return;
        }
        // A document that is closed to whoever acts right now is asked again with the next change.
        let Ok(surface) = entry.text_surface(context) else { return };
        shown.looked_at = Some(view);
        match marks_in(surface, statement, context) {
            Ok((marked, marks)) => {
                marked.set_marks(&NEXT_STATEMENT, Some(marks), context);
                shown.marked = Some(marked);
                if let Some(earlier) = shown.obstacle.take() {
                    StatusMessage::take_back(context, &earlier);
                }
            }
            Err(reason) => self.tell_obstacle(reason, context),
        }
    }

    /// Returns the state `debug.next-statement` (DEBUGRUN-045).
    fn state(&self) -> Value {
        let mut state = Map::new();
        if let Some(shown) = &self.shown {
            if let Ok(statement) = &shown.statement {
                state.extend(statement.to_json());
                state.insert("isMarked".to_owned(), json!(shown.marked.is_some()));
            }
            state.extend(shown.reason().map(|reason| ("reason".to_owned(), json!(reason))));
        }
        Value::Object(state)
    }
}

/// What is shown of one pause of the program.
struct ShownPause {
    /// The number of the pause, which tells it from the one before.
    number: u64,
    /// The next statement, or why the debugger told none.
    statement: Result<NextStatement, String>,
    /// The view of the statement's document that was asked for its text, so that each opening of the document is asked once.
    looked_at: Option<EntityId>,
    /// The text that has the mark, while the document that shows it is open.
    marked: Option<TextSurfaceHandle>,
    /// Why the statement has no mark, though the debugger told where it is; `None` while it has one, and when it has none only because the user has
    /// closed its document.
    obstacle: Option<String>,
    /// The calls that led to the statement.
    other_calls: OtherCalls,
    /// Looks at the statement's file and opens it, until that is done; it is given up with the pause.
    _opening: Option<Task<()>>,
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

/// Returns the sentence that says that the file of `statement` is not opened because of `cause`.
fn not_opened(statement: &NextStatement, cause: &str) -> String {
    format!("The next statement is in {}, which cannot be opened: {}.", statement.file_name(), cause.trim_end_matches('.'))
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

/// Returns the text of a document, which is `surface` if the document shows one, with the mark of `statement` for it.
///
/// # Errors
///
/// Returns why the document cannot have the mark, as a sentence for the user: it shows no text, or its text has no such line.
fn marks_in(surface: Option<TextSurfaceHandle>, statement: &NextStatement, app: &App) -> Result<(TextSurfaceHandle, TextMarks), String> {
    let name = statement.file_name();
    let text = surface.as_ref().and_then(|shown| shown.text_snapshot(app));
    let (Some(surface), Some(text)) = (surface, text) else {
        return Err(format!("The next statement is in {name}, which is not open as text."));
    };
    let Some(range) = statement.range_in(&text) else {
        return Err(format!("The next statement is in line {} of {name}, which has no such line.", statement.start().line));
    };
    let marks = TextMarks::new(Arc::from([range]), text.version());
    marks.map(|made| (surface, made)).map_err(|error| format!("The next statement in {name} cannot be marked: {error}."))
}

/// Adds what shows the next statement of a paused program and the calls that led to it in `documents`, with the state `debug.next-statement` (DEBUGRUN-040,
/// DEBUGRUN-041, DEBUGRUN-045).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when the state is registered already.
pub(crate) fn register_next_statement(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    let service = app.new(|context| NextStatementService::new(documents, context));
    StateRegistry::register(
        app,
        "debug.next-statement",
        "The statement that the paused program runs next. While the program is paused and the debugger has told the place: the path of the file, the line, the column when the debugger told it, and the line and the column of the end when it told them, all counted from one as the debugger counts, the columns in UTF-16 code units; and whether an open document shows the mark. While the program is paused and nothing can be marked: the reason. No fields while no program is paused, and until the debugger has told where the program is.",
        Rc::new(move |reader_app| service.read(reader_app).state()),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

#[cfg(test)]
#[path = "../tests/unit/next_statement_service.rs"]
mod tests;
