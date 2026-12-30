//! The [`AllocationRequest`], [`AllocationAnswer`] and [`AllocationRows`] types.

use std::{sync::Arc, time::Duration};

use rustide_heap_snapshot::{
    AllocationCaller, AllocationEstimate, AllocationFilter, AllocationGrouping, AllocationRow, AllocationSelection, AllocationSubject, AllocationTree,
    AllocationTreeRow, AnalysisProgress, CollectedRow, HeapSnapshotError,
};
use rustide_user_interface::StatePart;
use rustide_workspace::{NewObjectBytes, RecordedAllocations};
use serde_json::{Value, json};

use crate::{
    allocation_question::{AllocationQuestion, AllocationView, subject_row},
    numbers::to_number,
};

/// Everything that is needed to answer a question on a background thread.
#[derive(Debug)]
pub(crate) struct AllocationRequest {
    /// What was recorded.
    pub(crate) recorded: RecordedAllocations,
    /// The session times at which the stretch begins and ends.
    pub(crate) times: (Duration, Duration),
    /// The allocations of that stretch, when a question before this one has put them together.
    pub(crate) selection: Option<Arc<AllocationSelection>>,
    /// The question.
    pub(crate) question: AllocationQuestion,
    /// The parts that were taken out of the numbers.
    pub(crate) without: Vec<AllocationSubject>,
    /// What tells the bytes of the new objects, for the question what was collected.
    pub(crate) new_bytes: Option<NewObjectBytes>,
}

/// The rows of an answer.
#[derive(Debug)]
pub(crate) enum AllocationRows {
    /// Types, methods or parts.
    List(Vec<AllocationRow>),
    /// Calls.
    Tree(AllocationTree),
    /// Types with what was collected of them.
    Collected(Vec<CollectedRow>),
}

/// The answer to a question.
#[derive(Debug)]
pub(crate) struct AllocationAnswer {
    /// Everything that the question is about, without the parts that were taken out.
    pub(crate) total: AllocationEstimate,
    /// The rows, the largest first.
    pub(crate) rows: AllocationRows,
}

impl AllocationRequest {
    /// Returns the allocations of the stretch and the answer.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub(crate) fn answer(self, progress: &AnalysisProgress) -> Result<(Arc<AllocationSelection>, AllocationAnswer), HeapSnapshotError> {
        let selection = match self.selection {
            Some(selection) => selection,
            None => Arc::new(self.recorded.select(self.times.0, self.times.1, progress)?),
        };
        let answer = answer_question(&selection, self.question, self.without, self.new_bytes, progress)?;
        Ok((selection, answer))
    }
}

/// Returns the answer to `question` about `selection` without the parts `without`. What was collected needs `new_bytes`.
///
/// # Errors
///
/// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
pub(crate) fn answer_question(
    selection: &AllocationSelection,
    question: AllocationQuestion,
    without: Vec<AllocationSubject>,
    new_bytes: Option<NewObjectBytes>,
    progress: &AnalysisProgress,
) -> Result<AllocationAnswer, HeapSnapshotError> {
    let filter = AllocationFilter { of: question.of, without };
    let everything = AllocationFilter::default();
    let rows = match question.view {
        AllocationView::Types => AllocationRows::List(selection.rows(AllocationGrouping::Type, &filter, progress)?),
        AllocationView::Methods => AllocationRows::List(selection.rows(AllocationGrouping::Method, &filter, progress)?),
        // The parts that were taken out stay in the list, so that they can be put back.
        AllocationView::Parts => AllocationRows::List(selection.rows(AllocationGrouping::Part(question.kind), &everything, progress)?),
        AllocationView::Calls => AllocationRows::Tree(selection.calls(&filter, progress)?),
        AllocationView::MergedCalls => AllocationRows::Tree(selection.merged_calls(&filter, progress)?),
        AllocationView::Callers => AllocationRows::Tree(selection.callers(&filter, progress)?),
        AllocationView::Collected => {
            let new_bytes = new_bytes.map(|new_bytes| new_bytes.by_type()).unwrap_or_default();
            AllocationRows::Collected(selection.collected(|key| new_bytes.get(&key).copied().unwrap_or_default(), progress)?)
        }
    };
    // What was collected is about all allocations, because nobody knows which code has made the objects that are there.
    let counted = if question.view == AllocationView::Collected { &everything } else { &filter };
    let total = selection.total(counted, progress)?;
    Ok(AllocationAnswer { total, rows })
}

