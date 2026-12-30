//! The [`CoverageView`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_user_interface::{
    ColumnSorting, CommandDispatcher, DocumentWell, FileAccess, ListRows as _, ListSelection, RowExpansion, SelectionChange, SettingsRegistry, StatusMessage,
    SystemEncoding, drop_in_background, open_document, open_source, read_closed_file,
};
use rustide_workspace::SourcePosition;

use crate::{
    built_views::{AgentSource, AgentViews, BuiltTable},
    class_place::class_place,
    coverage_results::{ClassCoverage, MemberCoverage},
    coverage_rows::{CoverageRows, FileMarks, row_key},
    coverage_service::{CoverageService, RunCoverage},
    coverage_settings::{hidden_kinds, hotspot_limits, namespace_display},
    log_rows::LogRows,
    risk_hotspots::{HotspotChoices, HotspotCount, HotspotRows, hotspot_key},
    shown_view::ShownView,
    summary_rows::SummaryRows,
    table_choices::{CoverageGrouping, Folding, GroupName, TableChoices},
};

/// What is said of a class that is not there, or that an agent may not know of.
const NO_SUCH_CLASS: &str = "The coverage results have no such class.";

/// What is said of a row that a filter, a setting or a folded group hides.
const NOT_SHOWN: &str = "The list does not show this now.";

/// What the window shows of the results, and what the user has chosen there. It works without the window. The rows are made on background threads, so the lists
/// follow a choice as soon as theirs are ready (COVERAGE-100).
pub(crate) struct CoverageView {
    /// Who has the results.
    service: Entity<CoverageService>,
    /// Where the classes are opened.
    documents: Entity<DocumentWell>,
    /// The solution whose results are shown.
    solution_path: Option<PathBuf>,
    /// The view that is chosen.
    shown: ShownView,
    /// What is chosen for the table.
    choices: TableChoices,
    /// What is chosen for the hotspots.
    hotspot_choices: HotspotChoices,
    /// The run that the rows are of.
    run: Option<Arc<RunCoverage>>,
    /// How many files were found to have changed when the rows were asked for last.
    changed_count: usize,
    /// The table of classes.
    table: BuiltTable,
    /// The hotspots.
    hotspots: HotspotRows,
    /// The making of the table that goes on.
    building_table: Option<Task<()>>,
    /// The making of the hotspots that goes on.
    building_hotspots: Option<Task<()>>,
    /// What agents are told of, as it was made for one of them last.
    agent_views: Option<AgentViews>,
    /// The selected rows of the table.
    selection: ListSelection<CoverageRows>,
    /// The selected hotspots.
    hotspot_selection: ListSelection<HotspotRows>,
    /// Nothing, for the list of the summary.
    summary_selection: ListSelection<SummaryRows>,
    /// Nothing, for the list of the log.
    log_selection: ListSelection<LogRows>,
    /// The looking for the place of the class that was opened last.
    opening: Task<()>,
    /// The subscriptions to the results and the settings.
    _subscriptions: [Subscription; 2],
}

/// What somebody may be told of the results: everything, or what an agent may know.
#[derive(Debug, Clone)]
pub(crate) struct ToldViews {
    /// The views.
    pub(crate) views: AgentViews,
    /// The run.
    pub(crate) run: Arc<RunCoverage>,
}

