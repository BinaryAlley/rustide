//! The [`CurrentCallService`] type: showing the call of the current frame when that is not the newest one (DEBUGRUN-041, DEBUGRUN-112).

use std::{path::Path, sync::Arc};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Task};
use rustide_debug_adapter::CallFrame;
use rustide_editor::TextMarks;
use rustide_user_interface::{ChosenFrame, CommandDispatcher, DebugService, DocumentWell, StatusMessage, TextMarkKind, TextSurfaceHandle, open_at_place};
use rustide_workspace::PausedFrames;

use crate::{
    next_statement::{NextStatement, frame_file},
    next_statement_service::{NextStatementService, look_up_file},
};

/// The mark of the call: a gray-green fill behind it, black text over it, and a bent green arrow in the margin beside its line. It lies over the gray marks of
/// the other calls and under the next statement. It stays when statements are not highlighted (OPTDEBUG-026).
static CURRENT_CALL: TextMarkKind = TextMarkKind {
    id: "debug.current-call",
    order: 20,
    fill: |colors| colors.current_call_fill,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.current_call_text),
    margin_icon: Some("current-call"),
};

/// Shows the call of each frame that somebody makes the current one: it brings the document of the call to the front with the caret at the call, and marks it
/// there until another frame is chosen, the program runs on or the session ends. The newest frame has no call but the next statement, which the
/// [`NextStatementService`] shows.
pub(crate) struct CurrentCallService {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The debugging session, which has the current frame.
    debug: Entity<DebugService>,
    /// What shows the next statement.
    next_statement: Entity<NextStatementService>,
    /// The call that is shown.
    shown: Option<ShownCall>,
}

impl CurrentCallService {
    /// Takes the mark away when the pause of the call is over (DEBUGRUN-043).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let pause = self.debug.read(context).paused_frames().map(|(number, _)| number);
        if self.shown.as_ref().is_some_and(|shown| Some(shown.pause) != pause) {
            self.forget(context);
        }
    }

    /// Takes the mark away and forgets the call. The status bar stops saying why it was not shown.
    fn forget(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = self.shown.take() else { return };
        if let Some(marked) = &shown.marked {
            marked.set_marks(&CURRENT_CALL, None, context);
        }
        if let Some(obstacle) = &shown.obstacle {
            StatusMessage::take_back(context, obstacle);
        }
    }

    /// Shows the source of the frame that `chosen` names, for whoever chose it.
    fn show(&mut self, chosen: ChosenFrame, context: &mut Context<'_, Self>) {
        self.forget(context);
        // The program can have run on since the choice.
        let Some((pause, PausedFrames::Listed { frames, .. })) = self.debug.read(context).paused_frames() else { return };
        let Some(frame) = frames.get(chosen.index) else { return };
        let (file, call) = (frame_file(frame), Call::of_frame(frame));
        if chosen.index == 0 {
            let showing = CommandDispatcher::run_for(context, chosen.chosen_for, |app| self.next_statement.update(app, NextStatementService::show_statement));
            if let Err(refusal) = showing {
                StatusMessage::set_about_frame(context, refusal, file.as_deref());
            }
            return;
        }
        let call = match call {
            Ok(call) => call,
            Err(refusal) => {
                StatusMessage::set_about_frame(context, refusal, file.as_deref());
                return;
            }
        };
        self.shown = Some(ShownCall { pause, call: call.clone(), looked_at: None, marked: None, obstacle: None, opening: None });
        match self.open(call, chosen, context) {
            Ok(opening) => {
                if let Some(shown) = &mut self.shown {
                    shown.opening = Some(opening);
                }
            }
            Err(refusal) => self.tell_obstacle(refusal, context),
        }
    }

    /// Returns the task that opens the file of `call` with the caret at the call, for whoever chose it, by the same rules as that of the next statement
    /// (DEBUGRUN-081). It is given up when another frame is chosen or the pause ends.
    ///
    /// # Errors
    ///
    /// Returns why the file is not opened, when its name tells that.
    fn open(&self, call: Call, chosen: ChosenFrame, context: &mut Context<'_, Self>) -> Result<Task<()>, String> {
        let looking = look_up_file(call.path(), chosen.chosen_for, &self.documents, context).map_err(|cause| call.not_opened(&cause))?;
        Ok(context.spawn(async move |service, task_context| {
            let found = looking.await;
            let opening = service.update(task_context, |this, update_context| {
                let start = call.0.start();
                let opened = found.and_then(|()| {
                    CommandDispatcher::run_for(update_context, chosen.chosen_for, |app| open_at_place(&this.documents, call.path(), Some(start..start), app))
                });
                match opened {
                    Ok(()) => this.mark(update_context),
                    Err(cause) => this.tell_obstacle(call.not_opened(&cause), update_context),
                }
            });
            if opening.is_err() {
                tracing::debug!("the file of a call was found after Rustide had let go of the debugging session");
            }
        }))
    }

    /// Keeps `obstacle` as why the call is not shown or not marked, and says so in the status bar.
    fn tell_obstacle(&mut self, obstacle: String, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        StatusMessage::set_about_frame(context, obstacle.clone(), Some(shown.call.path()));
        shown.obstacle = Some(obstacle);
    }

    /// Gives the mark to the document of the call, if it is open and was not asked yet: also to one that is closed and opened again. While a program is paused
    /// this runs with every change of an open document, so until there is something to mark it only looks the document up by its path.
    fn mark(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = &mut self.shown else { return };
        let Some(entry) = self.documents.read(context).find(shown.call.path()) else {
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
        match shown.call.marks_in(surface.as_ref(), context) {
            Ok(marks) => {
                if let Some(marked) = surface {
                    marked.set_marks(&CURRENT_CALL, Some(marks), context);
                    shown.marked = Some(marked);
                }
                if let Some(earlier) = shown.obstacle.take() {
                    StatusMessage::take_back(context, &earlier);
                }
            }
            Err(obstacle) => self.tell_obstacle(obstacle, context),
        }
    }
}

