//! The [`SymbolResults`] type: what a Find Symbol Results window holds, which places are shown and selected and which groups are collapsed.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    mem,
    path::Path,
    sync::Arc,
};

use gpui::{AppContext as _, Context, Subscription, Task};
use parking_lot::Mutex;
use rustide_commands::{Guarded, ReadingNeeds};
use rustide_language::{FoundReferences, LanguageServiceError, ReferenceSearch, ReferenceSearchStep, SymbolLocation};
use rustide_platform::{PathDestination, is_same_path};
use rustide_user_interface::{
    FileAccess, ListRows as _, ListSelection, SelectionChange, SettingsRegistry, SolutionService, SortDirection, StatusMessage, WorkGuard, WorkInProgress,
    drop_in_background, main_document_well,
};
use rustide_workspace::{EditLog, SourcePosition};

use crate::{
    grouped_results::GroupedResults,
    left_reference_lists::{ChosenRow, LeftReferenceList},
    listed_declaration::ListedDeclaration,
    symbol_reference_definitions::SymbolReferenceDefinitions,
    symbol_result_arrangement::{ArrangementRequest, PlacesInScope, SymbolResultArrangement, SymbolResultGroup},
    symbol_result_files::{SymbolResultFile, SymbolResultFiles},
    symbol_result_grouping::{GroupLevel, IMPLEMENTATIONS_GROUPING, REFERENCES_GROUPING, SymbolResultGrouping},
    symbol_result_places::SymbolResultPlaces,
    symbol_result_scope::SymbolResultScope,
    symbol_results_columns::result_line,
    symbol_results_rows::{ArrangedPlaces, MISCELLANEOUS_PROJECT, SymbolResultEntry, SymbolResultKey, SymbolResultRowRef, SymbolResultsRows},
};

/// The most places that are arranged at once on the thread of the user interface. More are arranged in the background.
const MOST_ARRANGED_AT_ONCE: usize = 2_000;

/// What the reason of a search that failed begins with.
pub(crate) const SEARCH_FAILED: &str = "Finding references failed";

/// The names of the windows for references while no symbol is known (FINDREF-012).
const NO_SYMBOL_TITLE: &str = "Find References";

/// What a results window lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchedRelation {
    /// The implementations of a symbol (GODEF-004).
    #[default]
    Implementations,
    /// The uses of a symbol (FINDREF-002).
    References,
}

impl SearchedRelation {
    /// Returns what the state calls the relation, and the names of the window after the symbol.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Implementations => "implementations",
            Self::References => "references",
        }
    }
}

/// How far the search for the places is (FINDREF-004).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum SearchProgress {
    /// It has told everything, or there was none.
    #[default]
    Complete,
    /// It still runs.
    Running,
    /// It has finished, and there are more places than it told.
    Limited,
    /// It failed or was ended, for this reason. When it failed, the reason can name the symbol and the file, so it is as guarded as they are (MCPOPTIONS-054).
    Unfinished(Guarded<String>),
}

/// The work that arranges many places in the background.
#[derive(Debug)]
struct ArrangingWork {
    /// The work. Dropping it ends it.
    _task: Task<()>,
    /// Whether something has changed since it began, so that it has to be done again.
    is_outdated: bool,
}

/// Where a row leads (FINDREF-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowDestination {
    /// To a place in a file.
    Place(Arc<Path>, SourcePosition),
    /// Nowhere: the row is the heading of the project with this group number, which folds.
    Fold(usize),
}

/// The places a Find Symbol Results window shows, which of them are selected and which groups are collapsed (GODEF-004, GODEF-014, FINDREF-004).
#[derive(Debug, Default)]
pub(crate) struct SymbolResults {
    /// The short name of the symbol the results are for, empty while it is not known.
    symbol: String,
    /// What an agent needs to read that name: the file that the question was asked in can be closed to agents (MCPOPTIONS-054).
    symbol_needs: ReadingNeeds,
    /// What was looked for.
    searched: SearchedRelation,
    /// The declaration whose uses are listed by file (REFHINT-050), or `None` for the results of a command, which stand in columns.
    listed: Option<ListedDeclaration>,
    /// The folder of the solution that was open when the search began.
    solution_folder: Option<Arc<Path>>,
    /// All places in the order in which they were found; those of implementations in group order.
    places: SymbolResultPlaces,
    /// The definitions whose uses the places are.
    definitions: SymbolReferenceDefinitions,
    /// The files of the places and of the declarations.
    files: SymbolResultFiles,
    /// Where the path of each file leads on the disk, by the number of the file, as far as that is known.
    destinations: HashMap<usize, PathDestination>,
    /// The number of each group, by its id.
    group_numbers: HashMap<String, usize>,
    /// The numbers of the groups whose places are collapsed.
    collapsed: HashSet<usize>,
    /// The rows selected among the rows shown.
    selection: ListSelection<SymbolResultsRows>,
    /// The rows shown now.
    rows: SymbolResultsRows,
    /// Counts how often new results replaced the old ones, so that the window knows when to scroll to the top.
    generation: u64,
    /// The making of new results or of their order in the background, which the state tells of (GODEF-020).
    grouping: WorkInProgress,
    /// How the rows are grouped, or are being grouped.
    chosen_grouping: SymbolResultGrouping,
    /// Which places are shown (FINDREF-017).
    scope: SymbolResultScope,
    /// What the title bar calls the scope, and which places are in it now.
    scope_now: (String, PlacesInScope),
    /// Follows the documents for a scope that depends on them.
    documents_subscription: Option<Subscription>,
    /// The text that the shown places have in one of their columns (FINDREF-019).
    text: String,
    /// Whether the places stand as plain text below each other (FINDREF-017).
    is_list_view: bool,
    /// Whether the next search uses another window (FINDREF-018).
    pub(crate) is_kept: bool,
    /// Whether the window is there.
    pub(crate) is_open: bool,
    /// How far the search is.
    progress: SearchProgress,
    /// The search. Dropping it cancels the search.
    search: Option<Task<()>>,
    /// The work that arranges many places in the background.
    arranging: Option<ArrangingWork>,
    /// The row to choose once a list by file is complete, because it was chosen when that list was open last (REFHINT-064).
    to_choose: Option<ChosenRow>,
}

