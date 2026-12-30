//! The [`AllocationTable`] and [`AllocationList`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{AllocationCaller, AllocationEstimate, AllocationSelection, AllocationSubject};
use rustide_user_interface::{ListRows, ListSelection, RowExpansion, SelectionChange};
use serde_json::{Value, json};

use crate::{
    allocation_answer::{AllocationAnswer, AllocationRows, estimate_state},
    allocation_question::subject_row,
    call_order::CallOrder,
    numbers::{to_number, to_place},
};

/// How many of the rows in view the state names.
const TOLD_COUNT: usize = 100;

/// The answer to a question about allocations as a list shows it: a list, or a tree of which only the opened rows are in view (MEMPROF-092). The key of a row
/// is its place in the answer, by which the state and the commands know it too. Clones share everything.
#[derive(Debug, Clone)]
pub(crate) struct AllocationTable {
    /// The answer.
    answer: Arc<AllocationAnswer>,
    /// The allocations that it is about, which know the names.
    selection: Arc<AllocationSelection>,
    /// The parts that were taken out of the numbers.
    without: Arc<[AllocationSubject]>,
    /// The rows in view of a tree.
    order: Arc<CallOrder>,
}

/// What a row of a table shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AllocationRowValues {
    /// Who or what it is about, or `None` for a thread.
    pub(crate) subject: Option<AllocationSubject>,
    /// The type, the part or, also in a tree, the method whose name it has. A thread has none.
    pub(crate) named: Option<AllocationSubject>,
    /// The number of the thread, for a row about one.
    thread: Option<u64>,
    /// How much was allocated, below it too.
    pub(crate) total: AllocationEstimate,
    /// How much a method allocated itself, in a tree.
    pub(crate) own: Option<AllocationEstimate>,
    /// How much was collected, for a table about that.
    pub(crate) collected_bytes: Option<u64>,
}

impl AllocationTable {
    /// Creates the table with `answer`, which is about `selection` without the parts `without`.
    pub(crate) fn new(answer: Arc<AllocationAnswer>, selection: Arc<AllocationSelection>, without: Arc<[AllocationSubject]>) -> Self {
        let order = match &answer.rows {
            AllocationRows::Tree(tree) => CallOrder::new(tree),
            AllocationRows::List(_) | AllocationRows::Collected(_) => CallOrder::default(),
        };
        Self { answer, selection, without, order: Arc::new(order) }
    }

    /// Creates a table without rows.
    pub(crate) fn none() -> Self {
        let answer = AllocationAnswer { total: AllocationEstimate::default(), rows: AllocationRows::List(Vec::new()) };
        Self::new(Arc::new(answer), Arc::default(), Arc::from([]))
    }

    /// Returns the answer.
    pub(crate) fn answer(&self) -> &AllocationAnswer {
        &self.answer
    }

    /// Returns whether it has the same rows in view as `other`, because it is a clone of it.
    pub(crate) fn is_clone_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.answer, &other.answer) && Arc::ptr_eq(&self.order, &other.order)
    }

    /// Returns what the row `number` of the answer shows.
    pub(crate) fn values(&self, number: u32) -> Option<AllocationRowValues> {
        let place = to_place(number);
        let named =
            |subject, total| AllocationRowValues { subject: Some(subject), named: Some(subject), thread: None, total, own: None, collected_bytes: None };
        match &self.answer.rows {
            AllocationRows::List(rows) => rows.get(place).map(|row| named(row.subject, row.estimate)),
            AllocationRows::Collected(rows) => {
                rows.get(place).map(|row| AllocationRowValues { collected_bytes: Some(row.collected_bytes), ..named(row.subject, row.allocated) })
            }
            AllocationRows::Tree(tree) => tree.rows().get(place).map(|row| {
                let (thread, method) = match row.caller {
                    AllocationCaller::Thread(number) => (Some(number), None),
                    AllocationCaller::Method(method) => (None, Some(AllocationSubject::Method(method))),
                };
                let subject = row.place.map(AllocationSubject::Place).or(method);
                AllocationRowValues { subject, named: method, thread, total: row.total, own: Some(row.own), collected_bytes: None }
            }),
        }
    }

    /// Returns the name of the row with `values`.
    pub(crate) fn name_of(&self, values: &AllocationRowValues) -> String {
        let thread = || values.thread.map_or_default(|number| format!("Thread {number}"));
        values.named.map_or_else(thread, |subject| self.selection.name(subject).to_owned())
    }

    /// Returns whether the part `subject` was taken out of the numbers.
    pub(crate) fn is_taken_out(&self, subject: Option<AllocationSubject>) -> bool {
        subject.is_some_and(|part| self.without.contains(&part))
    }

    /// Returns the level of the row at `position` in a tree and whether it is open, or `None` in a list.
    pub(crate) fn tree_place(&self, position: usize) -> Option<(usize, RowExpansion)> {
        let AllocationRows::Tree(tree) = &self.answer.rows else { return None };
        let (number, level) = self.order.shown().get(position).copied()?;
        let has_rows_below = tree.rows().get(to_place(number)).is_some_and(|row| !row.children.is_empty());
        let expansion = match (has_rows_below, self.order.is_open(number)) {
            (false, _) => RowExpansion::None,
            (true, false) => RowExpansion::Collapsed,
            (true, true) => RowExpansion::Expanded,
        };
        Some((level, expansion))
    }

    /// Returns the row to which the row `number` of a tree belongs.
    pub(crate) fn parent_of(&self, number: u32) -> Option<u32> {
        self.order.parent_at(self.order.position(number)?)
    }

    /// Returns the numbers of the first `count` rows in view.
    pub(crate) fn numbers_in_view(&self, count: usize) -> Vec<u32> {
        (0..self.row_count().min(count)).filter_map(|position| self.key_at(position)).collect()
    }

    /// Opens or closes the row `number` of a tree.
    ///
    /// # Errors
    ///
    /// Returns that nothing is below it.
    pub(crate) fn toggle(&mut self, number: u32) -> Result<(), String> {
        let AllocationRows::Tree(tree) = &self.answer.rows else { return Err("This list has no rows to open.".to_owned()) };
        self.order = Arc::new(self.order.toggled(tree, number).ok_or("There is nothing below this row.")?);
        Ok(())
    }
}

