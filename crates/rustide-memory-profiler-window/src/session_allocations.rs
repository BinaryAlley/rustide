//! The allocations of a session, as the commands and the state have them (MEMPROF-090 to MEMPROF-099, MEMPROF-141).

use std::{sync::Arc, time::Duration};

use gpui::{App, AppContext as _, Context};
use rustide_heap_snapshot::{AllocationSubject, AnalysisProgress, HeapSnapshotError};
use rustide_user_interface::{BackgroundDrop, ListSelection, SessionTime, StatePart, drop_in_background};
use rustide_workspace::{AllocationStatus, AllocationStretch};
use serde_json::{Value, json};

use crate::{
    allocation_answer::AllocationRequest,
    allocation_question::{AllocationQuestion, AllocationView, subject_of_row},
    allocation_table::AllocationTable,
    background_work::BackgroundWork,
    beside_allocations::{BesideAllocations, BesideRequest, beside},
    memory_analysis::MemoryAnalysis,
    profiled_session::{ProfiledSession, sentence},
    session_graph::{NO_SESSION, refusal_state},
    shown_allocations::ShownAllocations,
    wanted_source::WantedSource,
};

/// Why a command about allocations does nothing before the first question.
const NOT_SHOWN: &str = "No allocations are shown. Choose a time first.";

/// Why no stretch can be selected.
const NEVER_RECORDED: &str = "No allocations of this program were recorded yet.";

