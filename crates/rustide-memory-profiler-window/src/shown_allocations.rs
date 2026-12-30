//! The [`ShownAllocations`] type.

use std::{sync::Arc, time::Duration};

use rustide_heap_snapshot::{AllocationSelection, AllocationSubject, AnalysisProgress};
use rustide_user_interface::{SessionTime, StatePart};
use rustide_workspace::{AllocationStretch, RecordedShare};
use serde_json::{Map, Value, json};

use crate::{
    allocation_answer::{AllocationAnswer, AllocationRows, estimate_state},
    allocation_question::{AllocationQuestion, AllocationView, part_name, subject_row},
    allocation_table::{AllocationList, AllocationTable},
    background_work::BackgroundWork,
    beside_allocations::{BesideAllocations, BesideAnswer},
    call_bars::CallBars,
};

/// What is said of a time in which nothing was recorded (MEMPROF-097).
pub(crate) const NOTHING_RECORDED: &str = "The allocations were not recorded in this time.";

/// What is said of a time of which only a part was recorded.
const PARTLY_RECORDED: &str = "The allocations were recorded only in a part of this time, so the numbers are too low.";

/// Why nothing can be done with bars.
const NO_BARS: &str = "No calls are shown as bars.";

/// Among how many rows the first one is looked for that is about something. In a tree the threads come first.
const FIRST_ROWS: usize = 100;

/// A question about the allocations of a session with its answer, as far as there is one (MEMPROF-090 to MEMPROF-095).
#[derive(Debug)]
pub(crate) struct ShownAllocations {
    /// Whether the views show it, and not only a link over the stretch in the graph (MEMPROF-090).
    pub(crate) is_open: bool,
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
    /// The list with the answer, or why there is none, once that is known.
    pub(crate) list: Option<Result<AllocationList, String>>,
    /// Whether a tree of calls is shown as bars (MEMPROF-092).
    pub(crate) has_bars: bool,
    /// The bars, while that is so and there is a tree.
    bars: Option<CallBars>,
    /// The part beside it, about its selected row.
    pub(crate) beside: Option<BesideAllocations>,
    /// How far the work on the answer is.
    pub(crate) progress: Arc<AnalysisProgress>,
    /// That work, while it goes on.
    pub(crate) work: Option<BackgroundWork>,
}

