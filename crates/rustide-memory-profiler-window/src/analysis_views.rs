//! What a document shows of its session: the trail, the views of the subjects in it, and the work on them (MEMPROF-060 to MEMPROF-068, MEMPROF-077 to
//! MEMPROF-083).

use std::{sync::Arc, time::Duration};

use gpui::{App, AppContext as _, Context};
use rustide_heap_snapshot::{AnalysisProgress, ObjectChange, ObjectNumber, TypeNumber, TypeTotal};
use rustide_user_interface::ListRows as _;
use rustide_workspace::{
    ChangedObjects, ChosenSet, HeapSet, KeptHeap, MemoryComparison, MemoryComparisonState, MemoryQueryError, MemorySnapshot, MemorySnapshotId, WantedSet,
};

use crate::{
    background_work::BackgroundWork,
    comparison_side::{ComparisonSide, change_label},
    content_findings::{ContentFinding, ContentFindings},
    dominator_rows::DominatorRows,
    memory_analysis::MemoryAnalysis,
    numbers::to_place,
    profiled_session::sentence,
    profiler_view::ProfilerView,
    reference_tree::{ReferenceTree, TreeSource},
    row_order::numbered,
    shown_object::ShownObject,
    shown_overview::{OverviewFigures, ShownOverview},
    shown_table::ShownTable,
    table_content::{GenerationList, PathSteps, SimilarList, TableContent, TypeList},
    table_kind::TableKind,
    table_rows::{RowKey, generation_name},
    trail::{BlockId, TrailDirection},
    trail_block::{Subject, TrailBlock},
    type_groups::TypeGrouping,
    type_text::TypeText,
};

/// Why nothing of a comparison object by object can be opened.
const NO_COMPARED_OBJECTS: &str = "No comparison object by object is in view.";

/// How long it takes until the overview shows again how far the texts and values are looked through.
const CONTENTS_PAUSE: Duration = Duration::from_millis(250);

/// What a row stands for that can be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowSubject {
    /// The objects of a type.
    Type(TypeNumber),
    /// One object.
    Object(ObjectNumber),
}

/// Objects that are to be opened once they are worked out.
pub(crate) struct Opening {
    /// The block that they are opened from.
    pub(crate) parent: BlockId,
    /// The snapshot.
    pub(crate) snapshot: MemorySnapshotId,
    /// Its heap.
    pub(crate) heap: KeptHeap,
    /// Their type, when they are those of a type.
    pub(crate) kind: Option<TypeNumber>,
    /// How the user comes to them.
    pub(crate) text: String,
}

/// Returns the block of the comparison of the snapshots `pair`.
pub(crate) const fn comparison_block(pair: [MemorySnapshotId; 2]) -> TrailBlock {
    TrailBlock::new(Subject::Comparison(pair), String::new(), None, ProfilerView::Table(TableKind::Comparison))
}

/// Returns the block of the whole snapshot `id` with `heap`, with `view` of it.
fn snapshot_block(id: MemorySnapshotId, heap: &KeptHeap, view: ProfilerView) -> TrailBlock {
    TrailBlock::new(Subject::Set { snapshot: id, set: HeapSet::all(), kind: None }, String::new(), Some(heap.total()), view)
}

/// Returns the block of `object` of the snapshot `id` with `heap`.
fn object_block(id: MemorySnapshotId, heap: KeptHeap, object: ObjectNumber) -> TrailBlock {
    let name = heap.type_of(object).map_or_default(|kind| TypeText::of(&heap, kind).name);
    let text = heap.address_of(object).map_or_else(|| name.clone(), |address| format!("{name} at 0x{address:X}"));
    let mut block = TrailBlock::new(Subject::Object { snapshot: id, object }, text, None, ProfilerView::WhatHoldsIt);
    block.object = Some(ShownObject::new(heap, object));
    block
}

