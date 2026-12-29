//! The allocations of a session, as the commands and the state have them (MEMPROF-090 to MEMPROF-099, MEMPROF-141).

use std::sync::Arc;

use gpui::{App, AppContext as _, Context};
use rustide_heap_snapshot::{AllocationSubject, AnalysisProgress, HeapSnapshotError};
use rustide_user_interface::{BackgroundDrop, SessionTime, StatePart, drop_in_background};
use rustide_workspace::{AllocationStatus, AllocationStretch};
use serde_json::{Value, json};

use crate::{
    allocation_answer::AllocationRequest,
    allocation_question::{AllocationQuestion, AllocationView},
    background_work::BackgroundWork,
    memory_analysis::MemoryAnalysis,
    profiled_session::{ProfiledSession, sentence},
    session_graph::{NO_SESSION, refusal_state},
    shown_allocations::ShownAllocations,
};

/// Why a command about allocations does nothing before the first question.
const NOT_SHOWN: &str = "No allocations are shown. Choose a time first.";

/// Why nobody can say what was collected.
const NOT_BETWEEN_SNAPSHOTS: &str = "What was collected is known only between two snapshots.";

impl MemoryAnalysis {
    /// Checks that the allocations of the program can be recorded from now on.
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_record_allocations(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NO_SESSION)?.memory.check_can_record().map_err(|error| sentence(&error))
    }

    /// Records the allocations of the program from now on (MEMPROF-097).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn record_allocations(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session.as_mut().ok_or(NO_SESSION)?.memory.record_allocations().map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Checks that the allocations are being recorded.
    ///
    /// # Errors
    ///
    /// Returns that they are not.
    pub(crate) fn check_can_stop_recording(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NO_SESSION)?.memory.check_can_stop_recording().map_err(|error| sentence(&error))
    }

    /// Ends recording the allocations. What was recorded stays.
    ///
    /// # Errors
    ///
    /// Returns that they are not being recorded.
    pub(crate) fn stop_recording_allocations(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session.as_mut().ok_or(NO_SESSION)?.memory.stop_recording_allocations().map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Checks that allocations are shown.
    ///
    /// # Errors
    ///
    /// Returns that none are.
    pub(crate) fn check_shows_allocations(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NO_SESSION)?.allocations.as_ref().map(drop).ok_or_else(|| NOT_SHOWN.to_owned())
    }

    /// Asks which types were allocated in `stretch`, of what is recorded until now (MEMPROF-090). The answer is worked out in the background, and takes the
    /// place of the one before.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch.
    pub(crate) fn show_allocations(&mut self, stretch: AllocationStretch, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session.as_mut().ok_or(NO_SESSION)?;
        let times = session.memory.times_of(stretch).map_err(|error| sentence(&error))?;
        let share = session.memory.allocation_status().share(times.0, times.1, session.memory.session_time());
        let shown = ShownAllocations::new(stretch, times, share);
        let request = request_of(session, &shown, shown.question)?;
        if let Some(before) = session.allocations.replace(shown) {
            drop_in_background((before.selection, before.answer), context);
        }
        self.answer_allocations(request, context);
        Ok(())
    }

    /// Asks `question` about the same time (MEMPROF-099).
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown, or why there can be no answer.
    pub(crate) fn show_allocations_by(&mut self, question: AllocationQuestion, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session.as_mut().ok_or(NO_SESSION)?;
        let shown = session.allocations.as_ref().ok_or(NOT_SHOWN)?;
        if let Some(subject) = question.of {
            if !question.view.takes_subject() {
                return Err(format!("The view {} is always about everything.", question.view.name()));
            }
            shown.check_contains(subject)?;
        }
        let request = request_of(session, shown, question)?;
        self.answer_allocations(request, context);
        Ok(())
    }

    /// Takes the part `subject` out of the numbers, or puts it back (MEMPROF-092).
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown, or that there is no such part.
    pub(crate) fn toggle_allocation_part(&mut self, subject: AllocationSubject, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session.as_mut().ok_or(NO_SESSION)?;
        let shown = session.allocations.as_mut().ok_or(NOT_SHOWN)?;
        if !matches!(subject, AllocationSubject::Part(..)) {
            return Err("Only a part of the program can be taken out.".to_owned());
        }
        shown.check_contains(subject)?;
        shown.toggle(subject);
        let shown = session.allocations.as_ref().ok_or(NOT_SHOWN)?;
        let request = request_of(session, shown, shown.question);
        // What was collected cannot be asked again once the comparison is gone, but it does not depend on the parts either.
        if let Ok(request) = request {
            self.answer_allocations(request, context);
        }
        context.notify();
        Ok(())
    }

    /// Ends the question and the work on it.
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown.
    pub(crate) fn close_allocations(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_shows_allocations()?;
        self.release_allocations(context);
        context.notify();
        Ok(())
    }

    /// Lets go of the question and its answer, which can be large.
    pub(crate) fn release_allocations(&mut self, app: &mut App) {
        if let Some(shown) = self.session.as_mut().and_then(|session| session.allocations.take()) {
            drop_in_background((shown.selection, shown.answer), app);
        }
    }

    /// Works out the answer to `request` in the background and shows it. The work before is canceled.
    fn answer_allocations(&mut self, request: AllocationRequest, context: &mut Context<'_, Self>) {
        let Some(shown) = self.session.as_mut().and_then(|session| session.allocations.as_mut()) else { return };
        let progress = Arc::new(AnalysisProgress::default());
        shown.question = request.question;
        shown.progress = Arc::clone(&progress);
        if let Some(before) = shown.answer.take() {
            drop_in_background(before, context);
        }
        let (watched, executor) = (Arc::clone(&progress), context.background_executor().clone());
        let answering = context.background_spawn(async move { request.answer(&watched).map(|answer| BackgroundDrop::new(answer, executor)) });
        let task = context.spawn(async move |analysis, task_context| {
            let outcome = answering.await;
            if matches!(outcome, Err(HeapSnapshotError::Canceled)) {
                return;
            }
            let is_open = analysis.update(task_context, |this, answer_context| {
                let Some(answered) = this.session.as_mut().and_then(|session| session.allocations.as_mut()) else { return };
                match outcome.map(|mut answer| answer.take()) {
                    Ok(Some((selection, answer))) => (answered.selection, answered.answer) = (Some(selection), Some(Ok(answer))),
                    Ok(None) => {}
                    Err(error) => answered.answer = Some(Err(sentence(&error))),
                }
                answer_context.notify();
                // This ends the task, which has nothing left to do.
                answered.work = None;
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while its allocations were put together");
            }
        });
        shown.work = Some(BackgroundWork::new(progress, task));
        context.notify();
    }

    /// Returns the allocations as state, with `part` of the rows (MEMPROF-141), or null without a session.
    pub(crate) fn allocations_state(&self, part: StatePart) -> Value {
        let Some(session) = &self.session else { return Value::Null };
        let (rows, row_count) = session.allocations.as_ref().map(|shown| shown.rows_state(part)).unwrap_or_default();
        json!({
            "recording": status_state(&session.memory.allocation_status()),
            "start": refusal_state(self.check_can_record_allocations()),
            "stop": refusal_state(self.check_can_stop_recording()),
            "question": session.allocations.as_ref().map(ShownAllocations::state),
            "rows": rows,
            "firstRow": part.start(),
            "rowCount": row_count,
        })
    }
}

