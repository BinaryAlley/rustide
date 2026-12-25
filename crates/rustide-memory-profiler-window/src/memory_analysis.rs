//! The [`MemoryAnalysis`] type.

use std::{
    collections::BTreeMap,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Task};
use rustide_heap_snapshot::{HeapSnapshotError, ObjectNumber, TypeNumber};
use rustide_platform::ProcessTree;
use rustide_process_diagnostics::SessionClock;
use rustide_user_interface::{ActiveTheme, BackgroundDrop, ColumnSorting, ListRows as _, ListSelection, SortDirection, StatePart, group_digits, share_number};
use rustide_workspace::{
    KeptHeap, MemoryComparison, MemoryComparisonState, MemoryProfiler, MemoryQueryError, MemorySession, MemorySessionError, MemorySessionNews, MemorySnapshot,
    MemorySnapshotId, ProfiledProgram, ProgramListingEvent,
};
use serde_json::{Value, json};

use crate::{
    comparison_side::ComparisonSide,
    numbers::to_place,
    profiled_session::{ProfiledSession, SessionConnection, SessionOrigin, sentence},
    profiler_view::ProfilerView,
    program_list::ProgramList,
    shown_object::ShownObject,
    shown_table::ShownTable,
    snapshot_facts::{SnapshotMarks, sizes_before, snapshot_state},
    table_kind::TableKind,
    table_rows::{RowKey, TableContent, TableRows},
    type_text::TypeText,
};

/// What the tab says without a session, and to an agent that may not read which program is profiled (MEMPROF-143).
pub(crate) const TITLE: &str = "Memory Profiler";

/// What a document says while there is no session (MEMPROF-004).
pub(crate) const NO_SESSION: &str = "No program is being profiled. Choose a running .NET program to attach to.";

/// Why a command for a session does nothing without one.
const NOT_IN_SESSION: &str = "There is no session.";

/// How often Rustide looks whether a program that it attached to has ended (MEMPROF-028).
const WATCH_PAUSE: Duration = Duration::from_secs(2);

/// What one document of the Memory Profiler is about: a memory session, or the choice of a program for one. It knows nothing of windows.
#[derive(Debug)]
pub(crate) struct MemoryAnalysis {
    /// The identifier of its document.
    path: PathBuf,
    /// The profiler.
    profiler: MemoryProfiler,
    /// The running programs, until one is chosen.
    programs: Option<ProgramList>,
    /// The session, once there is one.
    session: Option<ProfiledSession>,
    /// The snapshots that are chosen for a comparison, at most two, the one that was chosen first at the beginning (MEMPROF-040).
    chosen: Vec<MemorySnapshotId>,
    /// The snapshot whose name is being changed.
    renaming: Option<MemorySnapshotId>,
    /// The snapshot whose tile is selected (MEMPROF-049).
    selected: Option<MemorySnapshotId>,
    /// The snapshot whose types and objects are shown.
    opened: Option<MemorySnapshotId>,
    /// What is in view.
    view: Option<ProfilerView>,
    /// The tables that were opened, each as the user left it.
    tables: BTreeMap<TableKind, ShownTable>,
    /// The object of the open snapshot that was opened, as the user left it.
    object: Option<ShownObject>,
    /// The selection while no table is in view.
    no_selection: ListSelection<TableRows>,
    /// The number of the rows that were worked out last.
    last_revision: u64,
    /// The snapshots' part of the width that they share with the view beside them (MEMPROF-003).
    snapshots_share: f32,
}

/// The document and its session.
impl MemoryAnalysis {
    /// Creates the analysis of the document `path`, without a session, and lists the running programs that `profiler` finds.
    pub(crate) fn new(path: PathBuf, profiler: MemoryProfiler, context: &mut Context<'_, Self>) -> Self {
        context.on_release(Self::release_tables).detach();
        let programs = ProgramList::new(Self::list(&profiler, context));
        let tables = BTreeMap::from([(TableKind::Programs, ShownTable::new(TableContent::Programs(Arc::clone(programs.programs()))))]);
        Self {
            path,
            profiler,
            programs: Some(programs),
            session: None,
            chosen: Vec::new(),
            renaming: None,
            selected: None,
            opened: None,
            view: Some(ProfilerView::Table(TableKind::Programs)),
            tables,
            object: None,
            no_selection: ListSelection::default(),
            last_revision: 0,
            snapshots_share: ActiveTheme::of(context).metrics.memory_profiler_snapshots_fraction,
        }
    }

    /// Lets go of all tables, because the document was closed or began something else.
    fn release_tables(&mut self, app: &mut App) {
        for table in mem::take(&mut self.tables).into_values() {
            table.release(app);
        }
    }

    /// Puts `table` in the place of the one with rows of `kind`, or takes that away.
    fn replace_table(&mut self, kind: TableKind, table: Option<ShownTable>, app: &mut App) {
        let old = match table {
            Some(new) => self.tables.insert(kind, new),
            None => self.tables.remove(&kind),
        };
        if let Some(old) = old {
            old.release(app);
        }
    }