/// Returns what a table of `kind` of `subject` is about, or `None` when it has no such table.
fn content_of(subject: &Subject, kind: TableKind, heap: KeptHeap) -> Option<TableContent> {
    Some(match (subject, kind) {
        (Subject::Set { set, .. }, TableKind::Types) => TableContent::Types(TypeList::new(heap, set.clone())),
        (Subject::Set { set, .. }, TableKind::Objects) => TableContent::Objects(heap, set.clone()),
        (Subject::Set { set, .. }, TableKind::Generations) => TableContent::Generations(GenerationList { heap, set: set.clone(), rows: None }),
        (Subject::Set { set, .. }, TableKind::Dominators) => TableContent::Dominators(DominatorRows::new(heap, set.clone())),
        (Subject::Set { set, .. }, TableKind::Similar) => TableContent::Similar(SimilarList { heap, set: set.clone(), retention: None }),
        (Subject::Object { object, .. }, TableKind::RefersTo) => TableContent::References(ReferenceTree::new(heap, TreeSource::RefersTo, *object), Vec::new()),
        (Subject::Object { object, .. }, TableKind::ReferredToBy) => {
            TableContent::References(ReferenceTree::new(heap, TreeSource::ReferredToBy, *object), Vec::new())
        }
        (Subject::Object { object, .. }, TableKind::MergedPaths) => {
            TableContent::References(ReferenceTree::new(heap, TreeSource::MergedPaths, *object), Vec::new())
        }
        (Subject::Object { object, .. }, TableKind::PathSteps) => {
            TableContent::Path(PathSteps { heap, object: *object, paths: None, place: 0, steps: Arc::default(), fields: Arc::default() })
        }
        _ => return None,
    })
}

/// The trail and the views of what is in it.
impl MemoryAnalysis {
    /// Returns the snapshot that was opened last.
    pub(crate) const fn opened(&self) -> Option<MemorySnapshotId> {
        self.opened
    }

    /// Returns the view that is shown.
    pub(crate) fn view(&self) -> Option<ProfilerView> {
        self.trail.present().map(|block| block.view)
    }

    /// Returns the object that is the present subject.
    pub(crate) fn object(&self) -> Option<&ShownObject> {
        self.trail.present()?.object.as_ref()
    }

    /// Returns the overview while it is in view.
    pub(crate) fn overview(&self) -> Option<&ShownOverview> {
        self.trail.present().filter(|block| block.view == ProfilerView::Overview)?.overview.as_ref()
    }

    /// Checks that there is anything to show in `view`.
    ///
    /// # Errors
    ///
    /// Returns what is missing.
    pub(crate) fn check_can_show(&self, view: ProfilerView) -> Result<(), String> {
        let (is_there, missing) = match view {
            ProfilerView::Table(TableKind::Programs) => (self.programs.is_some(), "No list of running programs is shown."),
            ProfilerView::Overview
            | ProfilerView::Table(TableKind::Types | TableKind::Objects | TableKind::Generations | TableKind::Dominators | TableKind::Similar) => {
                (self.opened.is_some(), "No snapshot is open.")
            }
            ProfilerView::Table(TableKind::Comparison | TableKind::ComparedObjects) => (self.comparison().is_some(), "No snapshots were compared."),
            ProfilerView::WhatHoldsIt | ProfilerView::Table(TableKind::RefersTo | TableKind::ReferredToBy | TableKind::PathSteps | TableKind::MergedPaths) => {
                (self.trail.with_view(view).is_some(), "No object was opened.")
            }
        };
        if is_there { Ok(()) } else { Err(missing.to_owned()) }
    }

    /// Shows `view` of the present subject, or of the nearest one in the trail that has it, as the user left it. When none has it, it is that of the snapshot
    /// that was opened last, or the comparison.
    ///
    /// # Errors
    ///
    /// Returns that there is nothing to show in it.
    pub(crate) fn show(&mut self, view: ProfilerView, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_show(view)?;
        if let Some(id) = self.trail.with_view(view) {
            self.trail.go_to(id, Some(view))?;
        } else if view == ProfilerView::Table(TableKind::Comparison) {
            let comparison = self.comparison().ok_or("No snapshots were compared.")?;
            let pair = [comparison.before(), comparison.after()];
            self.trail.open(None, comparison_block(pair));
        } else {
            let id = self.opened.ok_or("No snapshot is open.")?;
            let heap = self.open_heap(id)?;
            self.trail.open(None, snapshot_block(id, &heap, view));
        }
        self.follow_trail(context);
        Ok(())
    }

    /// Goes to the block `id` of the trail with the view that it had (MEMPROF-060).
    ///
    /// # Errors
    ///
    /// Returns that the trail has no such block.
    pub(crate) fn open_block(&mut self, id: BlockId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.trail.go_to(id, None)?;
        self.follow_trail(context);
        Ok(())
    }

