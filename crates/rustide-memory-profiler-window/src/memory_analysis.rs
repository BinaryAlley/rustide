//! The [`MemoryAnalysis`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, Context, Task};
use rustide_platform::ProcessTree;
use rustide_process_diagnostics::SessionClock;
use rustide_user_interface::{ActiveTheme, ListSelection, StatusMessage};
use rustide_workspace::{
    KeptHeap, MemoryComparison, MemoryComparisonState, MemoryProfiler, MemorySession, MemorySessionError, MemorySessionNews, MemorySnapshot,
    MemorySnapshotError, MemorySnapshotId, ObjectSums, ProfiledProgram, ProgramListingEvent, StoredSnapshot,
};

use crate::{
    allocation_table::AllocationTable,
    analysis_views::comparison_block,
    background_work::BackgroundWork,
    condition_form::ConditionForm,
    dominator_chart::ChartForm,
    following_setting::apply_following,
    memory_graph::MemoryGraph,
    numbers::size_text,
    profiled_session::{ProfiledSession, SessionConnection, SessionOrigin, sentence},
    profiler_view::ProfilerView,
    program_list::ProgramList,
    recording_setting::apply_recording,
    shown_table::ShownTable,
    storage_settings::apply_storage,
    table_content::TableContent,
    table_kind::TableKind,
    table_menu::TableMenu,
    table_rows::{RowKey, TableRows},
    trail::Trail,
    trail_block::{Subject, TrailBlock},
};

/// What the tab says without a session, and to an agent that may not read which program is profiled (MEMPROF-143).
pub(crate) const TITLE: &str = "Memory Profiler";

/// What a document says while there is no session (MEMPROF-004).
pub(crate) const NO_SESSION: &str = "No program is being profiled. Choose a running .NET program to attach to.";