/// Returns everything that is needed to answer `question` about the time of `shown` in `session`.
///
/// # Errors
///
/// Returns why nobody can say what was collected, when that is asked (MEMPROF-095).
fn request_of(session: &ProfiledSession, shown: &ShownAllocations, question: AllocationQuestion) -> Result<AllocationRequest, String> {
    let new_bytes = match (question.view, shown.stretch) {
        (AllocationView::Collected, AllocationStretch::BetweenSnapshots(before, after)) => {
            Some(session.memory.new_object_bytes(before, after).map_err(|error| sentence(&error))?)
        }
        (AllocationView::Collected, AllocationStretch::Between(..) | AllocationStretch::UntilSnapshot(_)) => return Err(NOT_BETWEEN_SNAPSHOTS.to_owned()),
        (
            AllocationView::Types
            | AllocationView::Methods
            | AllocationView::Calls
            | AllocationView::MergedCalls
            | AllocationView::Callers
            | AllocationView::Parts,
            _,
        ) => None,
    };
    Ok(AllocationRequest {
        recorded: session.memory.recorded_allocations(),
        times: shown.times,
        selection: shown.selection.clone(),
        question,
        without: shown.without.clone(),
        new_bytes,
    })
}

/// Returns `status` as state (MEMPROF-097).
fn status_state(status: &AllocationStatus) -> Value {
    let time = |time| SessionTime::from(time).whole_milliseconds();
    let stretches = status.stretches.iter().map(|(start, end)| json!({ "start": time(*start), "end": end.map(time) }));
    json!({
        "isRecording": status.is_recording,
        "stretches": stretches.collect::<Value>(),
        "samples": status.sample_count,
        "missingEvents": status.lost_count,
        "limit": status.limit.map(|limit| sentence(&limit)),
        "problem": status.problem.as_ref().map(sentence),
        "namesProblem": status.names_problem.as_ref().map(sentence),
    })
}
