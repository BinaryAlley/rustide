//! The [`MemoryAnalysis`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{AppContext as _, Context, Task};
use rustide_platform::ProcessTree;
use rustide_process_diagnostics::SessionClock;
use rustide_user_interface::{ActiveTheme, BackgroundDrop, ColumnSorting, ListRows as _, ListSelection, SortDirection, StatePart, share_number};
use rustide_workspace::{MemoryProfiler, MemorySessionNews, ProfiledProgram, ProgramListingEvent};
use serde_json::{Value, json};

use crate::{
    profiled_session::{ProfiledSession, SessionConnection, SessionOrigin},
    program_list::ProgramList,
    shown_table::ShownTable,
    table_kind::TableKind,
    table_rows::{RowKey, TableContent, TableRows},
};

/// What the tab says without a session.
const TITLE: &str = "Memory Profiler";

/// What a document says while there is no session (MEMPROF-004).
pub(crate) const NO_SESSION: &str = "No program is being profiled. Choose a running .NET program to attach to.";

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
    /// The table in view.
    view: Option<TableKind>,
    /// The tables that were opened, each as the user left it.
    tables: BTreeMap<TableKind, ShownTable>,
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
        let programs = ProgramList::new(Self::list(&profiler, context));
        let tables = BTreeMap::from([(TableKind::Programs, ShownTable::new(TableContent::Programs(programs.programs().clone())))]);
        Self {
            path,
            profiler,
            programs: Some(programs),
            session: None,
            view: Some(TableKind::Programs),
            tables,
            no_selection: ListSelection::default(),
            last_revision: 0,
            snapshots_share: ActiveTheme::of(context).metrics.memory_profiler_snapshots_fraction,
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
        let listing = profiler.list_programs(ProcessTree::running_ids());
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
        let content = TableContent::Programs(programs.programs().clone());
        if let Some(table) = self.tables.get_mut(&TableKind::Programs) {
            table.set_content(content);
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
        let selected = || match self.tables.get(&TableKind::Programs)?.selected()? {
            RowKey::Program(number) => Some(number),
            _ => None,
        };
        let number = process_id.or_else(selected).ok_or("No program is selected.")?;
        programs.get(&number).cloned().ok_or_else(|| format!("No program with the process number {number} is listed."))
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
        self.session = Some(ProfiledSession { memory, origin, _news: news, watching, following: None });
        self.programs = None;
        self.tables.clear();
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
        let session = self.session.as_ref().ok_or("There is no session.")?;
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
            context.notify();
        }
    }
}

/// The table in view.
impl MemoryAnalysis {
    /// Returns the table in view.
    pub(crate) fn table(&self) -> Option<&ShownTable> {
        self.tables.get(&self.view?)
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
        let kind = self.view.ok_or("No table is in view.")?;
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
        let known = self.view.and_then(|kind| kind.column(column)).ok_or_else(|| format!("The table in view has no column {column}."))?;
        self.change_table(|table| table.set_sorting(ColumnSorting { column: known.id(), direction }), context)
    }

    /// Selects the row of the table in view that commands call `row`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select_row(&mut self, row: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = RowKey::from_text(row).ok_or_else(|| format!("The table has no row {row}."))?;
        let kind = self.view.ok_or("No table is in view.")?;
        self.tables.get_mut(&kind).ok_or("No table is in view.")?.select(key, context)?;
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
            let Some(mut rows) = arranging.await else { return };
            let is_open = analysis.update(task_context, |this, rows_context| {
                if let Some((arranged, new_rows)) = this.tables.get_mut(&kind).zip(rows.take()) {
                    this.last_revision = this.last_revision.saturating_add(1);
                    arranged.finish(new_rows, this.last_revision, rows_context);
                    rows_context.notify();
                }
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
            "snapshots": [],
            "snapshotsShare": share_number(self.snapshots_share),
            "view": self.view.map(TableKind::name),
            "table": self.table().map(ShownTable::state),
        })
    }

    /// Returns `part` of the rows of the table in view (MEMPROF-141).
    pub(crate) fn rows_state(&self, part: StatePart) -> Value {
        let Some(table) = self.table() else { return Value::Null };
        let rows = table.rows();
        let positions = (0..rows.row_count()).skip(part.start()).take(part.count());
        let shown = part.read_items(positions.filter_map(|position| rows.state_at(position)));
        let selected = table.selected().map(RowKey::text);
        json!({ "table": table.kind().name(), "rows": shown, "firstRow": part.start(), "rowCount": rows.row_count(), "selectedRow": selected })
    }
}