impl SymbolResults {
    /// Creates results without places, which will follow `edits`.
    pub(crate) fn following(edits: Arc<Mutex<EditLog>>) -> Self {
        Self { places: SymbolResultPlaces::following(edits), ..Self::default() }
    }

    /// Says that new results are being made in the background, until the returned value is dropped (GODEF-020).
    pub(crate) fn begin_grouping(&self) -> WorkGuard {
        self.grouping.begin()
    }

    /// Returns whether new results or their order are being made in the background.
    pub(crate) fn is_grouping(&self) -> bool {
        self.grouping.is_under_way()
    }

    /// Replaces the results with `results`, with every group expanded and nothing selected.
    pub(crate) fn set_results(&mut self, results: GroupedResults, context: &mut Context<'_, Self>) {
        self.begin(SearchedRelation::Implementations, None, context);
        let GroupedResults { symbol, symbol_needs, entries, arrangement } = results;
        self.symbol = symbol;
        self.symbol_needs = symbol_needs;
        self.places.push(entries);
        self.show_arrangement(arrangement, context);
        if self.chosen_grouping != SymbolResultGrouping::ProjectOnly {
            self.arrange(context);
        }
    }

    /// Replaces the results with what `search` finds, while it goes on (FINDREF-004, FINDREF-005). Whoever reads the name of the symbol needs `symbol_needs`.
    pub(crate) fn start_search(&mut self, search: Box<dyn ReferenceSearch>, symbol_needs: ReadingNeeds, context: &mut Context<'_, Self>) {
        self.begin(SearchedRelation::References, None, context);
        self.follow_search(search, symbol_needs, context);
    }

    /// Replaces the results with the uses of `listed`, by file, which `search` finds while it goes on (REFHINT-055). `listed` is where it is now. The files
    /// with the paths `folded` are folded from the start (REFHINT-060).
    pub(crate) fn start_list(
        &mut self,
        (search, symbol_needs): (Box<dyn ReferenceSearch>, ReadingNeeds),
        listed: ListedDeclaration,
        folded: Vec<String>,
        context: &mut Context<'_, Self>,
    ) {
        let first_edit = self.places.next_edit();
        self.begin(SearchedRelation::References, Some(ListedDeclaration { first_edit, ..listed }), context);
        for path in folded {
            let next = self.group_numbers.len();
            let number = *self.group_numbers.entry(path).or_insert(next);
            self.collapsed.insert(number);
        }
        self.follow_search(search, symbol_needs, context);
    }

    /// Shows what `source` has found, whose search has ended, in place of these results. `source` is empty afterwards (REFHINT-052).
    pub(crate) fn take_over(&mut self, source: &mut Self, context: &mut Context<'_, Self>) {
        self.begin(source.searched, source.listed.take(), context);
        self.symbol = mem::take(&mut source.symbol);
        self.symbol_needs = source.symbol_needs.clone();
        self.places = source.places.clone();
        self.definitions = mem::take(&mut source.definitions);
        self.files = mem::take(&mut source.files);
        self.destinations = mem::take(&mut source.destinations);
        self.group_numbers = mem::take(&mut source.group_numbers);
        self.collapsed = mem::take(&mut source.collapsed);
        self.progress = mem::take(&mut source.progress);
        let unknown = self.files.iter().filter(|file| !self.destinations.contains_key(&file.number)).cloned().collect();
        self.find_destinations(unknown, context);
        self.arrange(context);
    }

    /// Takes what `search` finds, for which the results are empty. Whoever reads the name of the symbol needs `symbol_needs`.
    fn follow_search(&mut self, mut search: Box<dyn ReferenceSearch>, symbol_needs: ReadingNeeds, context: &mut Context<'_, Self>) {
        self.symbol_needs = symbol_needs;
        self.progress = SearchProgress::Running;
        self.search = Some(context.spawn(async move |results, task_context| {
            loop {
                let step = search.next().await;
                // The places are added in this turn, so that no edit comes between the step and them (FINDREF-029).
                let goes_on = results.update(task_context, |this, step_context| this.take_step(step, step_context));
                if !goes_on.is_ok_and(|is_running| is_running) {
                    return;
                }
            }
        }));
    }