impl AllocationAnswer {
    /// Returns how many rows there are.
    pub(crate) fn row_count(&self) -> usize {
        match &self.rows {
            AllocationRows::List(rows) => rows.len(),
            AllocationRows::Tree(tree) => tree.rows().len(),
            AllocationRows::Collected(rows) => rows.len(),
        }
    }

    /// Returns whether rows were left out because there were too many.
    pub(crate) const fn is_cut(&self) -> bool {
        match &self.rows {
            AllocationRows::Tree(tree) => tree.is_cut(),
            AllocationRows::List(_) | AllocationRows::Collected(_) => false,
        }
    }

    /// Returns `part` of the rows as state (MEMPROF-141). They are about `selection`, and `without` are the parts that were taken out.
    pub(crate) fn rows_state(&self, selection: &AllocationSelection, without: &[AllocationSubject], part: StatePart) -> Vec<Value> {
        match &self.rows {
            AllocationRows::List(rows) => part.read_items(rows.iter().skip(part.start()).map(|row| {
                let mut state = named_state(selection, row.subject, row.estimate);
                if let (AllocationSubject::Part(..), Value::Object(fields)) = (row.subject, &mut state) {
                    fields.insert("isTakenOut".to_owned(), without.contains(&row.subject).into());
                }
                state
            })),
            AllocationRows::Tree(tree) => part.read_items(tree.rows().iter().skip(part.start()).map(|row| call_state(selection, row))),
            AllocationRows::Collected(rows) => part.read_items(rows.iter().skip(part.start()).map(|row| {
                let mut state = named_state(selection, row.subject, row.allocated);
                if let Value::Object(fields) = &mut state {
                    fields.insert("collectedBytes".to_owned(), row.collected_bytes.into());
                }
                state
            })),
        }
    }
}

/// Returns `estimate` as state, exactly as it was worked out (MEMPROF-091).
pub(crate) fn estimate_state(estimate: AllocationEstimate) -> Value {
    json!({ "bytes": estimate.bytes, "samples": estimate.sample_count, "isRough": estimate.is_rough() })
}

/// Returns `rows` of `selection` as state.
pub(crate) fn rows_state(selection: &AllocationSelection, rows: &[AllocationRow]) -> impl Iterator<Item = Value> {
    rows.iter().map(|row| named_state(selection, row.subject, row.estimate))
}

/// Returns the row about `subject` of `selection` as state.
fn named_state(selection: &AllocationSelection, subject: AllocationSubject, estimate: AllocationEstimate) -> Value {
    let mut state = estimate_state(estimate);
    if let Value::Object(fields) = &mut state {
        fields.insert("row".to_owned(), subject_row(subject).into());
        fields.insert("name".to_owned(), selection.name(subject).into());
    }
    state
}

/// Returns `row` of a tree of `selection` as state, with the positions of the rows below it.
fn call_state(selection: &AllocationSelection, row: &AllocationTreeRow) -> Value {
    let mut state = estimate_state(row.total);
    let Value::Object(fields) = &mut state else { return state };
    let (name, thread, subject) = match row.caller {
        AllocationCaller::Thread(number) => (format!("Thread {number}"), Some(number), None),
        AllocationCaller::Method(number) => {
            let method = AllocationSubject::Method(number);
            (selection.name(method).to_owned(), None, Some(method))
        }
    };
    // The method is there too, because the same method can stand in many rows.
    fields.insert("row".to_owned(), row.place.map(AllocationSubject::Place).or(subject).map(subject_row).into());
    fields.insert("method".to_owned(), subject.map(subject_row).into());
    fields.insert("thread".to_owned(), thread.into());
    fields.insert("name".to_owned(), name.into());
    fields.insert("own".to_owned(), estimate_state(row.own));
    fields.insert("firstBelow".to_owned(), to_number(row.children.start).into());
    fields.insert("countBelow".to_owned(), to_number(row.children.len()).into());
    state
}