    /// Returns the identifier of its document.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what the tab says: also which program is profiled.
    pub(crate) fn title(&self) -> String {
        self.session.as_ref().map_or_else(|| TITLE.to_owned(), |session| format!("{TITLE}: {}", session.memory.program().name))
    }

    /// Returns the session, once there is one.
    pub(crate) const fn session(&self) -> Option<&ProfiledSession> {
        self.session.as_ref()
    }

    /// Returns the running programs, until one is chosen.
    pub(crate) const fn programs(&self) -> Option<&ProgramList> {
        self.programs.as_ref()
    }

    /// Lists the running programs once more. A document with a session has no list of them.
    pub(crate) fn list_programs(&mut self, context: &mut Context<'_, Self>) {
        if let Some(programs) = &mut self.programs {
            programs.list_again(Self::list(&self.profiler, context));
            context.notify();
        }
    }

    /// Returns the task that lists the running programs but those that belong to Rustide itself.
    fn list(profiler: &MemoryProfiler, context: &Context<'_, Self>) -> Task<()> {
        let listing = profiler.list_programs(ProcessTree::has_started);
        context.spawn(async move |analysis, task_context| {
            while let Ok(event) = listing.events().recv().await {
                if analysis.update(task_context, |this, event_context| this.take_programs(event, event_context)).is_err() {
                    break;
                }
            }
        })
    }

    /// Takes note of what the listing of the programs has found out.
    fn take_programs(&mut self, event: ProgramListingEvent, context: &mut Context<'_, Self>) {
        let Some(programs) = &mut self.programs else { return };
        programs.take(event);
        let found = TableContent::Programs(Arc::clone(programs.programs()));
        if let Some(table) = self.tables.get_mut(&TableKind::Programs) {
            table.set_content(found);
        }
        self.arrange(TableKind::Programs, context);
    }

    /// Returns the program of the process `process_id`, or that of the selected row.
    ///
    /// # Errors
    ///
    /// Returns why there is no such program.
    pub(crate) fn chosen_program(&self, process_id: Option<u32>) -> Result<ProfiledProgram, String> {
        let programs = self.programs.as_ref().ok_or("This document has a session already.")?.programs();
        let selected = || {
            let RowKey::Program(number) = self.tables.get(&TableKind::Programs)?.selected()? else { return None };
            Some(number)
        };
        let number = process_id.or_else(selected).ok_or("No program is selected.")?;
        programs.get(&number).cloned().ok_or_else(|| "No program with this process number is listed.".to_owned())
    }

    /// Begins the session with `program`, which came to it by `origin` and whose time is that of `clock`.
    pub(crate) fn begin_session(&mut self, program: ProfiledProgram, origin: SessionOrigin, clock: &SessionClock, context: &mut Context<'_, Self>) {
        let watching = (origin == SessionOrigin::Attached).then(|| self.watch(program.clone(), context));
        let memory = self.profiler.begin_session(program, clock);
        let arriving = memory.news();
        let news = context.spawn(async move |analysis, task_context| {
            while let Ok(news) = arriving.recv().await {
                if analysis.update(task_context, |this, news_context| this.take_news(news, news_context)).is_err() {
                    break;
                }
            }
        });
        self.session = Some(ProfiledSession { memory, origin, _news: news, watching });
        self.programs = None;
        self.release_tables(context);
        self.view = None;
        context.notify();
    }

    /// Returns the task that looks from time to time whether `program` has ended.
    fn watch(&self, program: ProfiledProgram, context: &Context<'_, Self>) -> Task<()> {
        let profiler = self.profiler.clone();
        context.spawn(async move |analysis, task_context| {
            loop {
                task_context.background_executor().timer(WATCH_PAUSE).await;
                let (asked, looked_at) = (profiler.clone(), program.clone());
                if task_context.background_executor().spawn(async move { asked.has_ended(&looked_at) }).await {
                    break;
                }
            }
            if analysis.update(task_context, Self::end_program).is_err() {
                tracing::debug!("the document of a program that has ended was closed");
            }
        })
    }

    /// Takes note that the program has ended. Its snapshots stay (MEMPROF-028).
    pub(crate) fn end_program(&mut self, context: &mut Context<'_, Self>) {
        if let Some(session) = &mut self.session {
            session.memory.end_program();
            context.notify();
        }
    }