    /// Empties the results for those of a new question about `searched`, which are listed by file when they are those of `listed`. The search under way is
    /// cancelled.
    fn begin(&mut self, searched: SearchedRelation, listed: Option<ListedDeclaration>, context: &mut Context<'_, Self>) {
        self.search = None;
        self.progress = SearchProgress::Complete;
        self.arranging = None;
        self.to_choose = None;
        self.searched = searched;
        self.listed = listed;
        let folder_of = |service: gpui::Entity<SolutionService>| service.read(context).session().map(|session| Arc::from(session.solution().folder()));
        self.solution_folder = SolutionService::main(context).and_then(folder_of);
        self.symbol.clear();
        self.scope = SymbolResultScope::default();
        self.scope_now = (String::new(), PlacesInScope::All);
        self.documents_subscription = None;
        self.text.clear();
        self.collapsed.clear();
        self.group_numbers.clear();
        self.destinations.clear();
        self.chosen_grouping = self.wanted_grouping(context);
        let places = self.places.emptied();
        let earlier = (mem::replace(&mut self.places, places), mem::take(&mut self.definitions), mem::take(&mut self.files), mem::take(&mut self.rows));
        self.generation = self.generation.wrapping_add(1);
        drop_in_background((earlier, self.selection.clear()), context);
        // So the edits of the file with the declaration are followed too, and an agent is told of it only when it may read it.
        if let Some(path) = self.listed.as_ref().map(|declaration| Arc::clone(&declaration.path)) {
            let (file, _) = self.files.add(&path);
            self.find_destinations(vec![file], context);
        }
        context.notify();
    }

    /// Ends the search under way because the user or the closed solution wants that, and says so in the window (FINDREF-005).
    pub(crate) fn stop_search(&mut self, context: &mut Context<'_, Self>) {
        if self.is_searching() {
            self.search = None;
            self.progress = SearchProgress::Unfinished("The search was stopped before it had finished.".into());
            context.notify();
        }
    }

    /// Takes `step` of the search under way, and returns whether the search goes on.
    fn take_step(&mut self, step: Result<ReferenceSearchStep, LanguageServiceError>, context: &mut Context<'_, Self>) -> bool {
        // The task that called this ends by itself after the last step.
        self.progress = match step {
            Ok(ReferenceSearchStep::Found(found)) => {
                self.add(found, context);
                return true;
            }
            Ok(ReferenceSearchStep::Finished { symbol, has_more }) => {
                self.symbol = symbol;
                if has_more { SearchProgress::Limited } else { SearchProgress::Complete }
            }
            Err(LanguageServiceError::Failed { message }) => {
                let problem = Guarded::new(format!("{SEARCH_FAILED}: {message}"), &self.symbol_needs);
                StatusMessage::set_guarded(context, problem.clone());
                SearchProgress::Unfinished(problem)
            }
            Err(LanguageServiceError::Outdated | LanguageServiceError::Unavailable { .. }) => {
                SearchProgress::Unfinished("The search did not finish, because the language service has stopped answering.".into())
            }
        };
        self.end_list(context);
        context.notify();
        false
    }

    /// Does what waits until a list by file has everything: the row that was chosen when it was open last is chosen again, unless the user has chosen one
    /// (REFHINT-064), and the hint says how many there are (REFHINT-055). While the places are still being arranged, this comes again afterwards.
    fn end_list(&mut self, context: &mut Context<'_, Self>) {
        if self.progress != SearchProgress::Complete || self.arranging.is_some() {
            return;
        }
        let Some(listed) = self.listed_now() else { return };
        if let Some(wanted) = self.to_choose.take().filter(|_| self.selection.keys().next().is_none())
            && let Some(key) = self.key_of_chosen(&wanted)
        {
            self.select_key(key, SelectionChange::Only, context);
        }
        let count = self.rows.arranged().arrangement.order().len();
        let told = listed.editor.update(context, |editor, editor_context| editor.complete_hint(listed.place, count, editor_context));
        if let Err(error) = told {
            tracing::debug!(%error, "an editor closed before its references were listed");
        }
    }

    /// Chooses the row `chosen` once the list by file is complete.
    pub(crate) fn choose_when_complete(&mut self, chosen: Option<ChosenRow>) {
        self.to_choose = chosen;
    }

    /// Returns which files of a list by file are folded and which row is chosen, for the next list of the same declaration (REFHINT-064).
    pub(crate) fn as_left(&self) -> LeftReferenceList {
        let chosen = self.selection.current_selected(&self.rows).and_then(|key| match key {
            SymbolResultKey::Location(index) => {
                let entry = self.places.get(index)?;
                let start = self.places.span(entry).start;
                Some(ChosenRow::Place { path: Arc::clone(&entry.file.path), line: start.line, column: start.column, code: entry.code.clone() })
            }
            SymbolResultKey::Group(number) => self.rows.group(number).map(|group| ChosenRow::File(group.id())),
        });
        LeftReferenceList { folded: self.collapsed_ids(), chosen: chosen.or_else(|| self.to_choose.clone()) }
    }