/// Begins to take a snapshot of one of the two kinds.
pub(crate) type TakeSnapshot = fn(&mut MemoryAnalysis, &mut Context<'_, MemoryAnalysis>) -> Result<(), String>;

/// Why a command for a session does nothing without one.
const NOT_IN_SESSION: &str = "There is no session.";

/// How often Rustide looks whether a program that it attached to has ended (MEMPROF-028).
const WATCH_PAUSE: Duration = Duration::from_secs(2);

/// What one document of the Memory Profiler is about: a memory session, or the choice of a program for one. It knows nothing of windows.
#[derive(Debug)]
pub(crate) struct MemoryAnalysis {
    /// The identifier of its document.
    pub(crate) path: PathBuf,
    /// The profiler.
    pub(crate) profiler: MemoryProfiler,
    /// The running programs, until one is chosen.
    pub(crate) programs: Option<ProgramList>,
    /// The kept snapshots of earlier sessions, for a document without one (MEMPROF-101).
    pub(crate) kept: Vec<StoredSnapshot>,
    /// The task that lists them.
    pub(crate) listing_kept: Option<Task<()>>,
    /// What stands in place of a session while its snapshot is read from a file, or why it could not be.
    pub(crate) file_text: Option<String>,
    /// The work that reads a file.
    pub(crate) reading: Option<BackgroundWork>,
    /// Whether the first snapshot opens as soon as it can, because the user has opened its dump (MEMPROF-104).
    pub(crate) opens_first: bool,
    /// The session, once there is one.
    pub(crate) session: Option<ProfiledSession>,
    /// The snapshots that are chosen for a comparison, at most two, the one that was chosen first at the beginning (MEMPROF-040).
    pub(crate) chosen: Vec<MemorySnapshotId>,
    /// What the dialog Snapshot on Condition holds while it is open (MEMPROF-026).
    pub(crate) condition_form: Option<ConditionForm>,
    /// The snapshot whose name is being changed.
    pub(crate) renaming: Option<MemorySnapshotId>,
    /// The snapshot whose tile is selected (MEMPROF-049).
    pub(crate) selected: Option<MemorySnapshotId>,
    /// The snapshot that was opened last.
    pub(crate) opened: Option<MemorySnapshotId>,
    /// What is shown, and how the user came to it (MEMPROF-060).
    pub(crate) trail: Trail,
    /// The work on the objects that are to be opened.
    pub(crate) opening: Option<BackgroundWork>,
    /// Why objects were not opened, until something else is.
    pub(crate) notice: Option<String>,
    /// The open menu above the table or in the bar of the session.
    pub(crate) menu: Option<TableMenu>,
    /// The selection while no table is in view.
    pub(crate) no_selection: ListSelection<TableRows>,
    /// The selection while no allocations are in view.
    pub(crate) no_allocation_choice: ListSelection<AllocationTable>,
    /// The number of the rows that were worked out last.
    pub(crate) last_revision: u64,
    /// The trail's part of the width that it shares with the view beside it (MEMPROF-003).
    pub(crate) snapshots_share: f32,
    /// How the chart of the dominators is drawn (MEMPROF-071).
    pub(crate) chart_form: ChartForm,
    /// The part of the width of Dominators that the chart has (MEMPROF-070).
    pub(crate) chart_share: f32,
    /// The part of the width of Similar Retention that the groups have (MEMPROF-075).
    pub(crate) groups_share: f32,
    /// The part of the room that the list of the allocations has (MEMPROF-092).
    pub(crate) allocations_share: f32,
}

/// The document and its session.
impl MemoryAnalysis {
    /// Creates the analysis of the document `path`, without a session, and lists the running programs that `profiler` finds.
    pub(crate) fn new(path: PathBuf, profiler: MemoryProfiler, context: &mut Context<'_, Self>) -> Self {
        context.on_release(Self::release_tables).detach();
        let programs = ProgramList::new(Self::list(&profiler, context));
        let mut block = TrailBlock::new(Subject::Programs, String::new(), None, ProfilerView::Table(TableKind::Programs));
        block.tables.insert(TableKind::Programs, ShownTable::new(TableContent::Programs(Arc::clone(programs.programs()))));
        let mut trail = Trail::default();
        trail.open(None, block);
        let metrics = ActiveTheme::of(context).metrics;
        let mut analysis = Self {
            path,
            profiler,
            kept: Vec::new(),
            listing_kept: None,
            file_text: None,
            reading: None,
            opens_first: false,
            programs: Some(programs),
            session: None,
            chosen: Vec::new(),
            condition_form: None,
            renaming: None,
            selected: None,
            opened: None,
            trail,
            opening: None,
            notice: None,
            menu: None,
            no_selection: ListSelection::default(),
            no_allocation_choice: ListSelection::default(),
            last_revision: 0,
            snapshots_share: metrics.memory_profiler_snapshots_fraction,
            chart_form: ChartForm::default(),
            chart_share: metrics.memory_profiler_chart_fraction,
            groups_share: metrics.memory_profiler_groups_fraction,
            allocations_share: metrics.memory_profiler_chart_fraction,
        };
        analysis.list_kept(context);
        analysis
    }

    /// Lets go of all tables, because the document was closed or began something else.
    pub(crate) fn release_tables(&mut self, app: &mut App) {
        self.opening = None;
        self.release_allocations(app);
        self.close_condition_form(app);
        for block in mem::take(&mut self.trail).into_blocks() {
            block.release(app);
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
            self.list_kept(context);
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
        let Some(id) = self.trail.present_id() else { return };
        if let Some(table) = self.trail.present_mut().and_then(|block| block.tables.get_mut(&TableKind::Programs)) {
            table.set_content(found);
        }
        self.arrange((id, TableKind::Programs), context);
    }

    /// Returns the program of the process `process_id`, or that of the selected row.
    ///
    /// # Errors
    ///
    /// Returns why there is no such program.
    pub(crate) fn chosen_program(&self, process_id: Option<u32>) -> Result<ProfiledProgram, String> {
        let programs = self.programs.as_ref().ok_or("This document has a session already.")?.programs();
        let selected = || {
            let RowKey::Program(number) = self.table()?.selected()? else { return None };
            Some(number)
        };
        let number = process_id.or_else(selected).ok_or("No program is selected.")?;
        programs.get(&number).cloned().ok_or_else(|| "No program with this process number is listed.".to_owned())
    }

    /// Begins the session with `program`, which came to it by `origin` and whose time is that of `clock`.
    pub(crate) fn begin_session(&mut self, program: ProfiledProgram, origin: SessionOrigin, clock: &SessionClock, context: &mut Context<'_, Self>) {
        let watching = (origin == SessionOrigin::Attached).then(|| self.watch(program.clone(), context));
        apply_recording(&self.profiler, context);
        let memory = self.profiler.begin_session(program, clock);
        self.follow_memory(memory, origin, watching, context);
    }

    /// Makes `memory` the session, whose program came to it by `origin` and is looked at by `watching`, and follows its news.
    pub(crate) fn follow_memory(&mut self, memory: MemorySession, origin: SessionOrigin, watching: Option<Task<()>>, context: &mut Context<'_, Self>) {
        let arriving = memory.news();
        let news = context.spawn(async move |analysis, task_context| {
            while let Ok(news) = arriving.recv().await {
                if analysis.update(task_context, |this, news_context| this.take_news(news, news_context)).is_err() {
                    break;
                }
            }
        });
        let measuring = Self::measure(&memory, context);
        let graph = measuring.is_some().then(MemoryGraph::new);
        self.session = Some(ProfiledSession { memory, origin, _news: news, watching, graph, measuring, condition: None, allocations: None });
        self.programs = None;
        self.release_tables(context);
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
            session.stop_measuring();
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
            session.stop_measuring();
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
            (SessionOrigin::File, _) => Err("The snapshot comes from a file, so there is no program to let go of.".to_owned()),
            (SessionOrigin::Debugged, _) => Err("The program is debugged, so the debugger lets go of it.".to_owned()),
            (_, SessionConnection::Ended) => Err("The program has ended.".to_owned()),
            (_, SessionConnection::Detached) => Err("Rustide has let go of the program already.".to_owned()),
            (SessionOrigin::Attached, SessionConnection::Attached) => Ok(()),
        }
    }

    /// Takes `news` of the session.
    fn take_news(&mut self, news: MemorySessionNews, context: &mut Context<'_, Self>) {
        let Some(session) = &mut self.session else { return };
        let unkept_before = unkept(&session.memory).count();
        session.memory.take_news(news);
        if let Some(error) = unkept(&session.memory).nth(unkept_before) {
            let text = format!("The snapshot is only in memory and goes when its document is closed. {}", sentence(error));
            StatusMessage::set(context, text);
        }
        self.follow_session(context);
    }
}

/// Returns why snapshots of `memory` could not be kept in a file, for each of which that is so (MEMPROF-153).
fn unkept(memory: &MemorySession) -> impl Iterator<Item = &MemorySnapshotError> {
    memory.snapshots().iter().filter_map(MemorySnapshot::storage_error)
}

/// The snapshots of the session.
impl MemoryAnalysis {
    /// Returns the snapshots in the order of time (MEMPROF-030).
    pub(crate) fn snapshots(&self) -> &[MemorySnapshot] {
        self.session.as_ref().map_or(&[], |session| session.memory.snapshots())
    }

    /// Returns how many snapshots there are that can be opened but are in no file, so that closing loses them, and how large they are, or `None` without any
    /// (MEMPROF-100).
    pub(crate) fn kept_snapshots_text(&self) -> Option<String> {
        let sizes: Vec<u64> =
            self.snapshots().iter().filter(|snapshot| !snapshot.is_in_file()).filter_map(MemorySnapshot::heap).map(|heap| heap.total().bytes).collect();
        let size = size_text(sizes.iter().fold(0, |sum: u64, size| sum.saturating_add(*size)));
        match sizes.len() {
            0 => None,
            1 => Some(format!("1 snapshot, {size} of objects")),
            count => Some(format!("{count} snapshots, {size} of objects")),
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
        apply_storage(&self.profiler, context);
        apply_following(&self.profiler, context);
        self.session_to_change()?.take_snapshot().map_err(|error| sentence(&error))?;
        self.menu = None;
        self.note_snapshot_for_condition();
        context.notify();
        Ok(())
    }

    /// Begins to take a snapshot with the texts and values of the program (MEMPROF-106).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible now.
    pub(crate) fn take_snapshot_with_contents(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        apply_storage(&self.profiler, context);
        self.session_to_change()?.take_snapshot_with_contents().map_err(|error| sentence(&error))?;
        self.menu = None;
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

    /// Lets the user change the name of the snapshot `id` in its tile, which is on the page of the session (MEMPROF-017, MEMPROF-031).
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot.
    pub(crate) fn begin_rename(&mut self, id: MemorySnapshotId, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.snapshot(id)?;
        self.renaming = Some(id);
        if !self.is_page_shown() {
            self.show_session(context)?;
        }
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

/// The comparison of two snapshots.
impl MemoryAnalysis {
    /// Returns the heap of the snapshot `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such snapshot, or that it cannot be opened.
    pub(crate) fn open_heap(&self, id: MemorySnapshotId) -> Result<KeptHeap, String> {
        self.snapshot(id)?.heap().cloned().ok_or_else(|| sentence(&MemorySessionError::NotOpen))
    }

    /// Returns whether the box of the snapshot `id` is checked.
    pub(crate) fn is_chosen(&self, id: MemorySnapshotId) -> bool {
        self.chosen.contains(&id)
    }

    /// Returns the two chosen snapshots, the older one first, once there are two (MEMPROF-040).
    pub(crate) fn chosen_pair(&self) -> Option<[&MemorySnapshot; 2]> {
        let [first, second] = <[MemorySnapshotId; 2]>::try_from(self.chosen.as_slice()).ok()?;
        let (first, second) = (self.snapshot(first).ok()?, self.snapshot(second).ok()?);
        // A later snapshot of the session has a larger number, but one from a file can have been taken before.
        let has_opened = first.is_opened() || second.is_opened();
        let is_in_order = if has_opened { (first.taken_at(), first.id()) < (second.taken_at(), second.id()) } else { first.id() < second.id() };
        Some(if is_in_order { [first, second] } else { [second, first] })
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
    pub(crate) fn comparison(&self) -> Option<&MemoryComparison> {
        self.session.as_ref()?.memory.comparison()
    }

    /// Returns how many bytes of the two chosen snapshots have survived, are new and are dead, which the comparison of just these two knows (MEMPROF-046).
    ///
    /// # Errors
    ///
    /// Returns why that is not known, as a sentence.
    pub(crate) fn chosen_sums(&self) -> Result<ObjectSums, String> {
        let [before, after] = self.check_can_compare()?;
        let of_these = self.comparison().filter(|comparison| (comparison.before(), comparison.after()) == (before, after));
        let comparison = of_these.ok_or("Compare the snapshots to see which of them survived.")?;
        match comparison.state() {
            MemoryComparisonState::Working => Err("The snapshots are being compared.".to_owned()),
            MemoryComparisonState::Finished(_) => comparison.object_sums().ok_or_else(|| comparison.objects().and_then(Result::err).map_or_default(sentence)),
            MemoryComparisonState::Failed(error) => Err(sentence(error)),
        }
    }

    /// Begins to compare the two chosen snapshots, and shows that (MEMPROF-041).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn compare(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let [before, after] = self.check_can_compare()?;
        self.session_to_change()?.compare(before, after).map_err(|error| sentence(&error))?;
        self.trail.retain(|block| !matches!(block.subject, Subject::Comparison(_)));
        self.trail.open(None, comparison_block([before, after]));
        self.follow_trail(context);
        Ok(())
    }

    /// Returns the trail's part of the width that it shares with the view beside it.
    pub(crate) const fn snapshots_share(&self) -> f32 {
        self.snapshots_share
    }

    /// Gives the trail `share` of that width (MEMPROF-003).
    pub(crate) fn set_snapshots_share(&mut self, share: f32, context: &mut Context<'_, Self>) {
        self.snapshots_share = share;
        context.notify();
    }
}