impl ListRows for AllocationTable {
    type Key = u32;

    fn row_count(&self) -> usize {
        if matches!(self.answer.rows, AllocationRows::Tree(_)) { self.order.shown().len() } else { self.answer.row_count() }
    }

    fn key_at(&self, position: usize) -> Option<u32> {
        if matches!(self.answer.rows, AllocationRows::Tree(_)) {
            return self.order.shown().get(position).map(|(number, _)| *number);
        }
        (position < self.answer.row_count()).then(|| to_number(position))
    }

    fn position(&self, key: u32) -> Option<usize> {
        if matches!(self.answer.rows, AllocationRows::Tree(_)) {
            return self.order.position(key);
        }
        Some(to_place(key)).filter(|position| *position < self.answer.row_count())
    }
}

/// A table of allocations with its selected row.
#[derive(Debug)]
pub(crate) struct AllocationList {
    /// The rows.
    pub(crate) table: AllocationTable,
    /// The selected one.
    pub(crate) chosen: ListSelection<AllocationTable>,
}

impl AllocationList {
    /// Creates the list of `table`, in which nothing is selected.
    pub(crate) fn new(table: AllocationTable) -> Self {
        Self { table, chosen: ListSelection::default() }
    }

    /// Returns the number of the selected row.
    pub(crate) fn selected(&self) -> Option<u32> {
        self.chosen.current_selected(&self.table)
    }

    /// Selects the row `number`.
    ///
    /// # Errors
    ///
    /// Returns that it is not in view.
    pub(crate) fn select(&mut self, number: u32) -> Result<(), String> {
        self.table.position(number).ok_or("There is no such row in view.")?;
        // The rows that it had before share their answer with those of the table, so that nothing large is freed here.
        drop(self.chosen.select(&self.table, number, SelectionChange::Only));
        Ok(())
    }

    /// Returns its rows in view as state, of which it names the first [`TOLD_COUNT`], and the selected one. A row is named by its number in the answer.
    pub(crate) fn state(&self) -> Value {
        let row_state = |number: u32| {
            let values = self.table.values(number)?;
            let position = self.table.position(number)?;
            let mut state = estimate_state(values.total);
            let Value::Object(fields) = &mut state else { return None };
            fields.insert("number".to_owned(), number.into());
            fields.insert("row".to_owned(), values.subject.map(subject_row).into());
            fields.insert("name".to_owned(), self.table.name_of(&values).into());
            if let Some((level, expansion)) = self.table.tree_place(position) {
                fields.insert("level".to_owned(), level.into());
                fields.insert("isOpen".to_owned(), (expansion == RowExpansion::Expanded).into());
                fields.insert("own".to_owned(), values.own.map(estimate_state).into());
            }
            Some(state)
        };
        let rows: Vec<Value> = self.table.numbers_in_view(TOLD_COUNT).into_iter().filter_map(row_state).collect();
        json!({ "rows": rows, "rowCount": self.table.row_count(), "selected": self.selected() })
    }

    /// Opens or closes the row `number`. When the selected row goes out of view with that, the closed one is selected.
    ///
    /// # Errors
    ///
    /// Returns that nothing is below it.
    pub(crate) fn toggle(&mut self, number: u32) -> Result<(), String> {
        let selected = self.selected();
        self.table.toggle(number)?;
        if selected.is_some_and(|before| self.table.position(before).is_none()) {
            self.select(number)?;
        }
        Ok(())
    }
}