    /// Lets go of the program, which runs on (MEMPROF-020).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn detach(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_detach()?;
        if let Some(session) = &mut self.session {
            session.memory.detach();
            session.watching = None;
            context.notify();
        }
        Ok(())
    }

    /// Checks that Rustide can let go of the program.
    ///
    /// # Errors
    ///
    /// Returns why it cannot.
    pub(crate) fn check_can_detach(&self) -> Result<(), String> {
        let session = self.session.as_ref().ok_or(NOT_IN_SESSION)?;
        match (session.origin, session.connection()) {
            (SessionOrigin::Debugged, _) => Err("The program is debugged, so the debugger lets go of it.".to_owned()),
            (_, SessionConnection::Ended) => Err("The program has ended.".to_owned()),
            (_, SessionConnection::Detached) => Err("Rustide has let go of the program already.".to_owned()),
            (SessionOrigin::Attached, SessionConnection::Attached) => Ok(()),
        }
    }

    /// Takes `news` of the session.
    fn take_news(&mut self, news: MemorySessionNews, context: &mut Context<'_, Self>) {
        if let Some(session) = &mut self.session {
            session.memory.take_news(news);
            self.follow_session(context);
        }
    }
}

/// The snapshots of the session.
impl MemoryAnalysis {
    /// Returns the snapshots in the order of time (MEMPROF-030).
    pub(crate) fn snapshots(&self) -> &[MemorySnapshot] {
        self.session.as_ref().map_or(&[], |session| session.memory.snapshots())
    }

    /// Returns how many snapshots there are that can be opened and how large they are, or `None` without any (MEMPROF-100).
    pub(crate) fn kept_snapshots_text(&self) -> Option<String> {
        let sizes: Vec<u64> = self.snapshots().iter().filter_map(MemorySnapshot::heap).map(|heap| heap.total().bytes).collect();
        let bytes = group_digits(&sizes.iter().fold(0, |sum: u64, size| sum.saturating_add(*size)).to_string());
        match sizes.len() {
            0 => None,
            1 => Some(format!("1 snapshot, {bytes} bytes of objects")),
            count => Some(format!("{count} snapshots, {bytes} bytes of objects")),
        }
    }

    /// Returns the snapshot `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn snapshot(&self, id: MemorySnapshotId) -> Result<&MemorySnapshot, String> {
        let found = self.session.as_ref().and_then(|session| session.memory.snapshot(id));
        found.ok_or_else(|| sentence(&MemorySessionError::UnknownSnapshot))
    }

    /// Returns the session to change it.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn session_to_change(&mut self) -> Result<&mut MemorySession, String> {
        self.session.as_mut().map(|session| &mut session.memory).ok_or_else(|| NOT_IN_SESSION.to_owned())
    }

    /// Checks that a snapshot can be taken now.
    ///
    /// # Errors
    ///
    /// Returns why not (MEMPROF-037, MEMPROF-039).
    pub(crate) fn check_can_take(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NOT_IN_SESSION)?.memory.check_can_take().map_err(|error| sentence(&error))
    }

    /// Begins to take a snapshot (MEMPROF-032).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible now.
    pub(crate) fn take_snapshot(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session_to_change()?.take_snapshot().map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Ends the work on the snapshot `id` (MEMPROF-035).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or no work on it.
    pub(crate) fn cancel_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.snapshot(id)?;
        if !self.session_to_change()?.cancel_snapshot(id) {
            return Err("The snapshot is not being worked on.".to_owned());
        }
        self.follow_session(context);
        Ok(())
    }

    /// Ends the work on whichever snapshot is worked on, because Rustide exits (MEMPROF-100).
    pub(crate) fn cancel_work(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let worked_on = session.memory.snapshots().iter().find(|snapshot| snapshot.progress().is_some()).map(MemorySnapshot::id);
        if worked_on.is_some_and(|id| session.memory.cancel_snapshot(id)) {
            self.follow_session(context);
        }
    }

    /// Deletes the snapshot `id` and what is shown of it (MEMPROF-038).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot.
    pub(crate) fn delete_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.snapshot(id)?;
        self.session_to_change()?.delete_snapshot(id);
        self.follow_session(context);
        Ok(())
    }

    /// Works out the retained sizes of the snapshot `id` although too little memory was free (MEMPROF-125).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn work_out_retained_sizes(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session_to_change()?.work_out_retained_sizes(id).map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Returns the snapshot whose tile is selected.
    pub(crate) const fn selected_snapshot(&self) -> Option<MemorySnapshotId> {
        self.selected
    }

    /// Selects the tile of the snapshot `id` (MEMPROF-049).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot.
    pub(crate) fn select_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.selected = Some(self.snapshot(id)?.id());
        context.notify();
        Ok(())
    }

    /// Returns the snapshot whose name is being changed.
    pub(crate) const fn renaming(&self) -> Option<MemorySnapshotId> {
        self.renaming
    }

    /// Lets the user change the name of the snapshot `id` in its tile (MEMPROF-031).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot.
    pub(crate) fn begin_rename(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.snapshot(id)?;
        self.renaming = Some(id);
        context.notify();
        Ok(())
    }

    /// Ends changing a name without a change.
    ///
    /// # Errors
    ///
    /// Returns that no name is being changed.
    pub(crate) fn cancel_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.renaming.take().ok_or("No name of a snapshot is being changed.")?;
        context.notify();
        Ok(())
    }

    /// Gives the snapshot `id` the name `name` (MEMPROF-031).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot.
    pub(crate) fn rename_snapshot(&mut self, id: MemorySnapshotId, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session_to_change()?.rename_snapshot(id, name).map_err(|error| sentence(&error))?;
        self.renaming = self.renaming.filter(|renaming| *renaming != id);
        context.notify();
        Ok(())
    }
}