    /// Checks that a view was shown before the present one, or after it when the user went back.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn check_can_step(&self, direction: TrailDirection) -> Result<(), String> {
        if self.trail.can_move(direction) { Ok(()) } else { Err("There is no other view in this direction.".to_owned()) }
    }

    /// Shows the view before the present one again, or the one after it (MEMPROF-060).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn step(&mut self, direction: TrailDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_step(direction)?;
        self.trail.step(direction);
        self.follow_trail(context);
        Ok(())
    }

    /// Shows the snapshot `id`: as the user left it when it is at the top of the trail, and otherwise its first view (MEMPROF-030, MEMPROF-065).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or that it cannot be opened yet.
    pub(crate) fn open_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        let heap = self.open_heap(id)?;
        let top = self.trail.shown().next().filter(|(_, block)| block.subject.is_snapshot() && block.subject.snapshot() == Some(id));
        if let Some(block) = top.map(|(block, _)| block) {
            return self.open_block(block, context);
        }
        self.trail.open(None, snapshot_block(id, &heap, ProfilerView::Overview));
        self.follow_trail(context);
        Ok(())
    }

    /// Follows the trail after another block or another view of it was chosen: what cannot be reached any more goes, and what is shown is worked out.
    pub(crate) fn follow_trail(&mut self, context: &mut Context<'_, Self>) {
        (self.opening, self.notice, self.menu) = (None, None, None);
        for block in self.trail.take_unused() {
            block.release(context);
        }
        for (_, is_in_trail, block) in self.trail.blocks_mut() {
            if !is_in_trail {
                block.forget_rows(context);
            }
        }
        self.opened = self.trail.present().and_then(|block| block.subject.snapshot()).or(self.opened);
        self.work_out_view(context);
        context.notify();
    }

    /// Begins to work out what the present view shows, as far as that is not known and nothing works on it.
    fn work_out_view(&mut self, context: &mut Context<'_, Self>) {
        let compared = ProfilerView::Table(self.comparison_kind());
        if let Some(block) = self.trail.present_mut().filter(|block| matches!(block.subject, Subject::Comparison(_))) {
            // Only a finished comparison knows whether it is one of objects.
            block.view = compared;
        }
        let Some((id, block)) = self.trail.present_id().zip(self.trail.present()) else { return };
        let view = block.view;
        let heap = block.subject.snapshot().and_then(|snapshot| self.open_heap(snapshot).ok());
        let content = match view {
            ProfilerView::Table(TableKind::Comparison | TableKind::ComparedObjects) => self.comparison_content(),
            ProfilerView::Table(kind) => heap.clone().and_then(|known| content_of(&block.subject, kind, known)),
            ProfilerView::Overview | ProfilerView::WhatHoldsIt => None,
        };
        let Some(shown) = self.trail.present_mut() else { return };
        match view {
            ProfilerView::Overview => {
                if let (None, Some(known)) = (&shown.overview, heap) {
                    shown.overview = Some(ShownOverview::new(known));
                }
                self.work_out_overview(id, context);
                self.work_out_contents(id, context);
            }
            ProfilerView::Table(kind) => {
                if let (false, Some(found)) = (shown.tables.contains_key(&kind), content) {
                    shown.tables.insert(kind, ShownTable::new(found));
                }
                if shown.tables.get(&kind).is_some_and(ShownTable::needs_rows) {
                    self.arrange((id, kind), context);
                }
            }
            ProfilerView::WhatHoldsIt => self.search_holders(id, context),
        }
    }

    /// Returns the kind of table that the comparison has: one of objects when they were followed, and otherwise one of types (MEMPROF-043, MEMPROF-044).
    pub(crate) fn comparison_kind(&self) -> TableKind {
        let has_objects = self.comparison().and_then(MemoryComparison::objects).is_some_and(|objects| objects.is_ok());
        if has_objects { TableKind::ComparedObjects } else { TableKind::Comparison }
    }

    /// Returns what the table of the comparison is about, once the comparison is finished.
    fn comparison_content(&self) -> Option<TableContent> {
        let comparison = self.comparison()?;
        let MemoryComparisonState::Finished(types) = comparison.state() else { return None };
        let (before, after) = (self.open_heap(comparison.before()).ok()?, self.open_heap(comparison.after()).ok()?);
        let objects = comparison.objects().and_then(Result::ok).map(Arc::clone);
        Some(TableContent::Comparison { before, after, types: Arc::clone(types), objects })
    }

    /// Lets the document show what the session has now, after a snapshot, its retained sizes or a comparison came or went.
    pub(crate) fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = &self.session else { return };
        let memory = &session.memory;
        self.chosen.retain(|id| memory.snapshot(*id).is_some());
        self.renaming = self.renaming.filter(|id| memory.snapshot(*id).is_some());
        // A later snapshot has a larger number, so this is the one behind the selected one when that is gone.
        let ids = || memory.snapshots().iter().map(MemorySnapshot::id);
        self.selected = self.selected.and_then(|id| ids().find(|other| *other >= id).or_else(|| ids().next_back()));
        let heap_of = |id: MemorySnapshotId| memory.snapshot(id).and_then(MemorySnapshot::heap);
        let compared = memory.comparison().map(|known| [known.before(), known.after()]);
        self.opened = self.opened.filter(|id| heap_of(*id).is_some());
        let before = self.trail.present_id();
        self.trail.retain(|block| match &block.subject {
            Subject::Programs => true,
            Subject::Comparison(pair) => compared == Some(*pair),
            Subject::Set { snapshot, .. } | Subject::Object { snapshot, .. } => heap_of(*snapshot).is_some(),
        });
        // What a snapshot knows now and did not before is given to all that shows it (MEMPROF-034).
        let mut stale = Vec::new();
        for (id, is_in_trail, block) in self.trail.blocks_mut() {
            let Some(heap) = block.subject.snapshot().and_then(heap_of) else { continue };
            for (kind, table) in &mut block.tables {
                if let Some(content) = table.content().with_heap(heap) {
                    table.set_content(content);
                    if is_in_trail {
                        stale.push((id, *kind));
                    }
                }
            }
            if let Some(object) = &mut block.object {
                object.take_heap(heap);
            }
            if let Some(overview) = &mut block.overview {
                overview.take_heap(heap);
            }
        }
        for place in stale {
            self.arrange(place, context);
        }
        if before == self.trail.present_id() {
            self.work_out_view(context);
            context.notify();
        } else {
            self.follow_trail(context);
        }
        self.open_first(context);
    }

    /// Works out the figures of the overview in the block `id` in the background, if the snapshot knows more than they say.
    fn work_out_overview(&mut self, id: BlockId, context: &mut Context<'_, Self>) {
        let Some(overview) = self.trail.block_mut(id).and_then(|block| block.overview.as_mut()).filter(|known| known.needs_work()) else { return };
        let (heap, progress) = (overview.heap().clone(), Arc::<AnalysisProgress>::default());
        let asked = Arc::clone(&progress);
        let working = context.background_spawn(async move { OverviewFigures::work_out(&heap, &asked) });
        let task = context.spawn(async move |analysis, task_context| {
            let found = working.await;
            let is_open = analysis.update(task_context, |this, found_context| {
                if let Some(shown) = this.trail.block_mut(id).and_then(|block| block.overview.as_mut()) {
                    shown.finish(found);
                    found_context.notify();
                }
                this.work_out_contents(id, found_context);
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while the figures of a snapshot were worked out");
            }
        });
        overview.begin(BackgroundWork::new(progress, task));
    }

    /// Looks in the background through the texts and values of the snapshot whose overview is in the block `id`, if it has some and that is not done
    /// (MEMPROF-067). The figures are shown before.
    fn work_out_contents(&mut self, id: BlockId, context: &mut Context<'_, Self>) {
        let Some(overview) = self.trail.block_mut(id).and_then(|block| block.overview.as_mut()).filter(|known| known.needs_contents()) else { return };
        let (heap, known, progress) = (overview.heap().clone(), overview.contents().map(Arc::clone), Arc::<AnalysisProgress>::default());
        let asked = Arc::clone(&progress);
        let working = context.background_spawn(async move { ContentFindings::work_out(&heap, known.as_deref(), &asked) });
        // It is dropped, and so ends, with the task that waits for the work.
        let ticking = context.spawn(async move |analysis, task_context| {
            loop {
                task_context.background_executor().timer(CONTENTS_PAUSE).await;
                if analysis.update(task_context, |_, tick_context| tick_context.notify()).is_err() {
                    break;
                }
            }
        });
        let task = context.spawn(async move |analysis, task_context| {
            let found = working.await;
            drop(ticking);
            let is_open = analysis.update(task_context, |this, found_context| {
                if let Some(shown) = this.trail.block_mut(id).and_then(|block| block.overview.as_mut()) {
                    shown.finish_contents(found);
                    found_context.notify();
                }
                // The retained sizes can have come in the meantime.
                this.work_out_contents(id, found_context);
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while the texts and values of a snapshot were looked through");
            }
        });
        overview.begin_contents(BackgroundWork::new(Arc::clone(&progress), task), progress);
    }

    /// Searches in the background for what holds the object of the block `id`, if that is not known and can be found now. The search ends when the object is
    /// no longer shown.
    fn search_holders(&mut self, id: BlockId, context: &mut Context<'_, Self>) {
        let Some(object) = self.trail.block_mut(id).and_then(|block| block.object.as_mut()) else { return };
        let Some(request) = object.request() else { return };
        let progress = Arc::clone(&request.progress);
        let searching = context.background_spawn(async move { request.search() });
        let task = context.spawn(async move |analysis, task_context| {
            let found = searching.await;
            let is_open = analysis.update(task_context, |this, found_context| {
                if let Some(shown) = this.trail.block_mut(id).and_then(|block| block.object.as_mut()) {
                    shown.finish(found);
                    found_context.notify();
                }
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while Rustide looked for what holds an object");
            }
        });
        object.begin(BackgroundWork::new(progress, task));
    }
}

/// Opening a type, an object or a set of objects from what is in view.
impl MemoryAnalysis {
    /// Returns the row `row` of the table in view, or the selected one; `missing` says that none is selected.
    ///
    /// # Errors
    ///
    /// Returns that there is no table, no such row, or that none is selected, or for an agent that it may not know which there are (MEMPROF-144).
    pub(crate) fn find_row(&self, row: Option<&str>, missing: &str, app: &App) -> Result<(&ShownTable, RowKey), String> {
        let table = self.table().ok_or("No table is in view.")?;
        self.check_rows_told(app)?;
        let key = match row {
            Some(name) => RowKey::from_text(name).filter(|key| table.rows().position(*key).is_some()).ok_or_else(|| format!("The table has no row {name}."))?,
            None => table.selected().ok_or(missing)?,
        };
        Ok((table, key))
    }

    /// Returns the type or the object in the row or box `row`, or in the selected one; `missing` says that none is selected.
    ///
    /// # Errors
    ///
    /// Returns that neither is there.
    fn subject_in_row(&self, row: Option<&str>, missing: &str, app: &App) -> Result<RowSubject, String> {
        if let (Some(ProfilerView::WhatHoldsIt), Some(shown)) = (self.view(), self.object()) {
            let selected = shown.selected().text();
            return Ok(RowSubject::Object(shown.find_box(row.unwrap_or(&selected))?.1));
        }
        if let Some((path, name)) = row.zip(self.examples()).and_then(|(name, examples)| examples.find(name)) {
            return Ok(RowSubject::Object(path.find_box(name)?.1));
        }
        if let Some(overview) = self.overview() {
            let name = row.ok_or("The overview has no selected row, so the row has to be given.")?;
            let heap = overview.heap();
            return match RowKey::from_text(name) {
                Some(RowKey::Type(number)) if numbered(heap.types(), number).is_some() => Ok(RowSubject::Type(TypeNumber::new(number))),
                Some(RowKey::Object(number)) if heap.type_of(ObjectNumber::new(number)).is_some() => Ok(RowSubject::Object(ObjectNumber::new(number))),
                _ => Err(format!("The overview has no row {name}.")),
            };
        }
        let (table, key) = self.find_row(row, missing, app)?;
        if let RowKey::Type(number) = key {
            return Ok(RowSubject::Type(TypeNumber::new(number)));
        }
        table.content().object_in(key).map(RowSubject::Object).ok_or_else(|| "The row is of no type and of no object.".to_owned())
    }

    /// Returns the present block when it is one of a snapshot, with that snapshot, its heap and the objects of the block, or `None` for those of one object.
    ///
    /// # Errors
    ///
    /// Returns that nothing of a snapshot is shown.
    pub(crate) fn present_objects(&self) -> Result<(BlockId, MemorySnapshotId, KeptHeap, Option<HeapSet>), String> {
        let (id, block) = self.trail.present_id().zip(self.trail.present()).ok_or("No snapshot is open.")?;
        let snapshot = block.subject.snapshot().ok_or("No snapshot is in view.")?;
        let set = if let Subject::Set { set, .. } = &block.subject { Some(set.clone()) } else { None };
        Ok((id, snapshot, self.open_heap(snapshot)?, set))
    }

    /// Returns how the user comes from the view to the objects of the type `kind` of `heap` (MEMPROF-060).
    fn type_way(&self, heap: &KeptHeap, kind: TypeNumber) -> String {
        let name = TypeText::of(heap, kind).full_name;
        if self.table().and_then(ShownTable::grouping) == Some(TypeGrouping::Namespace) {
            format!("Types by namespace: {name}")
        } else {
            format!("Types: {name}")
        }
    }

    /// Shows the objects of the type in the row `row`, or in the selected one. In a comparison `side` says of which snapshot, and without it that is the newer
    /// one that has any (MEMPROF-042, MEMPROF-052).
    ///
    /// # Errors
    ///
    /// Returns that the row is of no type, or that the snapshot has no objects of it.
    pub(crate) fn open_type(&mut self, row: Option<&str>, side: Option<ComparisonSide>, context: &mut Context<'_, Self>) -> Result<(), String> {
        const NO_TYPE: &str = "The row is of no type.";
        if self.table().is_some_and(|table| matches!(table.content(), TableContent::Comparison { .. })) {
            let (table, key) = self.find_row(row, "No type is selected.", context)?;
            let (TableContent::Comparison { types, .. }, RowKey::Compared(number)) = (table.content(), key) else { return Err(NO_TYPE.to_owned()) };
            let compared = numbered(types, number).ok_or(NO_TYPE)?;
            let comparison = self.comparison().ok_or("There is no comparison.")?;
            let is_after = side.map_or(compared.after.object_count > 0, |chosen| chosen == ComparisonSide::After);
            let (id, kind, total) =
                if is_after { (comparison.after(), compared.type_after, compared.after) } else { (comparison.before(), compared.type_before, compared.before) };
            let kind = kind.filter(|_| total.object_count > 0).ok_or("That snapshot has no objects of the type.")?;
            let text = self.type_way(&self.open_heap(id)?, kind);
            return self.open_whole_type((id, kind), total, text, context);
        }
        let RowSubject::Type(kind) = self.subject_in_row(row, "No type is selected.", context)? else { return Err(NO_TYPE.to_owned()) };
        let (parent, snapshot, heap, set) = self.present_objects()?;
        let set = set.ok_or(NO_TYPE)?;
        let text = self.type_way(&heap, kind);
        if set.is_all() {
            let total = numbered(heap.type_totals(), kind.get()).copied().unwrap_or_default();
            return self.open_whole_type((snapshot, kind), total, text, context);
        }
        let opening = Opening { parent, snapshot, heap, kind: Some(kind), text };
        self.begin_opening(opening, move |heap, progress| heap.choose(&WantedSet::OfType(set, kind), progress), context);
        Ok(())
    }

    /// Returns the row `row` of a comparison of objects, or the selected one, when it has objects that have become `change`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row, or that it has no such objects.
    pub(crate) fn compared_row(&self, row: Option<&str>, change: ObjectChange, app: &App) -> Result<RowKey, String> {
        let (table, key) = self.find_row(row, "No type is selected.", app)?;
        let TableContent::Comparison { objects: Some(objects), .. } = table.content() else { return Err(NO_COMPARED_OBJECTS.to_owned()) };
        let numbers = if let RowKey::Compared(number) = key { objects.row(to_place(number)) } else { Some(objects.total()) };
        let has_any = numbers.is_some_and(|known| known.of(change).object_count > 0);
        if has_any { Ok(key) } else { Err("There are no such objects.".to_owned()) }
    }

    /// Shows the objects of the row `key` of a comparison that have become `change`, in the snapshot at `side` (MEMPROF-043). They are looked for in the
    /// background.
    ///
    /// # Errors
    ///
    /// Returns that no objects are compared any more, or that this snapshot has none of these.
    pub(crate) fn open_compared(&mut self, (key, change): (RowKey, ObjectChange), side: ComparisonSide, context: &mut Context<'_, Self>) -> Result<(), String> {
        if ComparisonSide::only_one_with(change).is_some_and(|only| only != side) {
            return Err("New objects are only in the newer snapshot, and dead ones only in the older one.".to_owned());
        }
        let content = self.table().map(ShownTable::content);
        let Some(TableContent::Comparison { before, after, types, objects: Some(objects) }) = content else { return Err(NO_COMPARED_OBJECTS.to_owned()) };
        let compared = self.comparison().ok_or(NO_COMPARED_OBJECTS)?;
        let is_newer = side == ComparisonSide::After;
        let (snapshot, heap) = if is_newer { (compared.after(), after.clone()) } else { (compared.before(), before.clone()) };
        let kind = if let RowKey::Compared(number) = key {
            let row = numbered(types, number).ok_or("The table has no such row.")?;
            Some(if is_newer { row.type_after } else { row.type_before }.ok_or("That snapshot has no objects of the type.")?)
        } else {
            None
        };
        let label = change_label(change);
        let text = kind.map_or_else(|| label.to_owned(), |number| format!("{label}: {}", TypeText::of(&heap, number).full_name));
        let changed = ChangedObjects { comparison: Arc::clone(objects), change, is_newer, kind };
        let parent = self.trail.present_id().ok_or(NO_COMPARED_OBJECTS)?;
        let opening = Opening { parent, snapshot, heap, kind, text };
        self.begin_opening(opening, move |known, progress| known.choose(&WantedSet::Changed(changed), progress), context);
        Ok(())
    }

    /// Shows all objects of a type of a snapshot, which have the sums `total`, below the present block.
    ///
    /// # Errors
    ///
    /// Returns that there are none.
    fn open_whole_type(
        &mut self,
        (snapshot, kind): (MemorySnapshotId, TypeNumber),
        total: TypeTotal,
        text: String,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        if total.object_count == 0 {
            return Err("That snapshot has no objects of the type.".to_owned());
        }
        let subject = Subject::Set { snapshot, set: HeapSet::of_type(kind), kind: Some(kind) };
        self.trail.open(self.trail.present_id(), TrailBlock::new(subject, text, Some(total), ProfilerView::Table(TableKind::Objects)));
        self.follow_trail(context);
        Ok(())
    }

    /// Shows what holds the object in the row or box `row`, or in the selected one (MEMPROF-055, MEMPROF-056, MEMPROF-059).
    ///
    /// # Errors
    ///
    /// Returns that there is no object there.
    pub(crate) fn open_object(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let RowSubject::Object(object) = self.subject_in_row(row, "No object is selected.", context)? else {
            return Err("The row is of no object.".to_owned());
        };
        let (parent, snapshot, heap, _) = self.present_objects()?;
        if self.object().is_some_and(|shown| shown.object() == object) {
            return self.show(ProfilerView::WhatHoldsIt, context);
        }
        self.trail.open(Some(parent), object_block(snapshot, heap, object));
        self.follow_trail(context);
        Ok(())
    }

    /// Shows everything that would be freed if what is in the row `row` were gone, or without one the present subject (MEMPROF-063). It is worked out in the
    /// background.
    ///
    /// # Errors
    ///
    /// Returns that there is no object and no type there, or that it is a whole snapshot.
    pub(crate) fn open_retained(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let subject = row.map(|_| self.subject_in_row(row, "No row is selected.", context)).transpose()?;
        let (parent, snapshot, heap, set) = self.present_objects()?;
        let present = self.trail.present().map_or_default(|block| block.text.clone());
        let opening = |text: String| Opening { parent, snapshot, heap: heap.clone(), kind: None, text: format!("Retained by {text}") };
        let object = match subject {
            Some(RowSubject::Object(object)) => Some(object),
            Some(RowSubject::Type(_)) => None,
            None => self.object().map(ShownObject::object),
        };
        if let Some(object) = object {
            let text = object_block(snapshot, heap.clone(), object).text;
            self.begin_opening(opening(text), move |known, progress| known.choose(&WantedSet::RetainedByObject(object), progress), context);
            return Ok(());
        }
        let set = set.ok_or("The row is of no type and of no object.")?;
        if let Some(RowSubject::Type(kind)) = subject {
            let text = TypeText::of(&heap, kind).full_name;
            let choose = move |known: &KeptHeap, progress: &AnalysisProgress| {
                let chosen = known.choose(&WantedSet::OfType(set, kind), progress)?;
                known.choose(&WantedSet::RetainedBySet(chosen.set), progress)
            };
            self.begin_opening(opening(text), choose, context);
            return Ok(());
        }
        if set.is_all() {
            return Err("All objects of the snapshot are shown already.".to_owned());
        }
        self.begin_opening(opening(present), move |known, progress| known.choose(&WantedSet::RetainedBySet(set), progress), context);
        Ok(())
    }

    /// Shows the objects in the part of the heap in the row `row`, or in the selected one (MEMPROF-077).
    ///
    /// # Errors
    ///
    /// Returns that there is no such part, or nothing in it.
    pub(crate) fn open_generation(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (table, key) = self.find_row(row, "No part of the heap is selected.", context)?;
        let (TableContent::Generations(list), RowKey::Generation(number)) = (table.content(), key) else {
            return Err("The table in view has no parts of the heap.".to_owned());
        };
        let found = list.rows.as_deref().and_then(|rows| numbered(rows, number)).filter(|known| known.total.object_count > 0);
        let generation = found.ok_or("There are no objects in this part of the heap.")?.generation;
        let (parent, snapshot, heap, set) = self.present_objects()?;
        let set = set.ok_or("The table in view has no parts of the heap.")?;
        let opening = Opening { parent, snapshot, heap, kind: None, text: format!("Generations: {}", generation_name(generation)) };
        self.begin_opening(opening, move |known, progress| known.choose(&WantedSet::OfGeneration(set, generation), progress), context);
        Ok(())
    }

    /// Shows the objects of the open snapshot that `wanted` means, to which the user comes as `text` says (MEMPROF-067, MEMPROF-068).
    ///
    /// # Errors
    ///
    /// Returns that no snapshot is open.
    pub(crate) fn open_found(&mut self, wanted: WantedSet, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let missing = "No snapshot is open.";
        let parent = self.trail.with_view(ProfilerView::Overview).ok_or(missing)?;
        let snapshot = self.trail.shown().find(|(id, _)| *id == parent).and_then(|(_, block)| block.subject.snapshot()).ok_or(missing)?;
        let opening = Opening { parent, snapshot, heap: self.open_heap(snapshot)?, kind: None, text: text.to_owned() };
        self.begin_opening(opening, move |known, progress| known.choose(&wanted, progress), context);
        Ok(())
    }

    /// Opens the objects of `finding` in the overview of the snapshot in the trail.
    ///
    /// # Errors
    ///
    /// Returns that no snapshot is open, or that its texts and values are not there or not looked through.
    pub(crate) fn open_finding(&mut self, finding: ContentFinding, context: &mut Context<'_, Self>) -> Result<(), String> {
        let missing = "No snapshot is open.";
        let parent = self.trail.with_view(ProfilerView::Overview).ok_or(missing)?;
        let block = self.trail.block_mut(parent).ok_or(missing)?;
        let (snapshot, overview) = block.subject.snapshot().zip(block.overview.as_ref()).ok_or(missing)?;
        let (heap, found) = (overview.heap().clone(), overview.objects_of(finding)?);
        let opening = Opening { parent, snapshot, heap, kind: None, text: finding.heading().to_owned() };
        self.begin_opening(opening, move |known, progress| found.choose(known, progress), context);
        Ok(())
    }

    /// Works out in the background which objects are meant, by `choose`, and opens them then. What was to be opened before is not opened any more.
    pub(crate) fn begin_opening(
        &mut self,
        opening: Opening,
        choose: impl FnOnce(&KeptHeap, &AnalysisProgress) -> Result<ChosenSet, MemoryQueryError> + Send + 'static,
        context: &mut Context<'_, Self>,
    ) {
        let progress = Arc::<AnalysisProgress>::default();
        let (asked, heap) = (Arc::clone(&progress), opening.heap.clone());
        let choosing = context.background_spawn(async move { choose(&heap, &asked) });
        let task = context.spawn(async move |analysis, task_context| {
            let found = choosing.await;
            if analysis.update(task_context, |this, found_context| this.finish_opening(opening, found, found_context)).is_err() {
                tracing::debug!("the document was closed while objects were looked for");
            }
        });
        (self.opening, self.notice) = (Some(BackgroundWork::new(progress, task)), None);
        context.notify();
    }

    /// Shows the objects that were `found` for `opening`. A single one is shown as such, unless its type was opened (MEMPROF-064).
    fn finish_opening(&mut self, opening: Opening, found: Result<ChosenSet, MemoryQueryError>, context: &mut Context<'_, Self>) {
        self.opening = None;
        context.notify();
        let Opening { parent, snapshot, heap, kind, text } = opening;
        let chosen = match found {
            Ok(chosen) if chosen.total.object_count > 0 => chosen,
            Ok(_) => {
                self.notice = Some("There are no such objects.".to_owned());
                return;
            }
            Err(error) => {
                self.notice = Some(sentence(&error));
                return;
            }
        };
        let block = match (chosen.only, kind) {
            (Some(object), None) => object_block(snapshot, heap, object),
            _ => {
                let view = ProfilerView::Table(if kind.is_some() { TableKind::Objects } else { TableKind::Types });
                TrailBlock::new(Subject::Set { snapshot, set: chosen.set, kind }, text, Some(chosen.total), view)
            }
        };
        self.trail.open(Some(parent), block);
        self.follow_trail(context);
    }

    /// Returns the type in the row `row` of the types in view, or in the selected one (MEMPROF-052).
    ///
    /// # Errors
    ///
    /// Returns that there is no type there.
    pub(crate) fn type_in_row(&self, row: Option<&str>, app: &App) -> Result<TypeText, String> {
        let (table, key) = self.find_row(row, "No type is selected.", app)?;
        let TableContent::Types(list) = table.content() else { return Err("The types of a snapshot are not in view.".to_owned()) };
        let RowKey::Type(number) = key else { return Err("The row is of no type.".to_owned()) };
        Ok(TypeText::of(&list.heap, TypeNumber::new(number)))
    }

    /// Shows more of the objects that were left out in the middle of the stretch that commands call `stretch`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch in view, or that none are left out.
    pub(crate) fn show_left_out(&mut self, stretch: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some((path, name)) = self.example_mut(stretch) {
            path.show_left_out(name)?;
        } else {
            self.object_in_view()?.show_left_out(stretch)?;
        }
        context.notify();
        Ok(())
    }

    /// Returns the object whose holders are in view, to change it.
    ///
    /// # Errors
    ///
    /// Returns that What Holds It is not in view.
    pub(crate) fn object_in_view(&mut self) -> Result<&mut ShownObject, String> {
        let shown = self.trail.present_mut().filter(|block| block.view == ProfilerView::WhatHoldsIt).and_then(|block| block.object.as_mut());
        shown.ok_or_else(|| "What Holds It is not in view.".to_owned())
    }
}