/// The call that is shown.
struct ShownCall {
    /// The number of the pause that it belongs to.
    pause: u64,
    /// The call.
    call: Call,
    /// The view of its document that was asked for its text, so that each opening of the document is asked once.
    looked_at: Option<EntityId>,
    /// The text that has the mark, while its document is open.
    marked: Option<TextSurfaceHandle>,
    /// Why the call is not shown or not marked.
    obstacle: Option<String>,
    /// Looks at the file and opens it, until that is done.
    opening: Option<Task<()>>,
}

/// The statement with the call that a frame waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call(NextStatement);

impl Call {
    /// Returns the call of `frame`.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, that the debugger did not tell where it is.
    fn of_frame(frame: &CallFrame) -> Result<Self, String> {
        NextStatement::of_frame(frame).map(Self).map_err(|_| "The debugger did not tell where the call of this frame is.".to_owned())
    }

    /// Returns the path of its file.
    fn path(&self) -> &Path {
        self.0.path()
    }

    /// Returns the sentence that says that its file is not opened because of `cause`.
    fn not_opened(&self, cause: &str) -> String {
        format!("The call is in {}, which cannot be opened: {}.", self.0.file_name(), cause.trim_end_matches('.'))
    }

    /// Returns the mark of the call in the text of a document, which is `surface` if the document shows one.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, why the document cannot have it.
    fn marks_in(&self, surface: Option<&TextSurfaceHandle>, app: &App) -> Result<TextMarks, String> {
        let name = self.0.file_name();
        let text = surface.and_then(|shown| shown.text_snapshot(app)).ok_or_else(|| format!("The call is in {name}, which is not open as text."))?;
        let no_such_line = || format!("The call is in line {} of {name}, which has no such line.", self.0.start().line);
        let range = self.0.range_in(&text).ok_or_else(no_such_line)?;
        TextMarks::new(Arc::from([range]), text.version()).map_err(|error| format!("The call in {name} cannot be marked: {error}."))
    }
}

/// Lets the call of each frame that is made the current one show in `documents`, and the next statement with `next_statement` when it is the newest frame.
pub(crate) fn follow_current_frame(app: &mut App, documents: &Entity<DocumentWell>, next_statement: Entity<NextStatementService>) {
    let debug = DebugService::global(app);
    let service = app.new(|_| CurrentCallService { documents: documents.clone(), debug: debug.clone(), next_statement, shown: None });
    let (choosing, following) = (service.clone(), service.clone());
    app.subscribe(&debug, move |_, chosen: &ChosenFrame, chosen_app| choosing.update(chosen_app, |this, context| this.show(*chosen, context))).detach();
    app.observe(&debug, move |_, observer_app| following.update(observer_app, CurrentCallService::follow_session)).detach();
    app.observe(documents, move |_, observer_app| service.update(observer_app, CurrentCallService::mark)).detach();
}

#[cfg(test)]
#[path = "../tests/unit/current_call_service.rs"]
mod tests;