/// The comparison of two snapshots, and what is open of one.
impl MemoryAnalysis {
    /// Returns whether the box of the snapshot `id` is checked.
    pub(crate) fn is_chosen(&self, id: MemorySnapshotId) -> bool {
        self.chosen.contains(&id)
    }

    /// Returns the two chosen snapshots, the older one first, once there are two (MEMPROF-040).
    pub(crate) fn chosen_pair(&self) -> Option<[&MemorySnapshot; 2]> {
        let [first, second] = <[MemorySnapshotId; 2]>::try_from(self.chosen.as_slice()).ok()?;
        // A later snapshot has a larger number.
        Some([self.snapshot(first.min(second)).ok()?, self.snapshot(first.max(second)).ok()?])
    }

    /// Checks the box of the snapshot `id`, or takes that back. A third one takes the place of the one that was checked first (MEMPROF-040).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or that it cannot be opened yet.
    pub(crate) fn choose_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_heap(id)?;
        if self.chosen.contains(&id) {
            self.chosen.retain(|chosen| *chosen != id);
        } else {
            if self.chosen.len() >= 2 {
                self.chosen.remove(0);
            }
            self.chosen.push(id);
        }
        context.notify();
        Ok(())
    }

    /// Checks that two snapshots are chosen, and returns them.
    ///
    /// # Errors
    ///
    /// Returns that they are not.
    pub(crate) fn check_can_compare(&self) -> Result<[MemorySnapshotId; 2], String> {
        self.chosen_pair().map(|pair| pair.map(MemorySnapshot::id)).ok_or_else(|| "Two snapshots have to be chosen for a comparison.".to_owned())
    }

    /// Begins to compare the two chosen snapshots, and shows that (MEMPROF-041).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn compare(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let [before, after] = self.check_can_compare()?;
        self.session_to_change()?.compare(before, after).map_err(|error| sentence(&error))?;
        self.replace_table(TableKind::Comparison, None, context);
        self.view = Some(ProfilerView::Table(TableKind::Comparison));
        context.notify();
        Ok(())
    }

    /// Checks that there is anything to clear.
    ///
    /// # Errors
    ///
    /// Returns that there is nothing.
    pub(crate) fn check_can_clear(&self) -> Result<(), String> {
        let is_empty = self.chosen.is_empty() && self.comparison().is_none();
        if is_empty { Err("No snapshot is chosen for a comparison.".to_owned()) } else { Ok(()) }
    }

    /// Takes back which snapshots are chosen, and ends the comparison (MEMPROF-040).
    ///
    /// # Errors
    ///
    /// Returns that there is nothing to clear.
    pub(crate) fn clear_comparison(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_clear()?;
        self.chosen.clear();
        self.session_to_change()?.clear_comparison();
        self.follow_session(context);
        Ok(())
    }

    /// Returns the comparison of the session.
    fn comparison(&self) -> Option<&MemoryComparison> {
        self.session.as_ref()?.memory.comparison()
    }

    /// Returns the snapshot whose types and objects are shown.
    pub(crate) const fn opened(&self) -> Option<MemorySnapshotId> {
        self.opened
    }

    /// Returns the heap of the snapshot `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or that it cannot be opened.
    fn open_heap(&self, id: MemorySnapshotId) -> Result<KeptHeap, String> {
        self.snapshot(id)?.heap().cloned().ok_or_else(|| sentence(&MemorySessionError::NotOpen))
    }

    /// Shows the types of the snapshot `id` (MEMPROF-030, MEMPROF-050).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or that it cannot be opened yet.
    pub(crate) fn open_snapshot(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        let heap = self.open_heap(id)?;
        if self.opened != Some(id) {
            self.opened = Some(id);
            self.object = None;
            self.replace_table(TableKind::Objects, None, context);
            self.replace_table(TableKind::Types, Some(ShownTable::new(TableContent::Types(heap))), context);
            self.arrange(TableKind::Types, context);
        }
        self.view = Some(ProfilerView::Table(TableKind::Types));
        context.notify();
        Ok(())
    }

    /// Shows the objects of the type in the row `row`, or in the selected one. In a comparison `side` says of which snapshot, and without it that is the newer
    /// one that has any (MEMPROF-042, MEMPROF-052).
    ///
    /// # Errors
    ///
    /// Returns that the row is of no type, or that the snapshot has no objects of it.
    pub(crate) fn open_type(&mut self, row: Option<&str>, side: Option<ComparisonSide>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let table = self.table().ok_or("No table is in view.")?;
        let key = match row {
            Some(name) => RowKey::from_text(name).filter(|key| table.rows().position(*key).is_some()).ok_or_else(|| format!("The table has no row {name}."))?,
            None => table.selected().ok_or("No type is selected.")?,
        };
        let (id, kind) = match (table.content(), key) {
            (TableContent::Types(_), RowKey::Type(number)) => (self.opened.ok_or("No snapshot is open.")?, TypeNumber::new(number)),
            (TableContent::Comparison { types, .. }, RowKey::Compared(number)) => {
                let compared = types.get(to_place(number)).ok_or("The row is of no type.")?;
                let comparison = self.comparison().ok_or("There is no comparison.")?;
                let is_after = side.map_or(compared.after.object_count > 0, |chosen| chosen == ComparisonSide::After);
                let (id, kind, total) = if is_after {
                    (comparison.after(), compared.type_after, compared.after)
                } else {
                    (comparison.before(), compared.type_before, compared.before)
                };
                (id, kind.filter(|_| total.object_count > 0).ok_or("That snapshot has no objects of the type.")?)
            }
            _ => return Err("The row is of no type.".to_owned()),
        };
        let heap = self.open_heap(id)?;
        self.open_snapshot(id, context)?;
        self.replace_table(TableKind::Objects, Some(ShownTable::new(TableContent::Objects(heap, kind))), context);
        self.view = Some(ProfilerView::Table(TableKind::Objects));
        self.arrange(TableKind::Objects, context);
        Ok(())
    }

    /// Returns the type in the row `row` of the types of the open snapshot, or in the selected one (MEMPROF-052).
    ///
    /// # Errors
    ///
    /// Returns that there is no type there.
    pub(crate) fn type_in_row(&self, row: Option<&str>) -> Result<TypeText, String> {
        let table = self.table().ok_or("No table is in view.")?;
        let TableContent::Types(heap) = table.content() else { return Err("The types of a snapshot are not in view.".to_owned()) };
        let key = match row {
            Some(name) => RowKey::from_text(name).filter(|key| table.rows().position(*key).is_some()).ok_or_else(|| format!("The table has no row {name}."))?,
            None => table.selected().ok_or("No type is selected.")?,
        };
        let RowKey::Type(number) = key else { return Err("The row is of no type.".to_owned()) };
        Ok(TypeText::of(heap, TypeNumber::new(number)))
    }

    /// Checks that there is anything to show in `view`.
    ///
    /// # Errors
    ///
    /// Returns what is missing.
    pub(crate) fn check_can_show(&self, view: ProfilerView) -> Result<(), String> {
        let (is_there, missing) = match view {
            ProfilerView::Table(TableKind::Programs) => (self.programs.is_some(), "No list of running programs is shown."),
            ProfilerView::Table(TableKind::Types) => (self.tables.contains_key(&TableKind::Types), "No snapshot is open."),
            ProfilerView::Table(TableKind::Objects) => (self.tables.contains_key(&TableKind::Objects), "No type was opened."),
            ProfilerView::Table(TableKind::Comparison) => (self.comparison().is_some(), "No snapshots were compared."),
            ProfilerView::WhatHoldsIt => (self.object.is_some(), "No object was opened."),
        };
        if is_there { Ok(()) } else { Err(missing.to_owned()) }
    }

    /// Shows `view` as the user left it.
    ///
    /// # Errors
    ///
    /// Returns that there is nothing to show in it.
    pub(crate) fn show(&mut self, view: ProfilerView, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_show(view)?;
        self.view = Some(view);
        context.notify();
        Ok(())
    }

    /// Returns the view that is shown.
    pub(crate) const fn view(&self) -> Option<ProfilerView> {
        self.view
    }

    /// Lets the document show what the session has now, after a snapshot, its retained sizes or a comparison came or went.
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = &self.session else { return };
        let memory = &session.memory;
        self.chosen.retain(|id| memory.snapshot(*id).is_some());
        self.renaming = self.renaming.filter(|id| memory.snapshot(*id).is_some());
        // A later snapshot has a larger number, so this is the one behind the selected one when that is gone.
        let ids = || memory.snapshots().iter().map(MemorySnapshot::id);
        self.selected = self.selected.and_then(|id| ids().find(|other| *other >= id).or_else(|| ids().next_back()));
        let heap = self.opened.and_then(|id| memory.snapshot(id)).and_then(MemorySnapshot::heap).cloned();
        let comparison = memory.comparison();
        let has_comparison = comparison.is_some();
        let compared = comparison.and_then(|known| {
            let MemoryComparisonState::Finished(types) = known.state() else { return None };
            let heap_of = |id| memory.snapshot(id).and_then(MemorySnapshot::heap).cloned();
            Some(TableContent::Comparison { before: heap_of(known.before())?, after: heap_of(known.after())?, types: Arc::clone(types) })
        });
        match (compared, self.tables.contains_key(&TableKind::Comparison)) {
            (Some(finished), false) => {
                self.replace_table(TableKind::Comparison, Some(ShownTable::new(finished)), context);
                self.arrange(TableKind::Comparison, context);
            }
            (None, true) => self.replace_table(TableKind::Comparison, None, context),
            _ => {}
        }
        if let Some(known) = heap {
            self.take_retained_sizes(&known, context);
        } else {
            self.opened = None;
            self.object = None;
            self.replace_table(TableKind::Types, None, context);
            self.replace_table(TableKind::Objects, None, context);
        }
        let is_gone = match self.view {
            Some(ProfilerView::Table(TableKind::Comparison)) => !has_comparison,
            Some(ProfilerView::Table(kind)) => !self.tables.contains_key(&kind),
            Some(ProfilerView::WhatHoldsIt) => self.object.is_none(),
            None => false,
        };
        if is_gone {
            self.view = self.opened.map(|_| ProfilerView::Table(TableKind::Types));
        }
        context.notify();
    }

    /// Gives the tables and the object of the open snapshot its heap as it is now, `heap`, when that knows the retained sizes and they do not (MEMPROF-034).
    fn take_retained_sizes(&mut self, heap: &KeptHeap, context: &mut Context<'_, Self>) {
        if heap.type_retained_sizes().is_none() {
            return;
        }
        for kind in [TableKind::Types, TableKind::Objects] {
            let Some(table) = self.tables.get_mut(&kind) else { continue };
            let (old, complete) = match table.content() {
                TableContent::Types(old) => (old, TableContent::Types(heap.clone())),
                TableContent::Objects(old, number) => (old, TableContent::Objects(heap.clone(), *number)),
                TableContent::Programs(_) | TableContent::Comparison { .. } => continue,
            };
            if old.type_retained_sizes().is_none() {
                table.set_content(complete);
                self.arrange(kind, context);
            }
        }
        if let Some(object) = &mut self.object {
            object.take_heap(heap);
            self.search_holders(context);
        }
    }

    /// Returns what the view shows, in one line (MEMPROF-003, MEMPROF-051).
    pub(crate) fn line(&self) -> Option<String> {
        self.session.as_ref()?;
        let name = |id| self.snapshot(id).map_or_default(|known| known.name().to_owned());
        Some(match (self.view, self.opened) {
            (Some(ProfilerView::Table(TableKind::Types)), Some(id)) => format!(
                "All objects of {} by type. Retained Bytes is at least what would be freed if all objects of the type were gone: what several of them hold only together is not counted.",
                name(id)
            ),
            (Some(ProfilerView::Table(TableKind::Objects)), Some(id)) => {
                format!("The objects of the type {} in {}.", self.opened_type().unwrap_or_default(), name(id))
            }
            (Some(ProfilerView::WhatHoldsIt), Some(id)) => {
                let shown = self.object.as_ref()?;
                let type_name = shown.type_text(shown.object()).map_or_default(|text| text.full_name);
                format!("What holds the object {} of the type {type_name} in {}.", shown.address_text(shown.object()), name(id))
            }
            (Some(ProfilerView::Table(TableKind::Comparison)), _) => {
                let comparison = self.comparison()?;
                let (before, after) = (name(comparison.before()), name(comparison.after()));
                match comparison.state() {
                    MemoryComparisonState::Working => format!("{before} and {after} are being compared..."),
                    MemoryComparisonState::Finished(_) => format!("What has changed from {before} to {after}, by type."),
                    MemoryComparisonState::Failed(error) => format!("{before} and {after} could not be compared. {}", sentence(error)),
                }
            }
            _ if self.snapshots().is_empty() => "Take a snapshot to see which objects are in the memory of the program.".to_owned(),
            _ => "Click the name of a snapshot to see its types, or check the boxes of two to compare them.".to_owned(),
        })
    }

    /// Returns the name of the type whose objects are shown, with its namespaces.
    fn opened_type(&self) -> Option<String> {
        let TableContent::Objects(heap, kind) = self.tables.get(&TableKind::Objects)?.content() else { return None };
        Some(TypeText::of(heap, *kind).full_name)
    }

    /// Returns what the view is about as state (MEMPROF-141).
    fn subject_state(&self) -> Value {
        match self.view {
            Some(ProfilerView::Table(TableKind::Types)) => json!({ "snapshot": self.opened.map(MemorySnapshotId::get) }),
            Some(ProfilerView::Table(TableKind::Objects)) => {
                json!({ "snapshot": self.opened.map(MemorySnapshotId::get), "type": self.opened_type() })
            }
            Some(ProfilerView::Table(TableKind::Comparison)) => {
                json!(self.comparison().map(|known| json!({ "before": known.before().get(), "after": known.after().get() })))
            }
            Some(ProfilerView::WhatHoldsIt) => self.object.as_ref().map_or(Value::Null, |object| object.subject_state(self.opened.map(MemorySnapshotId::get))),
            Some(ProfilerView::Table(TableKind::Programs)) | None => Value::Null,
        }
    }

    /// Returns the snapshots as state.
    fn snapshots_state(&self) -> Value {
        let snapshots = self.snapshots();
        let states = snapshots.iter().enumerate().map(|(place, snapshot)| {
            let id = snapshot.id();
            let marks = SnapshotMarks { is_chosen: self.is_chosen(id), is_renaming: self.renaming == Some(id), is_selected: self.selected == Some(id) };
            snapshot_state(snapshot, sizes_before(snapshots, place), marks)
        });
        states.collect()
    }

    /// Returns the comparison as state.
    fn comparison_state(&self) -> Value {
        let Some(comparison) = self.comparison() else { return Value::Null };
        let (state, problem) = match comparison.state() {
            MemoryComparisonState::Working => ("working", None),
            MemoryComparisonState::Finished(_) => ("finished", None),
            MemoryComparisonState::Failed(error) => ("failed", Some(sentence(error))),
        };
        json!({ "before": comparison.before().get(), "after": comparison.after().get(), "state": state, "problem": problem })
    }
}

