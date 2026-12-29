//! The table in view of a document: its filter, its order, its groups and its rows (MEMPROF-061, MEMPROF-062, MEMPROF-083, MEMPROF-130).

use gpui::{App, AppContext as _, Context};
use rustide_heap_snapshot::HeapSnapshotError;
use rustide_user_interface::{AgentPermissions, BackgroundDrop, ColumnSorting, ListSelection, READ_PROGRAM_MEMORY, SortDirection};
use rustide_workspace::MemoryQueryError;

use crate::{
    background_work::BackgroundWork,
    memory_analysis::MemoryAnalysis,
    profiler_view::ProfilerView,
    row_filter::{KindMode, TypeKind},
    shown_table::ShownTable,
    table_kind::TableKind,
    table_menu::TableMenu,
    table_rows::{RowKey, TableRows},
    trail::BlockId,
    type_groups::TypeGrouping,
};

/// Why a command for a table does nothing without one.
const NO_TABLE: &str = "No table is in view.";

impl MemoryAnalysis {
    /// Returns the table in view.
    pub(crate) fn table(&self) -> Option<&ShownTable> {
        let block = self.trail.present()?;
        let ProfilerView::Table(kind) = block.view else { return None };
        block.tables.get(&kind)
    }

    /// Returns which row of the table in view is selected.
    pub(crate) fn selection(&self) -> &ListSelection<TableRows> {
        self.table().map_or(&self.no_selection, ShownTable::selection)
    }

    /// Changes the table in view by `change`, and works its rows out anew.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or what `change` does.
    pub(crate) fn change_table(&mut self, change: impl FnOnce(&mut ShownTable) -> Result<(), String>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let id = self.trail.present_id().ok_or(NO_TABLE)?;
        let kind = self.table().ok_or(NO_TABLE)?.kind();
        let table = self.trail.present_mut().and_then(|block| block.tables.get_mut(&kind)).ok_or(NO_TABLE)?;
        change(table)?;
        self.menu = None;
        self.arrange((id, kind), context);
        Ok(())
    }

    /// Lists only the rows of the table in view that match `text` (MEMPROF-062).
    ///
    /// # Errors
    ///
    /// Returns that there is no table.
    pub(crate) fn filter(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let may_read = AgentPermissions::check_reading(context, &READ_PROGRAM_MEMORY).is_ok();
        let change = |table: &mut ShownTable| {
            table.set_filter(text, may_read);
            Ok(())
        };
        self.change_table(change, context)
    }

    /// Makes the filter of the table in view a regular expression, or takes that back (MEMPROF-062).
    ///
    /// # Errors
    ///
    /// Returns that no table is in view in which that is possible.
    pub(crate) fn toggle_expression(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let may_read = AgentPermissions::check_reading(context, &READ_PROGRAM_MEMORY).is_ok();
        self.change_table(|table| table.toggle_expression(may_read), context)
    }

    /// Checks that the filter of the table in view can be a regular expression.
    ///
    /// # Errors
    ///
    /// Returns that it cannot.
    pub(crate) fn check_can_use_expressions(&self) -> Result<(), String> {
        self.table().ok_or(NO_TABLE)?.check_has_texts()
    }

    /// Checks that whoever is behind this may know which rows the table in view has. When its filter has looked through the texts of strings, these tell
    /// something of them (MEMPROF-144).
    ///
    /// # Errors
    ///
    /// Returns that an agent may not, and which permission is missing.
    pub(crate) fn check_rows_told(&self, app: &App) -> Result<(), String> {
        if !self.table().is_some_and(ShownTable::tells_texts) {
            return Ok(());
        }
        let refusal = |withheld| format!("Which rows there are depends on the texts in the memory of the program. {withheld}");
        AgentPermissions::check_reading(app, &READ_PROGRAM_MEMORY).map_err(refusal)
    }

    /// Lists only the types of `kind` in the table in view or leaves them out, as `mode` says, or takes that back (MEMPROF-062).
    ///
    /// # Errors
    ///
    /// Returns that no table with types is in view.
    pub(crate) fn filter_kind(&mut self, kind: TypeKind, mode: KindMode, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_open_menu(TableMenu::Kinds)?;
        let change = |table: &mut ShownTable| {
            table.toggle_kind(kind, mode);
            Ok(())
        };
        self.change_table(change, context)
    }

    /// Groups the types in view by `grouping` (MEMPROF-061).
    ///
    /// # Errors
    ///
    /// Returns that no types that can be grouped are in view.
    pub(crate) fn group_types(&mut self, grouping: TypeGrouping, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_table(|table| table.set_grouping(grouping), context)
    }