    /// Returns the row that shows `chosen`: the file, or the place with the same code in the same file that is nearest to where it was.
    fn key_of_chosen(&self, chosen: &ChosenRow) -> Option<SymbolResultKey> {
        match chosen {
            ChosenRow::File(id) => self.shown_group(id).ok().map(SymbolResultKey::Group),
            ChosenRow::Place { path, line, column, code } => {
                let same = self.places.iter_from(0).filter(|(index, entry)| {
                    entry.code == *code && is_same_path(&entry.file.path, path) && self.rows.position(SymbolResultKey::Location(*index)).is_some()
                });
                let nearest = same.min_by_key(|(_, entry)| {
                    let start = self.places.span(entry).start;
                    (start.line.abs_diff(*line), start.column.unwrap_or_default().abs_diff(column.unwrap_or_default()))
                });
                nearest.map(|(index, _)| SymbolResultKey::Location(index))
            }
        }
    }

    /// Adds what a search has found behind the other places.
    fn add(&mut self, found: FoundReferences, context: &mut Context<'_, Self>) {
        let first_edit = self.places.next_edit();
        let mut new_files = Vec::new();
        let mut file_at = |files: &mut SymbolResultFiles, path: &Path| {
            let (file, is_new) = files.add(path);
            if is_new {
                new_files.push(Arc::clone(&file));
            }
            file
        };
        for declaration in found.definitions.iter().filter_map(|definition| definition.declaration.as_ref()) {
            file_at(&mut self.files, &declaration.path);
        }
        self.definitions.add(found.definitions, first_edit);
        let entries = found.places.into_iter().map(|place| {
            let file = file_at(&mut self.files, &place.path);
            SymbolResultEntry::of_reference(place, file, first_edit)
        });
        self.places.push(entries.collect());
        self.find_destinations(new_files, context);
        self.arrange(context);
        context.notify();
    }

    /// Finds out in the background where the paths of `files` lead, which decides whether an agent is told of them (FINDREF-022).
    fn find_destinations(&self, files: Vec<Arc<SymbolResultFile>>, context: &mut Context<'_, Self>) {
        if files.is_empty() {
            return;
        }
        let generation = self.generation;
        let work = context.background_spawn(async move { files.iter().map(|file| (file.number, PathDestination::of(&file.path))).collect::<Vec<_>>() });
        let task = context.spawn(async move |results, task_context| {
            let found = work.await;
            let taken = results.update(task_context, |this, update_context| {
                if this.generation == generation {
                    this.destinations.extend(found);
                    update_context.notify();
                }
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "a results window closed before its files were looked up");
            }
        });
        task.detach();
    }

    /// Returns the grouping that the settings have for what is listed (FINDREF-021). Implementations have no definitions to be grouped by.
    fn wanted_grouping(&self, context: &Context<'_, Self>) -> SymbolResultGrouping {
        if self.is_by_file() {
            return SymbolResultGrouping::ByFile;
        }
        match self.searched {
            SearchedRelation::References => SettingsRegistry::get(context, &REFERENCES_GROUPING),
            SearchedRelation::Implementations => {
                let wanted = SettingsRegistry::get(context, &IMPLEMENTATIONS_GROUPING);
                if wanted.is_without_definitions() { wanted } else { IMPLEMENTATIONS_GROUPING.default }
            }
        }
    }

