//! The [`BesideRequest`] and [`BesideAllocations`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{AllocationPart, AllocationRow, AllocationSelection, AllocationSubject, AnalysisProgress, HeapSnapshotError};
use serde_json::{Value, json};

use crate::{
    allocation_answer::{AllocationAnswer, AllocationRows, answer_question, rows_state},
    allocation_question::{AllocationQuestion, AllocationView, subject_row},
    allocation_table::{AllocationList, AllocationTable},
    background_work::BackgroundWork,
};

/// How many rows a ring names.
pub(crate) const RING_COUNT: usize = 5;

/// What is asked for the part beside a list (MEMPROF-092).
#[derive(Debug)]
pub(crate) struct BesideRequest {
    /// The allocations of the stretch.
    pub(crate) selection: Arc<AllocationSelection>,
    /// The selected row, or `None` for everything.
    pub(crate) of: Option<AllocationSubject>,
    /// The parts that were taken out of the numbers.
    pub(crate) without: Vec<AllocationSubject>,
    /// What the rings show.
    pub(crate) rings: &'static [AllocationView],
    /// What the list below them shows.
    pub(crate) list: AllocationView,
}

/// What comes of a [`BesideRequest`].
#[derive(Debug)]
pub(crate) struct BesideAnswer {
    /// The answers for the rings.
    rings: Vec<(AllocationView, AllocationAnswer)>,
    /// The answer for the list.
    list: AllocationAnswer,
}

/// The part beside a list of allocations, about its selected row (MEMPROF-092).
#[derive(Debug)]
pub(crate) struct BesideAllocations {
    /// The row that it is about, or `None` for everything.
    pub(crate) of: Option<AllocationSubject>,
    /// What the list shows.
    pub(crate) view: AllocationView,
    /// What the rings show with their answers, once they are there.
    pub(crate) rings: Vec<(AllocationView, AllocationAnswer)>,
    /// The list, or why there is none, once that is known.
    pub(crate) list: Option<Result<AllocationList, String>>,
    /// The work on it, while it goes on.
    pub(crate) work: Option<BackgroundWork>,
}

/// Returns what stands beside a list with the answer to `view`: the rings and the list below them.
pub(crate) const fn beside(view: AllocationView) -> (&'static [AllocationView], AllocationView) {
    match view {
        AllocationView::Types | AllocationView::Collected => (&[], AllocationView::Callers),
        AllocationView::Methods => (&[AllocationView::Types], AllocationView::Callers),
        AllocationView::Calls | AllocationView::MergedCalls | AllocationView::Callers => (&[], AllocationView::Types),
        AllocationView::Parts => (&[AllocationView::Types, AllocationView::Methods], AllocationView::MergedCalls),
    }
}

impl BesideRequest {
    /// Works out the answers.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub(crate) fn answer(self, progress: &AnalysisProgress) -> Result<BesideAnswer, HeapSnapshotError> {
        let ask = |view| {
            let question = AllocationQuestion { view, of: self.of, kind: AllocationPart::Type };
            answer_question(&self.selection, question, self.without.clone(), None, progress)
        };
        let rings = self.rings.iter().map(|view| ask(*view).map(|answer| (*view, answer))).collect::<Result<_, _>>()?;
        Ok(BesideAnswer { rings, list: ask(self.list)? })
    }
}

impl BesideAllocations {
    /// Creates the part about `of` with the list for `view`, which `work` works out.
    pub(crate) const fn new(of: Option<AllocationSubject>, view: AllocationView, work: BackgroundWork) -> Self {
        Self { of, view, rings: Vec::new(), list: None, work: Some(work) }
    }

    /// Takes `answer`, which is about `selection` without the parts `without`.
    pub(crate) fn take(&mut self, answer: BesideAnswer, selection: Arc<AllocationSelection>, without: Arc<[AllocationSubject]>) {
        self.rings = answer.rings;
        self.list = Some(Ok(AllocationList::new(AllocationTable::new(Arc::new(answer.list), selection, without))));
    }

    /// Returns the list, once it is there.
    pub(crate) fn listed(&self) -> Option<&AllocationList> {
        self.list.as_ref()?.as_ref().ok()
    }

    /// Returns the largest rows of `answer`, which a ring names.
    pub(crate) fn largest(answer: &AllocationAnswer) -> &[AllocationRow] {
        match &answer.rows {
            AllocationRows::List(rows) => rows.get(..rows.len().min(RING_COUNT)).unwrap_or_default(),
            AllocationRows::Tree(_) | AllocationRows::Collected(_) => &[],
        }
    }

    /// Returns it as state, with the rows in view of its list and the names that `selection` knows (MEMPROF-141).
    pub(crate) fn state(&self, selection: &AllocationSelection) -> Value {
        let ring = |(view, answer): &(AllocationView, AllocationAnswer)| {
            let rows: Vec<Value> = rows_state(selection, Self::largest(answer)).collect();
            json!({ "view": view.name(), "largest": rows })
        };
        let state = match &self.list {
            None => "working",
            Some(Ok(_)) => "finished",
            Some(Err(_)) => "failed",
        };
        json!({
            "row": self.of.map(subject_row),
            "name": self.of.map(|subject| selection.name(subject)),
            "view": self.view.name(),
            "state": state,
            "problem": self.list.as_ref().and_then(|list| list.as_ref().err()),
            "rings": self.rings.iter().map(ring).collect::<Vec<Value>>(),
            "list": self.listed().map(AllocationList::state),
        })
    }
}
