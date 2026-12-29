//! The [`ProcessesService`] type: what the window shows, without a window (PROCESSES-004 to PROCESSES-014).

use std::mem;

use gpui::{App, ClipboardItem, Context, Entity, Subscription};
use rustide_user_interface::{ColumnSorting, DebugService, DebugServiceError, ListRows as _, ListSelection, SelectionChange, SortDirection};
use serde_json::{Map, Value, json};

use crate::{
    process_column::ProcessColumn,
    process_rows::{ProcessRow, ProcessRows},
};

/// What the commands for the selected rows say without one.
const NOTHING_SELECTED: &str = "No process is selected.";

/// What a command asks of the debugging session for the program with the given process.
pub(crate) type ProgramRequest = fn(&mut DebugService, u32, &mut Context<'_, DebugService>) -> Result<(), DebugServiceError>;

/// The debugged programs, the rows for them and those that are selected. Which program is the current one belongs to the [`DebugService`].
#[derive(Debug)]
pub(crate) struct ProcessesService {
    /// The debugging session.
    debug: Entity<DebugService>,
    /// The programs as the session had them last, in the order of their start.
    programs: Vec<ProcessRow>,
    /// What the rows are sorted by.
    sorting: Option<ColumnSorting>,
    /// The rows.
    rows: ProcessRows,
    /// The selected rows.
    selection: ListSelection<ProcessRows>,
    /// The subscription to the session.
    _subscription: Subscription,
}

impl ProcessesService {
    /// Creates the service with the programs that are debugged now, sorted by their names.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let subscription = context.observe(&debug, |this, _, observer_context| this.refresh(observer_context));
        let mut service = Self {
            debug,
            programs: Vec::new(),
            sorting: Some(ColumnSorting { column: ProcessColumn::Name.id(), direction: SortDirection::Up }),
            rows: ProcessRows::default(),
            selection: ListSelection::default(),
            _subscription: subscription,
        };
        service.refresh(context);
        service
    }

    /// Returns the rows.
    pub(crate) const fn rows(&self) -> &ProcessRows {
        &self.rows
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<ProcessRows> {
        &self.selection
    }

    /// Returns what the rows are sorted by.
    pub(crate) const fn sorting(&self) -> Option<ColumnSorting> {
        self.sorting
    }

    /// Takes the programs as they are now. A session has few of them.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let programs: Vec<ProcessRow> = self.debug.read(context).programs().iter().map(ProcessRow::of).collect();
        if programs != self.programs {
            self.programs = programs;
            self.rebuild(context);
        }
    }

    /// Sorts the rows as `sorting` says, or puts them in the order of the starts with `None` (PROCESSES-006).
    pub(crate) fn sort(&mut self, sorting: Option<ColumnSorting>, context: &mut Context<'_, Self>) {
        self.sorting = sorting;
        self.rebuild(context);
    }

    /// Makes the rows anew. What was selected stays selected while its program is there (PROCESSES-010).
    fn rebuild(&mut self, context: &mut Context<'_, Self>) {
        let earlier = mem::replace(&mut self.rows, ProcessRows::of(&self.programs, self.sorting));
        // The keys go on from the row that is selected last, so that is the one from which they went on before.
        let last = self.selection.current_selected(&earlier);
        let selected: Vec<u64> = self.selection.positions(&earlier).into_iter().filter_map(|position| earlier.key_at(position)).collect();
        let in_order = selected.into_iter().filter(|key| Some(*key) != last).chain(last);
        let kept: Vec<u64> = in_order.filter(|key| self.rows.can_be_selected(*key)).collect();
        drop(self.selection.clear());
        for key in kept {
            drop(self.selection.select(&self.rows, key, SelectionChange::Toggle));
        }
        context.notify();
    }

    /// Selects the row of the process `process_id`, in the way `change` says (PROCESSES-010).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, that no debugged program has that process.
    pub(crate) fn select(&mut self, process_id: u32, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = self.rows.key_of_process(process_id).ok_or_else(|| format!("No debugged program has the process {process_id}."))?;
        drop(self.selection.select(&self.rows, key, change));
        context.notify();
        Ok(())
    }

    /// Selects every row that can be selected (PROCESSES-010).
    pub(crate) fn select_all(&mut self, context: &mut Context<'_, Self>) {
        drop(self.selection.select_all(&self.rows));
        context.notify();
    }

    /// Returns the selected rows in the order of the list.
    fn selected_rows(&self) -> impl Iterator<Item = &ProcessRow> {
        self.selection.positions(&self.rows).into_iter().filter_map(|position| self.rows.row(position))
    }

    /// Returns whether a row is selected.
    pub(crate) fn has_selected(&self) -> bool {
        self.selected_rows().next().is_some()
    }

    /// Puts a line for each selected row on the clipboard (PROCESSES-013).
    ///
    /// # Errors
    ///
    /// Returns that no row is selected.
    pub(crate) fn copy(&self, app: &App) -> Result<(), String> {
        let line = |row: &ProcessRow| ProcessColumn::WITH_TEXT.map(|column| row.text(column)).join("\t");
        let lines: Vec<String> = self.selected_rows().map(line).collect();
        if lines.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        app.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        Ok(())
    }

    /// Asks the session for `request` on every selected program (PROCESSES-014). One that is refused does not keep the others from it.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, that no row is selected, or what was refused first.
    pub(crate) fn ask_for_selected(&self, request: ProgramRequest, context: &mut Context<'_, Self>) -> Result<(), String> {
        let process_ids: Vec<u32> = self.selected_rows().filter_map(|row| row.process_id).collect();
        if process_ids.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        let refused = self.debug.update(context, |debug, debug_context| {
            let refusals = process_ids.into_iter().filter_map(|process_id| request(debug, process_id, debug_context).err().map(|error| (process_id, error)));
            refusals.collect::<Vec<_>>()
        });
        refused.first().map_or(Ok(()), |(process_id, error)| Err(format!("Nothing was done to the process {process_id}: {error}.")))
    }

    /// Returns the rows at `positions` as state (PROCESSES-021).
    pub(crate) fn rows_state(&self, positions: impl Iterator<Item = usize>) -> Value {
        positions.filter_map(|position| self.rows.row(position)).map(|row| self.row_state(row)).collect()
    }

    /// Returns `row` as state.
    fn row_state(&self, row: &ProcessRow) -> Value {
        let mut state: Map<String, Value> = ProcessColumn::ALL.into_iter().map(|column| (column.id().to_owned(), json!(row.text(column)))).collect();
        state.extend(row.process_id.map(|process_id| ("processId".to_owned(), json!(process_id))));
        state.insert("isCurrent".to_owned(), json!(row.is_current));
        state.insert("isSelected".to_owned(), json!(self.selection.contains(row.start_number)));
        Value::Object(state)
    }
}