    /// Opens or closes the row `row` of the tree in view, or the selected one.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row, or that it has none below it.
    pub(crate) fn toggle_row(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (_, key) = self.find_row(row, "No row is selected.", context)?;
        self.change_table(|table| table.toggle_row(key), context)
    }

    /// Shows the next path to a root, or the one before (MEMPROF-083).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn move_path(&mut self, is_forward: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_table(|table| table.move_path(is_forward), context)
    }

    /// Sorts the table in view by its column `column` in `direction`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, or that the rows have an order of their own.
    pub(crate) fn sort(&mut self, column: &str, direction: SortDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let kind = self.table().map(ShownTable::kind);
        let known = kind.and_then(|table| table.column(column)).ok_or_else(|| format!("The table in view has no column {column}."))?;
        if !kind.is_some_and(TableKind::is_sortable) {
            return Err("The rows of this table have an order of their own.".to_owned());
        }
        let change = |table: &mut ShownTable| {
            table.set_sorting(ColumnSorting { column: known.id(), direction });
            Ok(())
        };
        self.change_table(change, context)
    }

    /// Selects the row of the table in view that commands call `row`, or the box of that name in What Holds It.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row or box.
    pub(crate) fn select_row(&mut self, row: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Ok(object) = self.object_in_view() {
            object.select(row)?;
        } else if let Some((path, name)) = self.example_mut(row) {
            path.select(name)?;
        } else {
            self.check_rows_told(context)?;
            let key = RowKey::from_text(row).ok_or_else(|| format!("The table has no row {row}."))?;
            if let Some(number) = self.hidden_dominator(key) {
                return self.reveal_dominator(number, context);
            }
            let kind = self.table().ok_or(NO_TABLE)?.kind();
            self.trail.present_mut().and_then(|block| block.tables.get_mut(&kind)).ok_or(NO_TABLE)?.select(key, context)?;
            if let Some(id) = self.trail.present_id() {
                self.follow_group(id, context);
            }
        }
        context.notify();
        Ok(())
    }

    /// Checks that the table in view has `menu`, or that there is a session whose bar has it.
    ///
    /// # Errors
    ///
    /// Returns that there is not.
    pub(crate) fn check_can_open_menu(&self, menu: TableMenu) -> Result<(), String> {
        if menu == TableMenu::Taking {
            return self.session().map(|_| ()).ok_or_else(|| "There is no session.".to_owned());
        }
        let is_there = self.table().is_some_and(|table| menu.is_of(table.kind()));
        if is_there { Ok(()) } else { Err("No table with types is in view.".to_owned()) }
    }

    /// Opens `menu` in place of the open one, or closes that.
    ///
    /// # Errors
    ///
    /// Returns that the table in view does not have it.
    pub(crate) fn open_menu(&mut self, menu: Option<TableMenu>, context: &mut Context<'_, Self>) -> Result<(), String> {
        menu.map(|wanted| self.check_can_open_menu(wanted)).transpose()?;
        self.menu = menu;
        context.notify();
        Ok(())
    }

    /// Works out the rows of the table `kind` of the block `id` in the background. The work on them that went on is canceled (MEMPROF-130).
    pub(crate) fn arrange(&mut self, (id, kind): (BlockId, TableKind), context: &mut Context<'_, Self>) {
        let Some(table) = self.trail.block_mut(id).and_then(|block| block.tables.get_mut(&kind)) else { return };
        let request = table.request();
        let (progress, executor) = (request.progress(), context.background_executor().clone());
        let arranging = context.background_spawn(async move { request.arrange().map(|rows| BackgroundDrop::new(rows, executor)) });
        let task = context.spawn(async move |analysis, task_context| {
            let outcome = arranging.await;
            if outcome.as_ref().is_err_and(|error| *error == MemoryQueryError::from(HeapSnapshotError::Canceled)) {
                return;
            }
            let is_open = analysis.update(task_context, |this, rows_context| {
                let Some(arranged) = this.trail.block_mut(id).and_then(|block| block.tables.get_mut(&kind)) else { return };
                this.last_revision = this.last_revision.saturating_add(1);
                match outcome.map(|mut rows| rows.take()) {
                    Ok(Some(rows)) => arranged.finish(rows, this.last_revision, rows_context),
                    Ok(None) => {}
                    Err(error) => arranged.fail(&error, this.last_revision, rows_context),
                }
                this.follow_group(id, rows_context);
                rows_context.notify();
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while its rows were worked out");
            }
        });
        table.begin(BackgroundWork::new(progress, task));
        context.notify();
    }
}
