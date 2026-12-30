//! What the views Dominators and Similar Retention of a document do beside their tables (MEMPROF-070 to MEMPROF-076).

use std::sync::Arc;

use gpui::{AppContext as _, Context};
use rustide_heap_snapshot::{AnalysisProgress, TypeNumber};
use rustide_user_interface::{ListRows as _, share_number};
use rustide_workspace::WantedSet;
use serde_json::{Value, json};

use crate::{
    analysis_views::Opening,
    background_work::BackgroundWork,
    dominator_chart::{ChartForm, ChartPart},
    dominator_rows::{DominatorChange, DominatorRows, WHOLE_SET},
    memory_analysis::MemoryAnalysis,
    numbers::to_place,
    profiler_view::ProfilerView,
    shown_examples::{ExampleRequest, ShownExamples},
    shown_object::ShownObject,
    shown_table::ShownTable,
    table_content::TableContent,
    table_kind::TableKind,
    table_rows::RowKey,
    trail::BlockId,
};

/// Why a command for the dominators does nothing elsewhere.
const NOT_IN_VIEW: &str = "Dominators is not in view.";

/// How many parts of the chart the state has. The rows of the tree have all of them.
const CHART_STATE_PARTS: usize = 200;

/// The dominators of the present subject.
impl MemoryAnalysis {
    /// Returns the dominators while they are in view.
    pub(crate) fn dominators(&self) -> Option<&DominatorRows> {
        if let TableContent::Dominators(rows) = self.table()?.content() { Some(rows) } else { None }
    }

    /// Returns how the chart is drawn.
    pub(crate) const fn chart_form(&self) -> ChartForm {
        self.chart_form
    }

    /// Draws the chart in `form` (MEMPROF-071).
    pub(crate) fn set_chart_form(&mut self, form: ChartForm, context: &mut Context<'_, Self>) {
        self.chart_form = form;
        context.notify();
    }

    /// Shows the dominators, and selects the outermost row of the type in the row `row` of the view before, when there is one (MEMPROF-066).
    ///
    /// # Errors
    ///
    /// Returns that there is nothing to show in it, or that the row is of no type.
    pub(crate) fn show_dominators(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let kind = match row.map(|name| (name, RowKey::from_text(name))) {
            None => None,
            Some((_, Some(RowKey::Type(number)))) => Some(TypeNumber::new(number)),
            Some((name, _)) => return Err(format!("The row {name} is of no type.")),
        };
        self.show(ProfilerView::Table(TableKind::Dominators), context)?;
        match kind {
            Some(kind) => self.change_table(|table| table.change_dominators(DominatorChange::RevealType(kind)), context),
            None => Ok(()),
        }
    }