/// Why the selection cannot be taken back.
const NOT_SELECTED: &str = "No stretch of time is selected.";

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

    /// Returns the question about the allocations that is asked or selected.
    pub(crate) fn allocations(&self) -> Option<&ShownAllocations> {
        self.session.as_ref()?.allocations.as_ref()
    }

    /// Returns whether the views of the allocations stand in place of the page of the session (MEMPROF-090).
    pub(crate) fn are_allocations_shown(&self) -> bool {
        self.trail.present_id().is_none() && self.allocations().is_some_and(|shown| shown.is_open)
    }

    /// Returns how the recording goes, while there is a session.
    pub(crate) fn recording(&self) -> Option<AllocationStatus> {
        self.session.as_ref().map(|session| session.memory.allocation_status())
    }

    /// Returns whether allocations of the program were recorded at any time, so that a stretch of it can be selected.
    pub(crate) fn has_recorded_allocations(&self) -> bool {
        self.recording().is_some_and(|status| !status.stretches.is_empty())
    }

    /// Asks what was allocated between two session times, whose link then stands over them in the graph, or takes that back without them (MEMPROF-090).
    ///
    /// # Errors
    ///
    /// Returns that nothing was recorded yet, that nothing has happened in that time, or that there is no selection.
    pub(crate) fn select_stretch(&mut self, times: Option<(Duration, Duration)>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some((start, end)) = times else {
            self.allocations().filter(|shown| !shown.is_open).ok_or(NOT_SELECTED)?;
            return self.close_allocations(context);
        };
        self.check_session()?;
        if !self.has_recorded_allocations() {
            return Err(NEVER_RECORDED.to_owned());
        }
        // What comes later is not in the answer, so that it is not selected either. Commands name times by the microsecond.
        let now = self.session.as_ref().map_or_default(|session| session.memory.session_time());
        let end = end.min(Duration::from_micros(u64::try_from(now.as_micros()).unwrap_or(u64::MAX)));
        if start >= end {
            return Err("The program has not come to that time yet.".to_owned());
        }
        self.ask_about(AllocationStretch::Between(start, end), context)
    }

    /// Shows which types were allocated in `stretch`, of what is recorded until now (MEMPROF-090). For the selected stretch the answer is there already.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch.
    pub(crate) fn show_allocations(&mut self, stretch: AllocationStretch, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.allocations().is_some_and(|shown| shown.stretch == stretch && !shown.is_open) {
            self.ask_about(stretch, context)?;
        }
        self.open_allocations(context);
        Ok(())
    }

    /// Lets the views show the question in place of the page of the session.
    fn open_allocations(&mut self, context: &mut Context<'_, Self>) {
        if let Some(shown) = self.session.as_mut().and_then(|session| session.allocations.as_mut()) {
            shown.is_open = true;
        }
        if self.trail.present_id().is_some() {
            self.trail.show_page();
            self.follow_trail(context);
        }
        context.notify();
    }

    /// Asks which types were allocated in `stretch`. The answer is worked out in the background, and takes the place of the one before.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch.
    fn ask_about(&mut self, stretch: AllocationStretch, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session.as_mut().ok_or(NO_SESSION)?;
        let times = session.memory.times_of(stretch).map_err(|error| sentence(&error))?;
        let share = session.memory.allocation_status().share(times.0, times.1, session.memory.session_time());
        let shown = ShownAllocations::new(stretch, times, share);
        let request = request_of(session, &shown, shown.question)?;
        if let Some(before) = session.allocations.replace(shown) {
            drop_allocations(before, context);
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
        self.open_allocations(context);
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
            drop_allocations(shown, app);
        }
    }

    /// Works out the answer to `request` in the background and shows it. The work before is canceled.
    fn answer_allocations(&mut self, request: AllocationRequest, context: &mut Context<'_, Self>) {
        let Some(shown) = self.session.as_mut().and_then(|session| session.allocations.as_mut()) else { return };
        let progress = Arc::new(AnalysisProgress::default());
        shown.question = request.question;
        shown.forget_bars();
        shown.progress = Arc::clone(&progress);
        drop_in_background((shown.list.take(), shown.beside.take().map(|beside| (beside.rings, beside.list))), context);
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
                    Ok(Some((selection, answer))) => answered.take(selection, answer),
                    Ok(None) => {}
                    Err(error) => answered.list = Some(Err(sentence(&error))),
                }
                // This ends the task, which has nothing left to do.
                answered.work = None;
                this.ask_beside(answer_context);
                answer_context.notify();
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while its allocations were put together");
            }
        });
        shown.work = Some(BackgroundWork::new(progress, task));
        context.notify();
    }

    /// Works out in the background what stands beside the list: about its selected row, or about everything where the parts are listed and none is selected
    /// (MEMPROF-092).
    fn ask_beside(&mut self, context: &mut Context<'_, Self>) {
        let Some(shown) = self.session.as_mut().and_then(|session| session.allocations.as_mut()) else { return };
        if let Some(before) = shown.beside.take() {
            drop_in_background((before.rings, before.list), context);
        }
        let of = shown.selected_subject();
        let Some(selection) = shown.selection.clone().filter(|_| shown.listed().is_some()) else { return };
        if of.is_none() && shown.question.view != AllocationView::Parts {
            return;
        }
        let ((rings, list), without) = (beside(shown.question.view), shown.without.clone());
        let progress = Arc::new(AnalysisProgress::default());
        let request = BesideRequest { selection, of, without, rings, list };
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
                    Ok(Some(answer)) => answered.take_beside(answer),
                    Ok(None) => {}
                    Err(error) => {
                        if let Some(beside) = &mut answered.beside {
                            (beside.list, beside.work) = (Some(Err(sentence(&error))), None);
                        }
                    }
                }
                answer_context.notify();
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while a selected row was looked at");
            }
        });
        shown.beside = Some(BesideAllocations::new(of, list, BackgroundWork::new(progress, task)));
    }

    /// Selects the row `number` of the list in view, or of the one beside it when it `is_beside` (MEMPROF-092).
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown, or that there is no such row in view.
    pub(crate) fn select_allocation_row(&mut self, number: u32, is_beside: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.shown_allocations()?;
        let before = shown.selected_subject();
        shown.select(number, is_beside)?;
        if !is_beside && (shown.selected_subject() != before || shown.beside.is_none()) {
            self.ask_beside(context);
        }
        context.notify();
        Ok(())
    }

    /// Shows the calls as bars, or as a tree again (MEMPROF-092).
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown.
    pub(crate) fn toggle_allocation_bars(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.shown_allocations()?.toggle_bars();
        self.ask_beside(context);
        context.notify();
        Ok(())
    }

    /// Gives the call in the row `number` the whole width of the bars, or everything without one (MEMPROF-092).
    ///
    /// # Errors
    ///
    /// Returns that no bars are shown, or that there is no such row.
    pub(crate) fn set_allocation_middle(&mut self, number: Option<u32>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.shown_allocations()?.set_middle(number)?;
        self.ask_beside(context);
        context.notify();
        Ok(())
    }

    /// Opens or closes the row `number` of the tree in view, or of the one beside it when it `is_beside` (MEMPROF-092).
    ///
    /// # Errors
    ///
    /// Returns that no allocations are shown, or that nothing is below such a row.
    pub(crate) fn toggle_allocation_row(&mut self, number: u32, is_beside: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.shown_allocations()?;
        let before = shown.selected_subject();
        shown.list_at_mut(is_beside)?.toggle(number)?;
        if shown.selected_subject() != before {
            self.ask_beside(context);
        }
        context.notify();
        Ok(())
    }

    /// Returns the type or the method in the row `row` or in the selected one, whose declaration can be searched: of the allocations while they are shown
    /// (MEMPROF-093), or else of the table of types (MEMPROF-052).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn source_in_row(&self, row: Option<&str>, app: &App) -> Result<WantedSource, String> {
        let Some(shown) = self.allocations().filter(|_| self.are_allocations_shown()) else { return self.type_in_row(row, app).map(WantedSource::of_type) };
        let selected = || shown.listed().and_then(|list| list.table.values(list.selected()?)?.named);
        let subject = row.map_or_else(selected, subject_of_row).ok_or("No type or method is selected.")?;
        shown.check_contains(subject)?;
        let name = shown.selection.as_ref().map(|selection| selection.name(subject)).unwrap_or_default();
        let source = match subject {
            AllocationSubject::Type(_) => Some(WantedSource::of_told_type(name)),
            AllocationSubject::Method(_) | AllocationSubject::Place(_) => WantedSource::of_told_method(name),
            AllocationSubject::Part(..) => None,
        };
        source.ok_or_else(|| "The row is of no type and no method.".to_owned())
    }

    /// Returns the question about the allocations, to change what is shown of its answer.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn shown_allocations(&mut self) -> Result<&mut ShownAllocations, String> {
        self.session.as_mut().ok_or(NO_SESSION)?.allocations.as_mut().ok_or_else(|| NOT_SHOWN.to_owned())
    }

    /// Returns the selection in the list in view, or in the one beside it when it `is_beside`.
    pub(crate) fn allocation_choice(&self, is_beside: bool) -> &ListSelection<AllocationTable> {
        let list = self.allocations().and_then(|shown| shown.list_at(is_beside));
        list.map_or(&self.no_allocation_choice, |known| &known.chosen)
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

/// Drops `shown` with its answers, which can be large, off the UI thread.
fn drop_allocations(shown: ShownAllocations, app: &mut App) {
    drop_in_background((shown.selection, shown.list, shown.beside.map(|beside| (beside.rings, beside.list))), app);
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
