//! The [`ShownAllocations`] type.

use std::{sync::Arc, time::Duration};

use rustide_heap_snapshot::{AllocationSelection, AllocationSubject, AnalysisProgress};
use rustide_user_interface::{SessionTime, StatePart};
use rustide_workspace::{AllocationStretch, RecordedShare};
use serde_json::{Map, Value, json};

use crate::{
    allocation_answer::{AllocationAnswer, estimate_state},
    allocation_question::{AllocationQuestion, AllocationView, part_name, subject_row},
    background_work::BackgroundWork,
};

/// What is said of a time in which nothing was recorded (MEMPROF-097).
const NOTHING_RECORDED: &str = "The allocations were not recorded in this time.";

/// What is said of a time of which only a part was recorded.
const PARTLY_RECORDED: &str = "The allocations were recorded only in a part of this time, so the numbers are too low.";

/// A question about the allocations of a session with its answer, as far as there is one (MEMPROF-090 to MEMPROF-095).
#[derive(Debug)]
pub(crate) struct ShownAllocations {
    /// The stretch as it was asked for.
    pub(crate) stretch: AllocationStretch,
    /// The session times at which it begins and ends.
    pub(crate) times: (Duration, Duration),
    /// How much of it was recorded.
    pub(crate) share: RecordedShare,
    /// The question.
    pub(crate) question: AllocationQuestion,
    /// The parts that were taken out of the numbers (MEMPROF-092).
    pub(crate) without: Vec<AllocationSubject>,
    /// The allocations of the stretch, once they are put together. The numbers of everything they are about count only in them.
    pub(crate) selection: Option<Arc<AllocationSelection>>,
    /// The answer, or why there is none, once that is known.
    pub(crate) answer: Option<Result<AllocationAnswer, String>>,
    /// How far the work on the answer is.
    pub(crate) progress: Arc<AnalysisProgress>,
    /// That work, while it goes on.
    pub(crate) work: Option<BackgroundWork>,
}

impl ShownAllocations {
    /// Creates the first question about `stretch` with the times `times`, of which `share` was recorded: which types were allocated.
    pub(crate) fn new(stretch: AllocationStretch, times: (Duration, Duration), share: RecordedShare) -> Self {
        Self {
            stretch,
            times,
            share,
            question: AllocationQuestion::default(),
            without: Vec::new(),
            selection: None,
            answer: None,
            progress: Arc::default(),
            work: None,
        }
    }

    /// Checks that `subject` is one of these allocations.
    ///
    /// # Errors
    ///
    /// Returns that it is not, or that they are not put together yet.
    pub(crate) fn check_contains(&self, subject: AllocationSubject) -> Result<(), String> {
        let selection = self.selection.as_ref().ok_or("The allocations are not put together yet.")?;
        if selection.contains(subject) { Ok(()) } else { Err("There is no such row.".to_owned()) }
    }

    /// Takes the part `subject` out of the numbers, or puts it back.
    pub(crate) fn toggle(&mut self, subject: AllocationSubject) {
        if self.without.contains(&subject) {
            self.without.retain(|part| *part != subject);
        } else {
            self.without.push(subject);
        }
    }

    /// Returns the question with its answer as state.
    pub(crate) fn state(&self) -> Value {
        let (state, problem) = match &self.answer {
            None => ("working", None),
            Some(Ok(_)) => ("finished", None),
            Some(Err(problem)) => ("failed", Some(problem)),
        };
        let answer = self.answer.as_ref().and_then(|answer| answer.as_ref().ok());
        let (recorded, message) = match self.share {
            RecordedShare::All => ("all", None),
            RecordedShare::Part => ("part", Some(PARTLY_RECORDED)),
            RecordedShare::Nothing => ("nothing", Some(NOTHING_RECORDED)),
        };
        let named = |subject: &AllocationSubject| {
            let name = self.selection.as_ref().map(|selection| selection.name(*subject));
            json!({ "row": subject_row(*subject), "name": name })
        };
        let mut fields = Map::from_iter([
            ("start".to_owned(), SessionTime::from(self.times.0).whole_milliseconds().into()),
            ("end".to_owned(), SessionTime::from(self.times.1).whole_milliseconds().into()),
            ("recorded".to_owned(), recorded.into()),
            ("message".to_owned(), message.into()),
            ("view".to_owned(), self.question.view.name().into()),
            ("of".to_owned(), self.question.of.as_ref().map_or(Value::Null, named)),
            ("kind".to_owned(), (self.question.view == AllocationView::Parts).then(|| part_name(self.question.kind)).into()),
            ("takenOut".to_owned(), self.without.iter().map(named).collect()),
            ("state".to_owned(), state.into()),
            ("progress".to_owned(), self.work.as_ref().map_or(Value::Null, |_| json!({ "done": self.progress.done(), "total": self.progress.total() }))),
            ("problem".to_owned(), json!(problem)),
            ("total".to_owned(), answer.map_or(Value::Null, |answer| estimate_state(answer.total))),
            ("isCut".to_owned(), answer.map(AllocationAnswer::is_cut).into()),
        ]);
        match self.stretch {
            AllocationStretch::Between(..) => {}
            AllocationStretch::UntilSnapshot(id) => {
                fields.insert("snapshot".to_owned(), id.get().into());
            }
            AllocationStretch::BetweenSnapshots(before, after) => {
                fields.extend([("before".to_owned(), before.get().into()), ("after".to_owned(), after.get().into())]);
            }
        }
        Value::Object(fields)
    }

    /// Returns `part` of the rows of the answer as state, and how many there are.
    pub(crate) fn rows_state(&self, part: StatePart) -> (Vec<Value>, usize) {
        let answer = self.answer.as_ref().and_then(|answer| answer.as_ref().ok());
        let rows = answer.zip(self.selection.as_ref()).map(|(answer, selection)| answer.rows_state(selection, &self.without, part));
        (rows.unwrap_or_default(), answer.map_or(0, AllocationAnswer::row_count))
    }
}