    /// Returns the number of the row `row` of the dominators, shown or not, or of the selected one.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn dominator_row(&self, row: Option<&str>) -> Result<u32, String> {
        let rows = self.dominators().ok_or(NOT_IN_VIEW)?;
        let key = match row {
            Some(name) => RowKey::from_text(name).ok_or_else(|| format!("The table has no row {name}."))?,
            None => self.table().and_then(ShownTable::selected).ok_or("No row is selected.")?,
        };
        if let RowKey::Node(number) = key
            && rows.has_row(number)
        {
            Ok(number)
        } else {
            Err(format!("The table has no row {}.", key.text()))
        }
    }

    /// Returns the number of the row `key` of the dominators in view when it is there and is not shown.
    pub(crate) fn hidden_dominator(&self, key: RowKey) -> Option<u32> {
        let RowKey::Node(number) = key else { return None };
        let is_there = self.dominators()?.has_row(number);
        (is_there && self.table()?.rows().position(key).is_none()).then_some(number)
    }

    /// Selects the row `number` of the dominators, which is not shown, and opens the tree down to it (MEMPROF-072).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn reveal_dominator(&mut self, number: u32, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.dominator_row(Some(&RowKey::Node(number).text()))?;
        self.change_table(|table| table.change_dominators(DominatorChange::Reveal(number)), context)
    }

    /// Puts the row `row` in the middle of the chart, or the selected one (MEMPROF-072).
    ///
    /// # Errors
    ///
    /// Returns that there is no such row, or that nothing is below it.
    pub(crate) fn set_middle(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = self.dominator_row(row)?;
        if !self.dominators().is_some_and(|rows| rows.has_rows_below(number)) {
            return Err("The row holds nothing else alone, so there is nothing to draw around it.".to_owned());
        }
        self.change_table(|table| table.change_dominators(DominatorChange::Middle(number)), context)
    }

    /// Checks that something is around what is in the middle of the chart.
    ///
    /// # Errors
    ///
    /// Returns that there is nothing.
    pub(crate) fn check_can_leave_middle(&self) -> Result<(), String> {
        let above = self.dominators().ok_or(NOT_IN_VIEW)?.above_middle();
        above.map(drop).ok_or_else(|| "All objects are in the middle of the chart already.".to_owned())
    }

    /// Puts what holds the middle of the chart there (MEMPROF-072).
    ///
    /// # Errors
    ///
    /// Returns that nothing does.
    pub(crate) fn leave_middle(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_leave_middle()?;
        let above = self.dominators().and_then(DominatorRows::above_middle).unwrap_or(WHOLE_SET);
        self.change_table(|table| table.change_dominators(DominatorChange::Middle(above)), context)
    }

    /// Leaves only the rows from the top to the selected one, or brings the others back (MEMPROF-072).
    ///
    /// # Errors
    ///
    /// Returns that no row is selected.
    pub(crate) fn toggle_only_path(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let is_on = self.dominators().ok_or(NOT_IN_VIEW)?.only_path().is_some();
        let last = if is_on { None } else { Some(self.dominator_row(None)?) };
        self.change_table(|table| table.change_dominators(DominatorChange::OnlyPath(last)), context)
    }

    /// Shows the objects that the row `row` of the dominators puts together, or the selected one.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row, or that it is that of all objects.
    pub(crate) fn open_branch(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = self.dominator_row(row)?;
        let rows = self.dominators().ok_or(NOT_IN_VIEW)?;
        let branch = Arc::clone(rows.branch(number).ok_or("All objects are shown already.")?);
        let (groups, text) = (rows.groups().cloned().ok_or(NOT_IN_VIEW)?, format!("Dominators: {}", rows.text(number)));
        let kind = (branch.member_count() > 1).then(|| branch.kind());
        let (parent, snapshot, heap, _) = self.present_objects()?;
        let opening = Opening { parent, snapshot, heap, kind, text };
        self.begin_opening(opening, move |known, progress| known.choose(&WantedSet::InBranch(groups, branch), progress), context);
        Ok(())
    }

    /// Returns whether more than half of the memory is held only by several objects together (MEMPROF-073).
    pub(crate) fn is_mostly_held_together(&self) -> bool {
        self.dominators().and_then(DominatorRows::groups).is_some_and(|groups| groups.held_together().bytes > groups.total().bytes / 2)
    }

    /// Returns the chart as state (MEMPROF-141).
    pub(crate) fn chart_state(&self) -> Value {
        let Some(rows) = self.dominators() else { return Value::Null };
        let part = |part: &ChartPart| {
            json!({
                "row": part.row.map(|number| RowKey::Node(number).text()),
                "name": part.row.map(|number| rows.text(number)),
                "level": part.level,
                "start": share_number(part.start_share()),
                "share": share_number(part.size_share()),
                "color": part.color,
            })
        };
        json!({
            "form": self.chart_form.name(),
            "middle": RowKey::Node(rows.middle()).text(),
            "middleBytes": rows.total(rows.middle()).bytes,
            "canLeaveMiddle": rows.above_middle().is_some(),
            "isOnlyThisPath": rows.only_path().is_some(),
            "heldTogetherBytes": rows.groups().map(|groups| groups.held_together().bytes),
            "isMostlyHeldTogether": self.is_mostly_held_together(),
            "partCount": rows.chart().parts().len(),
            "parts": rows.chart().parts().iter().take(CHART_STATE_PARTS).map(part).collect::<Vec<_>>(),
        })
    }
}

/// The similar objects of the present subject.
impl MemoryAnalysis {
    /// Returns the paths of the selected group while Similar Retention is in view.
    pub(crate) fn examples(&self) -> Option<&ShownExamples> {
        self.trail.present().filter(|block| block.view == ProfilerView::Table(TableKind::Similar))?.examples.as_ref()
    }