/// The object that was opened, and what holds it.
impl MemoryAnalysis {
    /// Returns the object that was opened.
    pub(crate) const fn object(&self) -> Option<&ShownObject> {
        self.object.as_ref()
    }

    /// Shows what holds the object in the row or box `row`, or in the selected one (MEMPROF-055, MEMPROF-056, MEMPROF-059).
    ///
    /// # Errors
    ///
    /// Returns that there is no object there.
    pub(crate) fn open_object(&mut self, row: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (heap, object) = if self.view == Some(ProfilerView::WhatHoldsIt) {
            let shown = self.object.as_ref().ok_or("No object was opened.")?;
            let selected = shown.selected().text();
            (shown.heap().clone(), shown.find_box(row.unwrap_or(&selected))?.1)
        } else {
            let table = self.table().ok_or("No table is in view.")?;
            let TableContent::Objects(heap, _) = table.content() else { return Err("The table in view has no objects.".to_owned()) };
            let key = match row {
                Some(name) => {
                    RowKey::from_text(name).filter(|key| table.rows().position(*key).is_some()).ok_or_else(|| format!("The table has no row {name}."))?
                }
                None => table.selected().ok_or("No object is selected.")?,
            };
            let RowKey::Object(number) = key else { return Err("The row is of no object.".to_owned()) };
            (heap.clone(), ObjectNumber::new(number))
        };
        self.object = Some(ShownObject::new(heap, object));
        self.view = Some(ProfilerView::WhatHoldsIt);
        self.search_holders(context);
        context.notify();
        Ok(())
    }