    /// Groups the places as the settings say now.
    pub(crate) fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let wanted = self.wanted_grouping(context);
        if mem::replace(&mut self.chosen_grouping, wanted) != wanted {
            self.arrange(context);
            context.notify();
        }
    }

    /// Puts the places in order and in groups, and leaves out those that the scope and the search text hide. Many are arranged in the background; what is shown
    /// stays until that is done, and what changes meanwhile is taken up afterwards.
    fn arrange(&mut self, context: &mut Context<'_, Self>) {
        if let Some(arranging) = &mut self.arranging {
            arranging.is_outdated = true;
            return;
        }
        let request = ArrangementRequest { grouping: self.chosen_grouping, scope: self.scope_now.1.clone(), text: self.text.clone() };
        if self.places.count() <= MOST_ARRANGED_AT_ONCE {
            let arrangement = SymbolResultArrangement::new(&self.places, &request);
            self.show_arrangement(arrangement, context);
            return;
        }
        let guard = self.grouping.begin();
        let places = self.places.clone();
        let work = context.background_spawn(async move { SymbolResultArrangement::new(&places, &request) });
        let task = context.spawn(async move |results, task_context| {
            let arrangement = work.await;
            drop(guard);
            let shown = results.update(task_context, |this, update_context| {
                let is_outdated = this.arranging.take().is_some_and(|arranging| arranging.is_outdated);
                this.show_arrangement(arrangement, update_context);
                if is_outdated {
                    this.arrange(update_context);
                }
                this.end_list(update_context);
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "a results window closed before its places were arranged");
            }
        });
        self.arranging = Some(ArrangingWork { _task: task, is_outdated: false });
    }

    /// Shows the places as `arrangement` has them.
    fn show_arrangement(&mut self, arrangement: SymbolResultArrangement, context: &mut Context<'_, Self>) {
        for group in arrangement.groups() {
            let next = self.group_numbers.len();
            self.group_numbers.entry(group.id()).or_insert(next);
        }
        let rows = self.rows_of(arrangement);
        let earlier = mem::replace(&mut self.rows, rows);
        drop_in_background(earlier, context);
        context.notify();
    }

    /// Returns the rows that show the places as `arrangement` has them.
    pub(crate) fn rows_of(&self, arrangement: SymbolResultArrangement) -> SymbolResultsRows {
        let group_numbers = arrangement.groups().iter().filter_map(|group| self.number_of_group(&group.id())).collect();
        self.make_rows(ArrangedPlaces {
            places: self.places.clone(),
            arrangement: Arc::new(arrangement),
            group_numbers,
            definitions: self.definitions.clone(),
            solution_folder: self.solution_folder.clone(),
        })
    }

    /// Returns the rows of `arranged`, as the list view or the collapsed groups want them.
    fn make_rows(&self, arranged: ArrangedPlaces) -> SymbolResultsRows {
        if self.is_list_view && !self.is_by_file() { SymbolResultsRows::without_headings(arranged) } else { SymbolResultsRows::new(arranged, &self.collapsed) }
    }

    /// Makes the rows again after a group was collapsed or expanded, the look was changed, or the places have moved.
    fn renew_rows(&mut self) {
        let shown = self.rows.arranged();
        let arranged = ArrangedPlaces { places: self.places.clone(), definitions: self.definitions.clone(), ..shown.clone() };
        self.rows = self.make_rows(arranged);
    }

    /// Returns the number of the group that commands and the state call `id`.
    pub(crate) fn number_of_group(&self, id: &str) -> Option<usize> {
        self.group_numbers.get(id).copied()
    }

    /// Collapses the group `id` when it is expanded and expands it when it is collapsed.
    ///
    /// # Errors
    ///
    /// Returns an error when the results have no group of that name.
    pub(crate) fn toggle_group(&mut self, id: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = self.shown_group(id)?;
        if !self.collapsed.remove(&number) {
            self.collapsed.insert(number);
        }
        self.renew_rows();
        context.notify();
        Ok(())
    }

    /// Collapses every group (REFHINT-050).
    pub(crate) fn collapse_all(&mut self, context: &mut Context<'_, Self>) {
        self.collapsed.extend(self.rows.arranged().group_numbers.iter().copied());
        self.renew_rows();
        context.notify();
    }

    /// Returns whether the places shown stand in groups.
    pub(crate) fn has_groups(&self) -> bool {
        !self.rows.arranged().group_numbers.is_empty() && (self.is_by_file() || !self.is_list_view)
    }

    /// Returns the ids of the groups that are collapsed.
    pub(crate) fn collapsed_ids(&self) -> Vec<String> {
        self.group_numbers.iter().filter(|(_, number)| self.collapsed.contains(number)).map(|(id, _)| id.clone()).collect()
    }

    /// Returns the declaration whose uses are listed by file, where it is now, or `None` for the results of a command.
    pub(crate) fn listed_now(&self) -> Option<ListedDeclaration> {
        let listed = self.listed.as_ref()?;
        Some(ListedDeclaration { place: listed.place_after(&self.places.edits()), first_edit: self.places.next_edit(), ..listed.clone() })
    }

    /// Returns whether the places are listed by file, without a toolbar and columns (REFHINT-054).
    pub(crate) const fn is_by_file(&self) -> bool {
        self.listed.is_some()
    }

    /// Returns the number of the group `id` when some of its places are shown.
    fn shown_group(&self, id: &str) -> Result<usize, String> {
        let number = self.number_of_group(id).filter(|number| self.rows.arranged().group_numbers.contains(number));
        number.ok_or_else(|| format!("the results have no group called {id}"))
    }

    /// Selects the row named by `row` or `group` in the way `change` says. A place whose group is collapsed is not among the rows shown, so its groups are
    /// expanded first (GODEF-014).
    ///
    /// # Errors
    ///
    /// Returns an error when neither or both are given, or when there is no such place or group, or it is not shown.
    pub(crate) fn select(&mut self, row: Option<usize>, group: Option<&str>, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = match (row, group) {
            (Some(row), None) => {
                if row >= self.places.count() {
                    return Err(format!("the results have no row {row}"));
                }
                self.expand_groups_of(row);
                SymbolResultKey::Location(row)
            }
            (None, Some(id)) => SymbolResultKey::Group(self.shown_group(id)?),
            (Some(_), Some(_)) => return Err("write either row or group, not both".to_owned()),
            (None, None) => return Err("write row or group".to_owned()),
        };
        if self.rows.position(key).is_none() {
            return Err("the row is not shown: the scope, the text in the search box or a collapsed group hides it".to_owned());
        }
        self.select_key(key, change, context);
        Ok(())
    }

    /// Selects the row `key` in the way `change` says.
    pub(crate) fn select_key(&mut self, key: SymbolResultKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let rows = self.rows.clone();
        let discarded = self.selection.select(&rows, key, change);
        drop_in_background((discarded, rows), context);
        context.notify();
    }

    /// Expands the groups that the place `index` is in.
    fn expand_groups_of(&mut self, index: usize) {
        if self.collapsed.is_empty() {
            return;
        }
        let shown = self.rows.arranged();
        let Some(position) = shown.arrangement.position(index) else { return };
        let around = |group: &SymbolResultGroup| (group.first..group.first.saturating_add(group.count)).contains(&position);
        let groups = shown.arrangement.groups().iter().zip(shown.group_numbers.iter());
        let numbers: Vec<usize> = groups.filter(|(group, _)| around(group)).map(|(_, number)| *number).collect();
        let count_before = self.collapsed.len();
        self.collapsed.retain(|number| !numbers.contains(number));
        if self.collapsed.len() != count_before {
            self.renew_rows();
        }
    }

    /// Returns the row that opening `row` should go to, or the one that is selected when `row` is `None`.
    ///
    /// # Errors
    ///
    /// Returns an error when there is no such row or no row is selected.
    pub(crate) fn key_to_open(&self, row: Option<usize>) -> Result<SymbolResultKey, String> {
        match row {
            Some(row) if row < self.places.count() => Ok(SymbolResultKey::Location(row)),
            Some(row) => Err(format!("the results have no row {row}")),
            None => self.selection.current_selected(&self.rows).ok_or_else(|| "no result is selected".to_owned()),
        }
    }

    /// Returns where the row `key` leads: a place to itself, the heading of a definition to the declaration (FINDREF-014).
    ///
    /// # Errors
    ///
    /// Returns an error when there is no such row, or when the definition is one of a library, which has no declaration to go to.
    pub(crate) fn destination_of(&self, key: SymbolResultKey) -> Result<RowDestination, String> {
        match key {
            SymbolResultKey::Location(index) => {
                let entry = self.places.get(index).ok_or_else(|| format!("the results have no row {index}"))?;
                Ok(RowDestination::Place(Arc::clone(&entry.file.path), self.places.span(entry).start))
            }
            SymbolResultKey::Group(number) => {
                let group = self.rows.group(number).ok_or_else(|| "the heading is not shown".to_owned())?;
                let Some(definition) = group.definition.filter(|_| group.named == GroupLevel::Definition) else { return Ok(RowDestination::Fold(number)) };
                let declaration = self.definitions.declaration(definition, &self.places.edits());
                let (path, place) = declaration.ok_or_else(|| "The definition is in a library, so there is no declaration to go to.".to_owned())?;
                Ok(RowDestination::Place(path, place))
            }
        }
    }

    /// Returns the row that Next Location or Previous Location, as `direction` says, goes to: the next result or heading of a definition, from the top again
    /// after the last one (FINDREF-015).
    pub(crate) fn next_stop(&self, direction: SortDirection) -> Option<SymbolResultKey> {
        let count = self.rows.row_count();
        let current = self.selection.current(&self.rows).and_then(|key| self.rows.position(key));
        let position_after = |steps: usize| match (direction, current) {
            (SortDirection::Down, None) => steps.saturating_sub(1),
            (SortDirection::Down, Some(position)) => position.saturating_add(steps).checked_rem(count).unwrap_or_default(),
            (SortDirection::Up, None) => count.saturating_sub(steps),
            (SortDirection::Up, Some(position)) => position.saturating_add(count).saturating_sub(steps).checked_rem(count).unwrap_or_default(),
        };
        (1..=count).map(position_after).find(|position| self.is_stop(*position)).and_then(|position| self.rows.key_at(position))
    }

    /// Returns whether the shown heading of the group with the number `number` names a definition, and not a project.
    pub(crate) fn is_definition_heading(&self, number: usize) -> bool {
        self.rows.group(number).is_some_and(|group| group.named == GroupLevel::Definition)
    }

    /// Returns whether F8 stops at the row at `position`.
    fn is_stop(&self, position: usize) -> bool {
        match self.rows.row_at(position) {
            Some(SymbolResultRowRef::Location(_)) => true,
            Some(SymbolResultRowRef::Group(group)) => group.named == GroupLevel::Definition,
            None => false,
        }
    }

    /// Returns whether there is a row to go to.
    pub(crate) fn has_places_shown(&self) -> bool {
        !self.rows.arranged().arrangement.order().is_empty()
    }

    /// Returns the selected results as the list view writes them, one line each, for somebody with `access` (FINDREF-017).
    ///
    /// # Errors
    ///
    /// Returns that no result is selected, or why an agent cannot copy: one is in a file from a closed folder (MCPOPTIONS-054), or is a reference that it is
    /// not told of (FINDREF-022).
    pub(crate) fn text_to_copy(&self, access: &FileAccess) -> Result<String, String> {
        let selected = self.selection.positions(&self.rows).into_iter().filter_map(|position| self.rows.entry_at(position));
        let mut lines = Vec::new();
        for entry in selected {
            let destination = self.destination(entry.file.number);
            access.check_not_closed(&entry.file.path, destination)?;
            if self.searched() == SearchedRelation::References {
                access.check_told_file(&entry.file.path, destination)?;
            }
            lines.push(result_line(&self.rows, entry));
        }
        if lines.is_empty() { Err("No result is selected.".to_owned()) } else { Ok(lines.join("\n")) }
    }

    /// Returns whether a result is selected among the rows shown.
    pub(crate) fn has_selected_result(&self) -> bool {
        self.selection.keys().any(|key| matches!(key, SymbolResultKey::Location(_)) && self.rows.position(key).is_some())
    }

    /// Shows only the places in `scope`, and follows the documents that it depends on (FINDREF-017).
    pub(crate) fn set_scope(&mut self, scope: SymbolResultScope, context: &mut Context<'_, Self>) {
        self.scope = scope;
        let documents = main_document_well(context).filter(|_| scope != SymbolResultScope::EntireSolution);
        self.documents_subscription = documents.map(|well| context.observe(&well, |this, _, observer_context| this.follow_scope(observer_context)));
        self.follow_scope(context);
    }

    /// Shows the places that are in the scope now.
    fn follow_scope(&mut self, context: &mut Context<'_, Self>) {
        let (in_scope, name) = self.scope.now(context);
        let has_changed = self.scope_now.1 != in_scope;
        if has_changed || self.scope_now.0 != name {
            self.scope_now = (name, in_scope);
            context.notify();
        }
        if has_changed {
            self.arrange(context);
        }
    }

    /// Shows only the places that have `text` in one of their columns (FINDREF-019).
    pub(crate) fn set_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        if self.text != text {
            text.clone_into(&mut self.text);
            self.arrange(context);
            context.notify();
        }
    }

    /// Shows all places again (FINDREF-017).
    pub(crate) fn clear_filters(&mut self, context: &mut Context<'_, Self>) {
        self.text.clear();
        self.scope_now = (String::new(), PlacesInScope::All);
        self.scope = SymbolResultScope::default();
        self.documents_subscription = None;
        self.arrange(context);
        context.notify();
    }

    /// Returns whether the scope or the search text can hide places.
    pub(crate) fn has_filters(&self) -> bool {
        self.scope != SymbolResultScope::EntireSolution || !self.text.is_empty()
    }

    /// Shows the places as plain text, or in columns again (FINDREF-017).
    pub(crate) fn toggle_list_view(&mut self, context: &mut Context<'_, Self>) {
        self.is_list_view = !self.is_list_view;
        self.renew_rows();
        context.notify();
    }

    /// Returns whether the places are shown as plain text.
    pub(crate) const fn is_list_view(&self) -> bool {
        self.is_list_view
    }

    /// Returns the file at `path` when it has places or declarations here.
    pub(crate) fn file(&self, path: &Path) -> Option<Arc<SymbolResultFile>> {
        self.files.find(path).map(Arc::clone)
    }

    /// Returns the places, which grow while a search runs.
    pub(crate) const fn places(&self) -> &SymbolResultPlaces {
        &self.places
    }

    /// Takes over the places of `moved`, whose edits before the one with the number `end` in the file at `path` are in their lines and columns now, unless
    /// they are those of an earlier search with another `generation`.
    pub(crate) fn take_moved(&mut self, moved: &SymbolResultPlaces, generation: u64, (end, path, edits): (u64, &Path, &EditLog)) {
        if self.generation == generation {
            self.places.take_moved(moved);
            self.definitions.move_to(end, path, edits);
            if let Some(listed) = &mut self.listed {
                listed.move_to(end, path, edits);
            }
            self.renew_rows();
        }
    }

    /// Returns the short name of the symbol the results are for.
    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    /// Returns what an agent needs to read the name of the symbol, and whatever repeats it.
    pub(crate) const fn symbol_needs(&self) -> &ReadingNeeds {
        &self.symbol_needs
    }

    /// Returns what was looked for.
    pub(crate) const fn searched(&self) -> SearchedRelation {
        self.searched
    }

    /// Returns the text of the window's tab for the results: the symbol and what was looked for (GODEF-004, FINDREF-003).
    pub(crate) fn tab_title(&self) -> String {
        if let Some(listed) = &self.listed {
            return format!("References - {}", listed.name);
        }
        if self.symbol.is_empty() && self.searched == SearchedRelation::References {
            return NO_SYMBOL_TITLE.to_owned();
        }
        format!("'{}' {}", self.symbol, self.searched.name())
    }

    /// Returns the title bar's text for the results: what the tab says, and the scope (GODEF-004, FINDREF-017).
    pub(crate) fn title(&self) -> String {
        if self.is_by_file() {
            return self.tab_title();
        }
        if self.symbol.is_empty() && self.searched == SearchedRelation::References {
            return NO_SYMBOL_TITLE.to_owned();
        }
        let scope = if self.scope == SymbolResultScope::EntireSolution { self.scope.label() } else { &self.scope_now.0 };
        format!("{} - {scope}", self.tab_title())
    }

    /// Returns the sentence that stands in place of the list when nothing was found (FINDREF-012), for whoever is told of `count` places.
    pub(crate) fn message(&self, count: usize) -> Option<String> {
        let is_empty = self.searched == SearchedRelation::References && !self.is_searching() && self.problem().is_none() && count == 0;
        if let Some(listed) = self.listed.as_ref().filter(|_| is_empty) {
            return Some(format!("No references to '{}' were found.", listed.name));
        }
        is_empty.then(|| match self.symbol.as_str() {
            "" => "There is no symbol at the caret.".to_owned(),
            symbol => format!("No references to '{symbol}' were found."),
        })
    }

    /// Returns why the search has not found everything, or `None` when it runs or has finished.
    pub(crate) const fn problem(&self) -> Option<&Guarded<String>> {
        match &self.progress {
            SearchProgress::Unfinished(problem) => Some(problem),
            SearchProgress::Complete | SearchProgress::Running | SearchProgress::Limited => None,
        }
    }

    /// Returns whether a search still runs.
    pub(crate) const fn is_searching(&self) -> bool {
        matches!(self.progress, SearchProgress::Running)
    }

    /// Returns whether there are more places than the search told.
    pub(crate) const fn has_more(&self) -> bool {
        matches!(self.progress, SearchProgress::Limited)
    }

    /// Returns where the path of the file with the number `number` leads, when that is known by now.
    pub(crate) fn destination(&self, number: usize) -> Option<&PathDestination> {
        self.destinations.get(&number)
    }

    /// Returns whether it is known of every file where its path leads.
    pub(crate) fn knows_all_destinations(&self) -> bool {
        self.destinations.len() >= self.files.count()
    }

    /// Returns the definitions whose uses the places are.
    pub(crate) const fn definitions(&self) -> &SymbolReferenceDefinitions {
        &self.definitions
    }

    /// Returns how the places are grouped.
    pub(crate) const fn grouping(&self) -> SymbolResultGrouping {
        self.chosen_grouping
    }

    /// Returns the scope whose places are shown.
    pub(crate) const fn scope(&self) -> SymbolResultScope {
        self.scope
    }

    /// Returns the text that the shown places have.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns the rows shown now.
    pub(crate) fn rows(&self) -> SymbolResultsRows {
        self.rows.clone()
    }

    /// Returns which rows are selected.
    pub(crate) fn selection(&self) -> &ListSelection<SymbolResultsRows> {
        &self.selection
    }

    /// Returns how often new results replaced the old ones.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns whether the group with the number `number` is collapsed.
    pub(crate) fn is_collapsed(&self, number: usize) -> bool {
        self.collapsed.contains(&number)
    }

    /// Returns whether the row `key` is selected and among the rows shown: a place whose group is collapsed is not on the screen, so it is not (GODEF-014).
    pub(crate) fn is_selected(&self, key: SymbolResultKey) -> bool {
        self.selection.contains(key) && self.rows.position(key).is_some()
    }

    /// Returns the position among all entries of the place that was selected last, or `None` when nothing is selected, the row that was selected last is a
    /// heading, or its group is collapsed (GODEF-014).
    pub(crate) fn selected_location(&self) -> Option<usize> {
        match self.selection.current_selected(&self.rows)? {
            SymbolResultKey::Location(index) => Some(index),
            SymbolResultKey::Group(_) => None,
        }
    }
}