    /// Returns the path in the drawing at `place` beside the groups.
    pub(crate) fn example(&self, place: usize) -> Option<&ShownObject> {
        self.examples()?.paths().get(place)
    }

    /// Returns the path that the name `name` of a box or a stretch is of, to change it, with the name that it has there.
    pub(crate) fn example_mut<'name>(&mut self, name: &'name str) -> Option<(&mut ShownObject, &'name str)> {
        self.examples()?;
        self.trail.present_mut()?.examples.as_mut()?.find_mut(name)
    }

    /// Looks for the paths of the selected group in the block `id`, if they are not known and nothing looks for them.
    pub(crate) fn follow_group(&mut self, id: BlockId, context: &mut Context<'_, Self>) {
        let Some(block) = self.trail.block_mut(id) else { return };
        let Some(table) = block.tables.get(&TableKind::Similar).filter(|_| block.view == ProfilerView::Table(TableKind::Similar)) else { return };
        if !table.has_rows() {
            return;
        }
        let selected = if let Some(RowKey::Similar(number)) = table.selected() { Some(number) } else { None };
        if selected == block.examples.as_ref().map(ShownExamples::group) {
            return;
        }
        let found = if let TableContent::Similar(list) = table.content() { list.retention.clone().map(|known| (list.heap.clone(), known)) } else { None };
        let Some((group, (heap, retention))) = selected.zip(found) else {
            block.examples = None;
            return;
        };
        let request = ExampleRequest { heap, retention, group, progress: Arc::<AnalysisProgress>::default() };
        let progress = Arc::clone(&request.progress);
        let searching = context.background_spawn(async move { request.search() });
        let task = context.spawn(async move |analysis, task_context| {
            let paths = searching.await;
            let is_open = analysis.update(task_context, |this, found_context| {
                let shown = this.trail.block_mut(id).and_then(|changed| changed.examples.as_mut()).filter(|known| known.group() == group);
                if let Some(examples) = shown {
                    examples.finish(paths);
                    found_context.notify();
                }
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while the paths of similar objects were looked for");
            }
        });
        block.examples = Some(ShownExamples::new(group, BackgroundWork::new(progress, task)));
        context.notify();
    }

    /// Shows the objects of the group in the row `row`, or in the selected one (MEMPROF-075).
    ///
    /// # Errors
    ///
    /// Returns that there is no group there.
    pub(crate) fn open_similar(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (table, key) = self.find_row(row, "No group is selected.", context)?;
        let (TableContent::Similar(list), RowKey::Similar(number)) = (table.content(), key) else {
            return Err("The table in view has no groups of similar objects.".to_owned());
        };
        let retention = list.retention.clone().ok_or("The groups are not known yet.")?;
        let kind = retention.groups().get(to_place(number)).ok_or("There is no such group.")?.kind;
        let text = format!("Similar Retention: {}", list.type_text(number).full_name);
        let (parent, snapshot, heap, _) = self.present_objects()?;
        let opening = Opening { parent, snapshot, heap, kind: Some(kind), text };
        self.begin_opening(opening, move |known, progress| known.choose(&WantedSet::HeldAlike(retention, to_place(number)), progress), context);
        Ok(())
    }

    /// Returns the part of its width that the left side of the view of the table `kind` has.
    pub(crate) const fn view_share(&self, kind: TableKind) -> f32 {
        if matches!(kind, TableKind::Dominators) { self.chart_share } else { self.groups_share }
    }

    /// Gives the left side of the view that is shown `share` of its width.
    ///
    /// # Errors
    ///
    /// Returns that the view is not divided.
    pub(crate) fn set_view_share(&mut self, share: f32, context: &mut Context<'_, Self>) -> Result<(), String> {
        match self.view() {
            None if self.are_allocations_shown() => self.allocations_share = share,
            Some(ProfilerView::Table(TableKind::Dominators)) => self.chart_share = share,
            Some(ProfilerView::Table(TableKind::Similar)) => self.groups_share = share,
            _ => return Err("The view that is shown has no border to move.".to_owned()),
        }
        context.notify();
        Ok(())
    }
}