impl CoverageView {
    /// Creates the view of the results of `service`. Classes open in `documents`.
    pub(crate) fn new(service: &Entity<CoverageService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.follow_results(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::follow_settings),
        ];
        let mut view = Self {
            service: service.clone(),
            documents: documents.clone(),
            solution_path: None,
            shown: ShownView::default(),
            choices: TableChoices::default(),
            hotspot_choices: HotspotChoices::default(),
            run: None,
            changed_count: 0,
            table: BuiltTable::default(),
            hotspots: HotspotRows::default(),
            building_table: None,
            building_hotspots: None,
            agent_views: None,
            selection: ListSelection::default(),
            hotspot_selection: ListSelection::default(),
            summary_selection: ListSelection::default(),
            log_selection: ListSelection::default(),
            opening: Task::ready(()),
            _subscriptions: subscriptions,
        };
        view.follow_settings(context);
        view
    }

    /// Returns the service that has the results.
    pub(crate) const fn service(&self) -> &Entity<CoverageService> {
        &self.service
    }

    /// Returns the view that is chosen.
    pub(crate) const fn shown(&self) -> ShownView {
        self.shown
    }

    /// Returns what is chosen for the table.
    pub(crate) const fn choices(&self) -> &TableChoices {
        &self.choices
    }

    /// Returns what is chosen for the hotspots.
    pub(crate) const fn hotspot_choices(&self) -> &HotspotChoices {
        &self.hotspot_choices
    }

    /// Returns the run that the rows are of.
    pub(crate) const fn run(&self) -> Option<&Arc<RunCoverage>> {
        self.run.as_ref()
    }

    /// Returns the table of classes.
    pub(crate) const fn table(&self) -> &BuiltTable {
        &self.table
    }

    /// Returns the hotspots.
    pub(crate) const fn hotspots(&self) -> &HotspotRows {
        &self.hotspots
    }

    /// Returns whether rows are being made, so that those that are there may be old.
    pub(crate) const fn is_building(&self) -> bool {
        self.building_table.is_some() || self.building_hotspots.is_some()
    }

    /// Returns the selected rows of the table.
    pub(crate) const fn selection(&self) -> &ListSelection<CoverageRows> {
        &self.selection
    }

    /// Returns the selected hotspots.
    pub(crate) const fn hotspot_selection(&self) -> &ListSelection<HotspotRows> {
        &self.hotspot_selection
    }

    /// Returns the selection of the summary, which is always empty.
    pub(crate) const fn summary_selection(&self) -> &ListSelection<SummaryRows> {
        &self.summary_selection
    }

    /// Returns the selection of the log, which is always empty.
    pub(crate) const fn log_selection(&self) -> &ListSelection<LogRows> {
        &self.log_selection
    }

    /// Chooses the view `shown`.
    pub(crate) fn show(&mut self, shown: ShownView, context: &mut Context<'_, Self>) {
        self.shown = shown;
        context.notify();
    }

    /// Groups the classes as `grouping` says (COVERAGE-054).
    pub(crate) fn group_by(&mut self, grouping: CoverageGrouping, context: &mut Context<'_, Self>) {
        self.choices.grouping = grouping;
        self.build_table(context);
    }

    /// Lists only the classes with `text` in their names (COVERAGE-054).
    pub(crate) fn filter(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.choices.filter = text.to_lowercase();
        self.build_table(context);
    }

    /// Sorts the groups and the classes in them as `sorting` says (COVERAGE-053).
    pub(crate) fn sort(&mut self, sorting: ColumnSorting, context: &mut Context<'_, Self>) {
        self.choices.sorting = sorting;
        self.build_table(context);
    }

    /// Folds all groups, or unfolds them.
    pub(crate) fn fold_all(&mut self, is_folded: bool, context: &mut Context<'_, Self>) {
        self.choices.folding.set_all(is_folded);
        self.build_table(context);
    }

    /// Folds the group `name` if it is unfolded, and unfolds it if it is folded.
    ///
    /// # Errors
    ///
    /// Returns that the table, as whoever asks now is told of it, does not show the group.
    pub(crate) fn toggle_group(&mut self, name: GroupName, context: &mut Context<'_, Self>) -> Result<(), String> {
        // An agent can have other groups before it, and what is folded at first depends on them.
        let told = self.told(context).ok_or_else(|| NOT_SHOWN.to_owned())?;
        let row = told.views.table.rows.row_of(row_key(&name, None)).ok_or_else(|| NOT_SHOWN.to_owned())?;
        // What was chosen while the rows are being made counts more than what they show.
        let is_folded = self.choices.folding.is_folded(&name, row.expansion == RowExpansion::Collapsed);
        self.choices.folding.set(name, !is_folded);
        self.build_table(context);
        Ok(())
    }

    /// Selects the row of the class `class` in the group `name`, or that of the group without one, in the way `change` says.
    ///
    /// # Errors
    ///
    /// Returns that the table does not show the row.
    pub(crate) fn select_row(&mut self, name: &GroupName, class: Option<&str>, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = row_key(name, class);
        let is_told = self.told(context).is_some_and(|told| told.views.table.rows.position(key).is_some());
        self.table.rows.position(key).filter(|_| is_told).ok_or_else(|| NOT_SHOWN.to_owned())?;
        if let Some(dropped) = self.selection.select(&self.table.rows, key, change) {
            drop_in_background(dropped, context);
        }
        context.notify();
        Ok(())
    }

    /// Lists only hotspots of `assembly`, or of all assemblies with `None`.
    ///
    /// # Errors
    ///
    /// Returns that the results have no such assembly, also when an agent asks that may not know of it.
    pub(crate) fn choose_assembly(&mut self, assembly: Option<String>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let access = FileAccess::now(context);
        let may_tell = |run: &RunCoverage, class: &ClassCoverage| Self::may_tell(run, class, &access, context);
        let is_known = |name: &String| {
            let run = self.run.as_ref()?;
            let found = run.results.assemblies().iter().find(|known| known.name == *name)?;
            Some(access.is_unrestricted() || found.classes.iter().any(|class| may_tell(run, class)))
        };
        if assembly.as_ref().is_some_and(|name| is_known(name) != Some(true)) {
            return Err("The coverage results have no such assembly.".to_owned());
        }
        self.hotspot_choices.assembly = assembly;
        self.build_hotspots(context);
        Ok(())
    }

    /// Lists as many hotspots as `count` says.
    pub(crate) fn set_count(&mut self, count: HotspotCount, context: &mut Context<'_, Self>) {
        self.hotspot_choices.count = count;
        self.build_hotspots(context);
    }

    /// Lists only the hotspots with `text` in the names of their classes or methods.
    pub(crate) fn filter_hotspots(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.hotspot_choices.filter = text.to_lowercase();
        self.build_hotspots(context);
    }

    /// Selects the hotspot that is the method `method` of `class` in `assembly`, in the way `change` says.
    ///
    /// # Errors
    ///
    /// Returns that the list does not show it.
    pub(crate) fn select_hotspot(
        &mut self,
        [assembly, class, method]: [&str; 3],
        change: SelectionChange,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let key = hotspot_key(assembly, class, method);
        self.hotspots.position(key).ok_or_else(|| NOT_SHOWN.to_owned())?;
        if let Some(dropped) = self.hotspot_selection.select(&self.hotspots, key, change) {
            drop_in_background(dropped, context);
        }
        context.notify();
        Ok(())
    }

    /// Checks that whoever asks now may know of the class `class` in `assembly`. Whether there is one is not told apart.
    ///
    /// # Errors
    ///
    /// Returns that there is no such class.
    pub(crate) fn check_class(&self, assembly: &str, class: &str, app: &App) -> Result<(), String> {
        self.known_class(assembly, class, app).map(drop)
    }

    /// Opens the file of the class `class` in `assembly` at its name (COVERAGE-056). Where that is, is found in the background.
    ///
    /// # Errors
    ///
    /// Returns that there is no such class, or that the results name no line of it.
    pub(crate) fn open_class(&mut self, assembly: &str, class: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (run, found) = self.known_class(assembly, class, context)?;
        let place = found.worst_place().and_then(|(file, line)| Some((run.results.file(file)?.path.clone(), line)));
        let (path, first_line) = place.ok_or_else(|| "The coverage results name no line of this class.".to_owned())?;
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        let (open_text, detection) = (open_document(context, &path).and_then(|entry| entry.text_snapshot(context)), SystemEncoding::detection(context));
        let (name, read_path) = (class.to_owned(), path.clone());
        let looking = context.background_spawn(async move {
            access.check_on_disk(&read_path)?;
            // When the file cannot be read, its document says why.
            let text = open_text.map_or_else(|| read_closed_file(&read_path, detection).map(|file| file.text).unwrap_or_default(), |text| text.to_text());
            Ok::<SourcePosition, String>(class_place(&text, &name, first_line))
        });
        let documents = self.documents.clone();
        self.opening = context.spawn(async move |_, task_context| {
            let found_place = looking.await;
            task_context.update(|app| {
                let opened =
                    found_place.and_then(|position| CommandDispatcher::run_for(app, origin, |open_app| open_source(&documents, &path, position, open_app)));
                if let Err(reason) = opened {
                    StatusMessage::set(app, reason);
                }
            });
        });
        Ok(())
    }

    /// Returns the file and the first line with results of the method `method` of `class` in `assembly`, as the results call them (COVERAGE-070).
    ///
    /// # Errors
    ///
    /// Returns that there is no such class or method.
    pub(crate) fn method_place(&self, assembly: &str, class: &str, method: &str, app: &App) -> Result<(PathBuf, SourcePosition), String> {
        let (run, found) = self.known_class(assembly, class, app)?;
        let place = |member: &MemberCoverage| {
            let line = member.lines.first()?.line;
            Some((run.results.file(member.file)?.path.clone(), SourcePosition { line, column: None }))
        };
        let member = found.members.iter().find(|member| member.name == method);
        member.and_then(place).ok_or_else(|| "The coverage results have no such method.".to_owned())
    }

    /// Returns what whoever asks now may be told of the results: everything for a person. For an agent it is what was prepared, or is made at once, which takes
    /// long when there are many classes ([`Self::prepare`]).
    pub(crate) fn told(&self, app: &App) -> Option<ToldViews> {
        let source = self.source(app)?;
        let run = Arc::clone(&source.run);
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return Some(ToldViews { views: AgentViews::whole(source, self.table.clone(), self.hotspots.clone()), run });
        }
        let prepared = self.agent_views.as_ref().filter(|views| views.is_of(&source)).cloned();
        let check = access.for_named_texts(app);
        Some(ToldViews { views: prepared.unwrap_or_else(|| AgentViews::new(source, &check, None)), run })
    }

    /// Makes in the background what the agent may be told of on whose behalf this is called. The task ends when [`Self::told`] has it.
    pub(crate) fn prepare(view: &Entity<Self>, app: &mut App) -> Task<()> {
        let Some(source) = view.read(app).source(app) else { return Task::ready(()) };
        let (check, earlier) = (FileAccess::now(app).for_named_texts(app), view.read(app).agent_views.clone());
        let making = app.background_spawn(async move { AgentViews::new(source, &check, earlier) });
        let told = view.downgrade();
        app.spawn(async move |task_context| {
            let views = making.await;
            if told.update(task_context, |this, _| this.agent_views = Some(views)).is_err() {
                tracing::debug!("Rustide ended while an agent's answer was made");
            }
        })
    }

    /// Returns what the views are made of now, or `None` without results.
    fn source(&self, app: &App) -> Option<AgentSource> {
        let changed = self.service.read(app).changed_files();
        Some(AgentSource {
            run: self.run.clone()?,
            table: self.choices.clone(),
            hotspots: self.hotspot_choices.clone(),
            changed_count: changed.len(),
            changed: changed.clone(),
            origin: CommandDispatcher::origin(app),
        })
    }

    /// Returns the class `class` in `assembly` with its run, if whoever asks now may know of it.
    ///
    /// # Errors
    ///
    /// Returns that there is no such class.
    fn known_class(&self, assembly: &str, class: &str, app: &App) -> Result<(&Arc<RunCoverage>, &ClassCoverage), String> {
        let access = FileAccess::now(app);

        let known = self.run.as_ref().and_then(|run| Some((run, run.results.class(assembly, class)?)));
        known.filter(|(run, found)| Self::may_tell(run, found, &access, app)).ok_or_else(|| NO_SUCH_CLASS.to_owned())
    }

    /// Returns whether somebody with `access` may know of `class` in `run`: all of its files are open to them (COVERAGE-120).
    fn may_tell(run: &RunCoverage, class: &ClassCoverage, access: &FileAccess, app: &App) -> bool {
        let mut files = class.files.iter().filter_map(|file| run.results.file(*file));
        files.all(|file| access.check_named_text(app, &file.path, &file.destination).is_ok())
    }

    /// Makes the rows anew when the results are others, or when more files were found to have changed. Another solution forgets what was chosen for this one.
    fn follow_results(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let (run, changed_count) = (service.coverage().cloned(), service.changed_files().len());
        let solution_path = service.solution_path().map(Path::to_path_buf);
        if solution_path != self.solution_path {
            self.solution_path = solution_path;
            self.choices.folding = Folding::default();
            self.choices.filter = String::new();
            self.hotspot_choices.assembly = None;
            self.hotspot_choices.filter = String::new();
        }
        let is_same_run = self.run.as_ref().map(Arc::as_ptr) == run.as_ref().map(Arc::as_ptr);
        if !is_same_run {
            self.run = run;
            self.agent_views = None;
            self.build_hotspots(context);
        }
        if !is_same_run || self.changed_count != changed_count {
            self.changed_count = changed_count;
            self.build_table(context);
        }
        // Whether a run is going on and why there are no results is shown too.
        context.notify();
    }

    /// Makes the rows anew when a setting that decides about them has changed.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let (hidden, names, limits) = (hidden_kinds(context), namespace_display(context), hotspot_limits(context));
        if (self.choices.hidden, self.choices.names) != (hidden, names) {
            (self.choices.hidden, self.choices.names) = (hidden, names);
            self.build_table(context);
        }
        if self.hotspot_choices.limits != limits {
            self.hotspot_choices.limits = limits;
            self.build_hotspots(context);
        }
    }

    /// Makes the table in the background, as everything is chosen now. An earlier one that is not ready is given up.
    fn build_table(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(run) = self.run.clone() else {
            self.building_table = None;
            drop_in_background(std::mem::take(&mut self.table), context);
            return;
        };
        let marks = FileMarks { changed: self.service.read(context).changed_files().clone(), ..FileMarks::default() };
        let choices = self.choices.clone();
        let making = context.background_spawn(async move { BuiltTable::new(&run.results, &choices, &marks) });
        self.building_table = Some(context.spawn(async move |this, task_context| {
            let table = making.await;
            let taken = this.update(task_context, |view, view_context| {
                view.building_table = None;
                drop_in_background(std::mem::replace(&mut view.table, table), view_context);
                view_context.notify();
            });
            if taken.is_err() {
                tracing::debug!("Rustide ended while the table of classes was made");
            }
        }));
    }

    /// Makes the list of hotspots in the background, as [`Self::build_table`] does with the table.
    fn build_hotspots(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(run) = self.run.clone() else {
            self.building_hotspots = None;
            drop_in_background(std::mem::take(&mut self.hotspots), context);
            return;
        };
        let choices = self.hotspot_choices.clone();
        let making = context.background_spawn(async move { HotspotRows::new(&run.results, &choices, &FileMarks::default()) });
        self.building_hotspots = Some(context.spawn(async move |this, task_context| {
            let hotspots = making.await;
            let taken = this.update(task_context, |view, view_context| {
                view.building_hotspots = None;
                drop_in_background(std::mem::replace(&mut view.hotspots, hotspots), view_context);
                view_context.notify();
            });
            if taken.is_err() {
                tracing::debug!("Rustide ended while the list of hotspots was made");
            }
        }));
    }
}