impl ShownAllocations {
    /// Creates the first question about `stretch` with the times `times`, of which `share` was recorded: which types were allocated. The views do not show it
    /// yet.
    pub(crate) fn new(stretch: AllocationStretch, times: (Duration, Duration), share: RecordedShare) -> Self {
        Self {
            is_open: false,
            stretch,
            times,
            share,
            question: AllocationQuestion::default(),
            without: Vec::new(),
            selection: None,
            list: None,
            has_bars: false,
            bars: None,
            beside: None,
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

    /// Takes the answer, which is about `selection`. The first row that has allocated something is selected, so that what is beside it is there at once, but
    /// for the parts, beside which stands everything (MEMPROF-092).
    pub(crate) fn take(&mut self, selection: Arc<AllocationSelection>, answer: AllocationAnswer) {
        self.selection = Some(Arc::clone(&selection));
        let mut list = AllocationList::new(AllocationTable::new(Arc::new(answer), selection, Arc::from(self.without.as_slice())));
        let numbers = list.table.numbers_in_view(FIRST_ROWS);
        let is_wanted = |number: &&u32, allocates: bool| {
            let row = list.table.values(**number).filter(|row| row.subject.is_some());
            row.is_some_and(|known| !allocates || known.own.is_none_or(|own| own.sample_count > 0))
        };
        // In a tree a call that only calls others has nothing beside it.
        let first = numbers.iter().find(|number| is_wanted(number, true)).or_else(|| numbers.iter().find(|number| is_wanted(number, false))).copied();
        if let Some(number) = first.filter(|_| self.question.view != AllocationView::Parts)
            && let Err(reason) = list.select(number)
        {
            tracing::debug!(%reason, "the largest row is not in view");
        }
        self.list = Some(Ok(list));
        self.draw_bars(None);
    }

    /// Lets go of the bars, because another answer is worked out.
    pub(crate) fn forget_bars(&mut self) {
        self.bars = None;
    }

    /// Returns the bars of the tree, while they are shown.
    pub(crate) const fn bars(&self) -> Option<&CallBars> {
        self.bars.as_ref()
    }

    /// Shows the calls as bars, or as rows again.
    pub(crate) fn toggle_bars(&mut self) {
        self.has_bars = !self.has_bars;
        self.draw_bars(None);
    }

    /// Works out the bars with the row `middle` as the uppermost one, if they are wanted and there is a tree.
    fn draw_bars(&mut self, middle: Option<u32>) {
        self.bars = self.bars_with(middle).ok();
    }

    /// Returns the bars with the row `middle` as the uppermost one.
    ///
    /// # Errors
    ///
    /// Returns that there are none, or no such row.
    fn bars_with(&self, middle: Option<u32>) -> Result<CallBars, String> {
        let answer = self.answered().filter(|_| self.has_bars).ok_or(NO_BARS)?;
        let AllocationRows::Tree(tree) = &answer.rows else { return Err(NO_BARS.to_owned()) };
        CallBars::new(tree, answer.total, middle)
    }

    /// Gives the row `middle` the whole width, or everything without one.
    ///
    /// # Errors
    ///
    /// Returns that there are no bars, or no such row.
    pub(crate) fn set_middle(&mut self, middle: Option<u32>) -> Result<(), String> {
        self.bars = Some(self.bars_with(middle)?);
        Ok(())
    }

    /// Selects the row `number` of the list in view, of its bars, or of the list beside it when it `is_beside`.
    ///
    /// # Errors
    ///
    /// Returns that it is not there.
    pub(crate) fn select(&mut self, number: u32, is_beside: bool) -> Result<(), String> {
        if !is_beside && self.bars.is_some() {
            self.listed().and_then(|list| list.table.values(number)).ok_or("There is no such row.")?;
            if let Some(bars) = &mut self.bars {
                bars.selected = Some(number);
            }
            return Ok(());
        }
        self.list_at_mut(is_beside)?.select(number)
    }

    /// Takes the answer for the part beside the list.
    pub(crate) fn take_beside(&mut self, answer: BesideAnswer) {
        if let Some((beside, selection)) = self.beside.as_mut().zip(self.selection.clone()) {
            beside.take(answer, selection, Arc::from(self.without.as_slice()));
            // This ends the task, which has nothing left to do.
            beside.work = None;
        }
    }

    /// Returns the answer, once it is there.
    pub(crate) fn answered(&self) -> Option<&AllocationAnswer> {
        self.listed().map(|list| list.table.answer())
    }

    /// Returns the list with the answer, once it is there.
    pub(crate) fn listed(&self) -> Option<&AllocationList> {
        self.list.as_ref()?.as_ref().ok()
    }

    /// Returns the list in view, or the one beside it when `is_beside` is wanted.
    pub(crate) fn list_at(&self, is_beside: bool) -> Option<&AllocationList> {
        if is_beside { self.beside.as_ref()?.listed() } else { self.listed() }
    }

    /// Returns the list in view, or the one beside it when `is_beside` is wanted, to change it.
    ///
    /// # Errors
    ///
    /// Returns that it is not there.
    pub(crate) fn list_at_mut(&mut self, is_beside: bool) -> Result<&mut AllocationList, String> {
        let list = if is_beside { self.beside.as_mut().and_then(|beside| beside.list.as_mut()) } else { self.list.as_mut() };
        list.and_then(|known| known.as_mut().ok()).ok_or_else(|| "The list is not there yet.".to_owned())
    }

    /// Returns what the selected row is about.
    pub(crate) fn selected_subject(&self) -> Option<AllocationSubject> {
        let list = self.listed()?;
        let selected = self.bars.as_ref().map_or_else(|| list.selected(), |bars| bars.selected);
        list.table.values(selected?)?.subject
    }

    /// Returns why there is no answer, when it failed.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.list.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Returns what has to be said of how much of the time was recorded, if anything.
    pub(crate) const fn share_message(&self) -> Option<&'static str> {
        match self.share {
            RecordedShare::All => None,
            RecordedShare::Part => Some(PARTLY_RECORDED),
            RecordedShare::Nothing => Some(NOTHING_RECORDED),
        }
    }

    /// Returns the question with its answer as state.
    pub(crate) fn state(&self) -> Value {
        let (state, problem) = match &self.list {
            None => ("working", None),
            Some(Ok(_)) => ("finished", None),
            Some(Err(problem)) => ("failed", Some(problem)),
        };
        let answer = self.answered();
        let recorded = match self.share {
            RecordedShare::All => "all",
            RecordedShare::Part => "part",
            RecordedShare::Nothing => "nothing",
        };
        let named = |subject: &AllocationSubject| {
            let name = self.selection.as_ref().map(|selection| selection.name(*subject));
            json!({ "row": subject_row(*subject), "name": name })
        };
        let mut fields = Map::from_iter([
            ("isOpen".to_owned(), self.is_open.into()),
            ("start".to_owned(), SessionTime::from(self.times.0).whole_milliseconds().into()),
            ("end".to_owned(), SessionTime::from(self.times.1).whole_milliseconds().into()),
            ("recorded".to_owned(), recorded.into()),
            ("message".to_owned(), self.share_message().into()),
            ("view".to_owned(), self.question.view.name().into()),
            ("of".to_owned(), self.question.of.as_ref().map_or(Value::Null, named)),
            ("kind".to_owned(), (self.question.view == AllocationView::Parts).then(|| part_name(self.question.kind)).into()),
            ("takenOut".to_owned(), self.without.iter().map(named).collect()),
            ("state".to_owned(), state.into()),
            ("progress".to_owned(), self.work.as_ref().map_or(Value::Null, |_| json!({ "done": self.progress.done(), "total": self.progress.total() }))),
            ("problem".to_owned(), json!(problem)),
            ("total".to_owned(), answer.map_or(Value::Null, |answer| estimate_state(answer.total))),
            ("isCut".to_owned(), answer.map(AllocationAnswer::is_cut).into()),
            ("shown".to_owned(), self.listed().map_or(Value::Null, AllocationList::state)),
            ("bars".to_owned(), self.bars.as_ref().map_or(Value::Null, CallBars::state)),
            ("beside".to_owned(), self.beside.as_ref().zip(self.selection.as_ref()).map_or(Value::Null, |(beside, selection)| beside.state(selection))),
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
        let answer = self.answered();
        let rows = answer.zip(self.selection.as_ref()).map(|(answer, selection)| answer.rows_state(selection, &self.without, part));
        (rows.unwrap_or_default(), answer.map_or(0, AllocationAnswer::row_count))
    }
}