/// Returns the entries and groups of `locations`: one group per project, ordered by project name ignoring case with [`MISCELLANEOUS_PROJECT`] last, and
/// within each group the order of `locations`.
pub(crate) fn grouped_entries(locations: &[SymbolLocation], mut project_of: impl FnMut(&Path) -> String) -> (Vec<SymbolResultEntry>, Vec<SymbolResultGroup>) {
    let mut by_project: HashMap<String, Vec<SymbolResultEntry>> = HashMap::new();
    // Each file is asked for once, however many places it holds.
    let mut known_files: HashMap<&Path, (Arc<SymbolResultFile>, String)> = HashMap::new();
    for location in locations {
        let number = known_files.len();
        let (file, project) = known_files
            .entry(location.path.as_path())
            .or_insert_with(|| (Arc::new(SymbolResultFile::new(number, &location.path)), project_of(&location.path)))
            .clone();
        by_project.entry(project.clone()).or_default().push(SymbolResultEntry::new(location, file, project));
    }
    let mut names: Vec<String> = by_project.keys().cloned().collect();
    names.sort_by(|first, second| compare_projects(first, second));
    let mut entries = Vec::with_capacity(locations.len());
    let mut groups = Vec::with_capacity(names.len());
    for name in names {
        let Some(mut of_project) = by_project.remove(&name) else { continue };
        let first = entries.len();
        let count = of_project.len();
        entries.append(&mut of_project);
        groups.push(SymbolResultGroup::of_project(name, first, count));
    }
    (entries, groups)
}

/// Orders project names by their names ignoring case, with [`MISCELLANEOUS_PROJECT`] last.
pub(crate) fn compare_projects(first: &str, second: &str) -> Ordering {
    let first_miscellaneous = first == MISCELLANEOUS_PROJECT;
    let second_miscellaneous = second == MISCELLANEOUS_PROJECT;
    first_miscellaneous.cmp(&second_miscellaneous).then_with(|| first.to_lowercase().cmp(&second.to_lowercase())).then_with(|| first.cmp(second))
}

#[cfg(test)]
#[path = "../tests/unit/symbol_results.rs"]
mod tests;