    /// Shows more of the objects that were left out in the middle of the stretch that commands call `stretch`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such stretch in view, or that none are left out.
    pub(crate) fn show_left_out(&mut self, stretch: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_shows_object()?;
        self.object.as_mut().ok_or("No object was opened.")?.show_left_out(stretch)?;
        context.notify();
        Ok(())
    }

    /// Checks that What Holds It is in view.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    fn check_shows_object(&self) -> Result<(), String> {
        if self.view == Some(ProfilerView::WhatHoldsIt) { Ok(()) } else { Err("What Holds It is not in view.".to_owned()) }
    }

    /// Searches in the background for what holds the object, if that is not known and can be found now. The search ends when the object is no longer shown.
    fn search_holders(&mut self, context: &mut Context<'_, Self>) {
        let Some(object) = &mut self.object else { return };
        let Some(request) = object.request() else { return };
        let progress = Arc::clone(&request.progress);
        let searching = context.background_spawn(async move { request.search() });
        let task = context.spawn(async move |analysis, task_context| {
            let found = searching.await;
            let is_open = analysis.update(task_context, |this, found_context| {
                // Another object would have ended this task.
                if let Some(shown) = &mut this.object {
                    shown.finish(found);
                    found_context.notify();
                }
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while Rustide looked for what holds an object");
            }
        });
        object.begin(progress, task);
    }
}

/// The table in view.
impl MemoryAnalysis {
    /// Returns which table is in view.
    const fn table_kind(&self) -> Option<TableKind> {
        match self.view {
            Some(ProfilerView::Table(kind)) => Some(kind),
            Some(ProfilerView::WhatHoldsIt) | None => None,
        }
    }

    /// Returns the table in view.
    pub(crate) fn table(&self) -> Option<&ShownTable> {
        self.tables.get(&self.table_kind()?)
    }

    /// Returns which row of the table in view is selected.
    pub(crate) fn selection(&self) -> &ListSelection<TableRows> {
        self.table().map_or(&self.no_selection, ShownTable::selection)
    }

    /// Changes the table in view by `change`, and works its rows out anew.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn change_table(&mut self, change: impl FnOnce(&mut ShownTable), context: &mut Context<'_, Self>) -> Result<(), String> {
        let kind = self.table_kind().ok_or("No table is in view.")?;
        let table = self.tables.get_mut(&kind).ok_or("No table is in view.")?;
        change(table);
        self.arrange(kind, context);
        Ok(())
    }

    /// Lists only the rows of the table in view that match `text` (MEMPROF-062).
    ///
    /// # Errors
    ///
    /// Returns that there is no table.
    pub(crate) fn filter(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_table(|table| table.set_filter(text), context)
    }

    /// Sorts the table in view by its column `column` in `direction`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column.
    pub(crate) fn sort(&mut self, column: &str, direction: SortDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let known = self.table_kind().and_then(|kind| kind.column(column)).ok_or_else(|| format!("The table in view has no column {column}."))?;
        self.change_table(|table| table.set_sorting(ColumnSorting { column: known.id(), direction }), context)
    }

    /// Selects the row of the table in view that commands call `row`, or the box of that name in What Holds It.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row or box.
    pub(crate) fn select_row(&mut self, row: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.check_shows_object().is_ok() {
            self.object.as_mut().ok_or("No object was opened.")?.select(row)?;
        } else {
            let key = RowKey::from_text(row).ok_or_else(|| format!("The table has no row {row}."))?;
            let kind = self.table_kind().ok_or("No table is in view.")?;
            self.tables.get_mut(&kind).ok_or("No table is in view.")?.select(key, context)?;
        }
        context.notify();
        Ok(())
    }

    /// Works out the rows of the table `kind` in the background. The work on them that went on is canceled (MEMPROF-130).
    fn arrange(&mut self, kind: TableKind, context: &mut Context<'_, Self>) {
        let Some(table) = self.tables.get_mut(&kind) else { return };
        let request = table.request();
        let (progress, executor) = (request.progress(), context.background_executor().clone());
        let arranging = context.background_spawn(async move { request.arrange().map(|rows| BackgroundDrop::new(rows, executor)) });
        let task = context.spawn(async move |analysis, task_context| {
            let outcome = arranging.await;
            if outcome.as_ref().is_err_and(|error| *error == MemoryQueryError::from(HeapSnapshotError::Canceled)) {
                return;
            }
            let is_open = analysis.update(task_context, |this, rows_context| {
                let Some(arranged) = this.tables.get_mut(&kind) else { return };
                this.last_revision = this.last_revision.saturating_add(1);
                match outcome.map(|mut rows| rows.take()) {
                    Ok(Some(rows)) => arranged.finish(rows, this.last_revision, rows_context),
                    Ok(None) => {}
                    Err(error) => arranged.fail(&error, this.last_revision, rows_context),
                }
                rows_context.notify();
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while its rows were worked out");
            }
        });
        table.begin(progress, task);
        context.notify();
    }

    /// Returns the snapshots' part of the width that they share with the view beside them.
    pub(crate) const fn snapshots_share(&self) -> f32 {
        self.snapshots_share
    }

    /// Gives the snapshots `share` of that width (MEMPROF-003).
    pub(crate) fn set_snapshots_share(&mut self, share: f32, context: &mut Context<'_, Self>) {
        self.snapshots_share = share;
        context.notify();
    }

    /// Returns what a person sees of the document but the rows of its table (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let refusal = self.session.as_ref().map(ProfiledSession::take_refusal);
        json!({
            "document": self.path.to_string_lossy(),
            "title": self.title(),
            "message": self.session.is_none().then_some(NO_SESSION),
            "programs": self.programs.as_ref().map(ProgramList::state),
            "session": self.session.as_ref().map(ProfiledSession::state),
            "takeSnapshot": refusal.map(|reason| json!({ "isEnabled": reason.is_none(), "reason": reason })),
            "snapshots": self.snapshots_state(),
            "comparison": self.comparison_state(),
            "snapshotsShare": share_number(self.snapshots_share),
            "view": self.view.map(ProfilerView::name),
            "subject": self.subject_state(),
            "line": self.line(),
            "table": self.table().map(ShownTable::state),
            "holding": self.shown_object().map(ShownObject::state),
        })
    }

    /// Returns the object that was opened while What Holds It is in view.
    fn shown_object(&self) -> Option<&ShownObject> {
        self.object.as_ref().filter(|_| self.check_shows_object().is_ok())
    }

    /// Returns `part` of the rows of the table in view, or of the paths in What Holds It (MEMPROF-141).
    pub(crate) fn rows_state(&self, part: StatePart) -> Value {
        if let Some(object) = self.shown_object() {
            return object.rows_state(part);
        }
        let Some(table) = self.table() else { return Value::Null };
        let rows = table.rows();
        let positions = (0..rows.row_count()).skip(part.start()).take(part.count());
        let shown = part.read_items(positions.filter_map(|position| rows.state_at(position)));
        let selected = table.selected().map(RowKey::text);
        json!({ "table": table.kind().name(), "rows": shown, "firstRow": part.start(), "rowCount": rows.row_count(), "selectedRow": selected })
    }
}
