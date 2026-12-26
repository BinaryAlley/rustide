//! The [`ResultSet`] type.

use std::{
    collections::{BTreeSet, VecDeque},
    mem, slice,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, EventEmitter, Subscription, Task};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_text::TextSnapshot;
use rustide_text_search::TextPattern;
use rustide_user_interface::{
    AgentPermissions, ColumnSorting, CommandDispatcher, DocumentEditsEvent, FileAccess, FileSearchOutcome, FileSearches, ListSelection, NewText,
    SettingsRegistry, SharedSearch, StatePart, StatusMessage, drop_in_background,
};
use rustide_workspace::EditLog;
use serde_json::Value;

use crate::{
    active_search::{ActiveSearch, SearchStatus},
    column_filters::FilteredColumn,
    edited_files::EditedFile,
    grouping::{GROUP_BY_SETTING, Grouping, LIST_VIEW_SETTING},
    path_key::PathKey,
    places_to_look_in::{PlacesToLookIn, key_of},
    refusal::Refusal,
    result_filters::ResultFilters,
    result_list::{MovedPlaces, PlacesToMove, ResultList},
    result_rows::ResultRows,
    result_showing::{HidingResults, ShowingResults},
    results_toolbar::{description, summary},
    row_order::RowOrder,
    search_access::SearchAccess,
    search_choices::SearchChoices,
    search_place::SearchPlace,
    search_run::SearchRun,
    searched_text_part::SearchedTextPart,
};

/// How long results are collected before the next time they are shown: about a frame. The first ones show at once.
const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// How long the edits of documents are collected before the results follow them.
const FOLLOW_DELAY: Duration = Duration::from_millis(250);

/// How many ids of results each window has: more than it can ever use, and for all windows few enough that JSON writes each exactly.
const ID_COUNT: u64 = 1 << 48;

/// The results in one window (FINDFILES-030, FINDFILES-073): the search that found them, running or ended, what is selected and what is shown of them.
///
/// Files are found, read and searched on other threads ([`SearchRun`]). The user interface thread takes over what they found at most once a frame, which costs
/// the same however many files there are, and tells the observers.
#[derive(Debug)]
pub(crate) struct ResultSet {
    /// The number of the window, from 1 on.
    pub(crate) number: usize,
    /// Whether the window is there: from its first search until the user closes it.
    pub(crate) is_open: bool,
    /// Whether the next search leaves the results alone.
    pub(crate) is_kept: bool,
    /// The places to look in.
    pub(crate) places: PlacesToLookIn,
    /// The search that the results belong to, or the last one when there were several.
    pub(crate) search: Option<ActiveSearch>,
    /// All searches whose results are here, the last one included.
    searches: Vec<PlannedSearch>,
    /// Those of them that Refresh has still to run again, after the one that runs, with what whoever asked for it may read.
    waiting: VecDeque<(PlannedSearch, Arc<SearchAccess>)>,
    /// The results.
    pub(crate) results: ResultList,
    /// The rows of the results that are selected.
    pub(crate) selection: ListSelection<ResultRows>,
    /// What decides which results are shown.
    pub(crate) filters: ResultFilters,
    /// Which groups they stand in.
    pub(crate) grouping: Grouping,
    /// The groupings that were used since the window opened beside those that are always offered, in the order in which they were (FINDFILES-088).
    pub(crate) used_groupings: Vec<Grouping>,
    /// The column that they are sorted by inside of their groups (FINDFILES-090). It stays for the next search until the window is closed.
    pub(crate) sorting: Option<ColumnSorting>,
    /// Whether they are shown as plain text, in no groups then (FINDFILES-036).
    pub(crate) is_list_view: bool,
    /// Hides all values of a column in the background, while that takes long.
    pub(crate) hiding: Option<HidingResults>,
    /// Finds out in the background which results are shown, while that takes long.
    pub(crate) showing: Option<ShowingResults>,
    /// The edits that results do not follow yet, or that a search which runs has to know, and those that were not saved, which closing a document can take
    /// back; by the keys of the documents.
    pub(crate) edits: EditLog,
    /// The keys of the documents with edits that results do not follow yet.
    edited: BTreeSet<PathKey>,
    /// Makes the results follow the edits, while there are some to follow.
    catching_up: Option<Task<()>>,
    /// The subscriptions to the documents and the settings.
    _subscriptions: [Subscription; 2],
}

/// What is searched for, and where.
#[derive(Debug, Clone)]
pub(crate) struct PlannedSearch {
    /// What.
    pub(crate) choices: SearchChoices,
    /// Where.
    pub(crate) place: SearchPlace,
}

/// What a search does with the results that are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EarlierResults {
    /// It takes their place.
    Replaced,
    /// It adds its own to them.
    Kept,
}

/// The user wants the list with the values of this column (FINDFILES-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnFilterRequested(pub(crate) FilteredColumn);

impl EventEmitter<ColumnFilterRequested> for ResultSet {}

impl ResultSet {
    /// Creates the results of the window with the number `number`, which is not there yet. They know the `edits` that were made before.
    pub(crate) fn new(number: usize, places: PlacesToLookIn, edits: EditLog, context: &mut Context<'_, Self>) -> Self {
        let documents = places.documents().clone();
        let first_id = u64::try_from(number.saturating_sub(1)).unwrap_or_default().saturating_mul(ID_COUNT);
        let (grouping, is_list_view) = (SettingsRegistry::get(context, &GROUP_BY_SETTING), SettingsRegistry::get(context, &LIST_VIEW_SETTING));
        let order = if is_list_view { RowOrder::TEXT } else { RowOrder::table(grouping) };
        Self {
            number,
            is_open: false,
            is_kept: false,
            places,
            search: None,
            searches: Vec::new(),
            waiting: VecDeque::new(),
            results: ResultList::new(first_id, edits.next_number()).ordered(order),
            selection: ListSelection::default(),
            filters: ResultFilters::default(),
            grouping,
            used_groupings: Vec::new(),
            sorting: None,
            is_list_view,
            hiding: None,
            showing: None,
            edits,
            edited: BTreeSet::new(),
            catching_up: None,
            _subscriptions: [
                context.observe(&documents, |this: &mut Self, _, observer_context| this.follow_documents(observer_context)),
                context.observe_global::<SettingsRegistry>(Self::follow_settings),
            ],
        }
    }

    /// Returns whether a search or a replacement runs.
    pub(crate) fn is_running(&self) -> bool {
        self.search.as_ref().is_some_and(ActiveSearch::is_running)
    }

    /// Returns whether the window still has something to do: a search or a replacement runs, or the rows of the results are still put together, which can go
    /// on after the last file was searched (FINDFILES-031).
    pub(crate) fn is_at_work(&self) -> bool {
        self.is_running() || self.showing.is_some()
    }

    /// Returns whether a replacement runs.
    pub(crate) fn is_replacing(&self) -> bool {
        self.search.as_ref().is_some_and(ActiveSearch::is_replacing)
    }

    /// Returns whether there are results.
    pub(crate) const fn has_results(&self) -> bool {
        self.results.count() > 0
    }

    /// Returns whether there is a search that can run again.
    pub(crate) const fn has_searched(&self) -> bool {
        self.search.is_some()
    }

    /// Starts looking for `pattern`, as `planned` says, as the operation `operation`, in place of the search that runs (FINDFILES-022). `earlier` says what
    /// becomes of the results that are there.
    ///
    /// # Errors
    ///
    /// Returns why nothing was started. Then nothing has changed.
    pub(crate) fn start_search(
        &mut self,
        operation: u64,
        (planned, pattern): (PlannedSearch, TextPattern),
        earlier: EarlierResults,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let access = self.places.access(&planned.place, context)?;
        let run = self.begin_run(&planned, pattern, access, context)?;
        let mut summary_before = None;
        match earlier {
            EarlierResults::Replaced => self.empty_results(context),
            EarlierResults::Kept => {
                summary_before = self.search.as_ref().map(|search| summary(search, &self.results));
                self.end_search(SearchStatus::Stopped, context);
                self.waiting.clear();
                self.results.begin_part(self.edits.next_number());
            }
        }
        self.searches.push(planned.clone());
        self.follow_places(context);
        self.follow_run(run, operation, (planned, None), context);
        if let Some(search) = &mut self.search {
            search.summary_before = summary_before;
        }
        Ok(())
    }

    /// Runs all searches of the results again in the same places (FINDFILES-038, FINDFILES-041, FINDFILES-073), on behalf of whoever asks now, as the operation
    /// `operation`. The filters stay (FINDFILES-072).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started, which for an agent can be that it may not read the results.
    pub(crate) fn refresh(&mut self, operation: u64, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_reading(context)?;
        let moved = |planned: &PlannedSearch| Ok(PlannedSearch { choices: planned.choices.clone(), place: PlacesToLookIn::moved(&planned.place, context)? });
        let searches: Vec<PlannedSearch> = self.searches.iter().map(moved).collect::<Result<_, String>>()?;
        let last = searches.last().cloned().ok_or_else(|| "There is no search to run again.".to_owned())?;
        let with_access = |planned: PlannedSearch| {
            // Places that are gone are noticed before anything is.
            self.places.files_in(&planned.place, &planned.choices, context)?;
            let access = self.places.access(&planned.place, context)?;
            Ok((planned, access))
        };
        let mut waiting: VecDeque<(PlannedSearch, Arc<SearchAccess>)> = searches.iter().cloned().map(with_access).collect::<Result<_, String>>()?;
        let Some((first, access)) = waiting.pop_front() else { return Ok(()) };
        let pattern = SharedSearch::pattern_of(context, &first.choices.query)?;
        let run = self.begin_run(&first, pattern, access, context)?;
        self.finish_hiding(context);
        let filters = self.filters.clone();
        self.empty_results(context);
        self.filters = filters;
        self.searches = searches;
        self.waiting = waiting;
        self.follow_places(context);
        self.follow_run(run, operation, (last, None), context);
        Ok(())
    }

    /// Returns the texts of tool windows that were searched, the last one first.
    pub(crate) fn searched_tool_windows(&self) -> impl Iterator<Item = &SearchedTextPart> {
        self.searches.iter().rev().filter_map(|planned| match &planned.place {
            SearchPlace::Part(part) => part.tool_window().map(|_| part),
            SearchPlace::Solution
            | SearchPlace::Project(_)
            | SearchPlace::Folder(_)
            | SearchPlace::Folders(_)
            | SearchPlace::OpenDocuments
            | SearchPlace::Document(_) => None,
        })
    }

    /// Checks whether whoever asks right now may read the results: not an agent while some of them are from a text that is withheld from it, or a text was
    /// looked for that is (DEBUGRUN-082). Every command that goes by the results asks this first, so that its answer does not tell whether there are any.
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of them.
    pub(crate) fn check_reading(&self, app: &App) -> Result<(), String> {
        self.searches.iter().try_for_each(|planned| AgentPermissions::check_needs(app, planned.choices.query.needs()))?;
        self.searched_tool_windows().try_for_each(|part| part.check_reading(app))
    }

    /// Empties the results for those of a replacement.
    pub(crate) fn begin_replacement(&mut self, context: &mut Context<'_, Self>) {
        self.empty_results(context);
        self.results = mem::take(&mut self.results).for_replacement();
    }

    /// Shows what the replacement `run` does, which replaces the matches of `planned` by `new_text`, as the operation `operation`, after
    /// [`Self::begin_replacement`].
    pub(crate) fn follow_replacement(
        &mut self,
        run: SearchRun,
        operation: u64,
        (planned, new_text): (PlannedSearch, NewText),
        context: &mut Context<'_, Self>,
    ) {
        self.searches.push(planned.clone());
        self.follow_run(run, operation, (planned, Some(new_text)), context);
    }

    /// Ends the search that runs (FINDFILES-021), if one does. What was found stays. A replacement ends a moment later, with the files that it is changing.
    pub(crate) fn stop(&mut self, context: &mut Context<'_, Self>) {
        self.waiting.clear();
        if let Some(replacement) = self.search.as_ref().filter(|search| search.is_replacing()).and_then(ActiveSearch::run) {
            replacement.stop();
        } else {
            if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
                self.results.add(run.stop_and_take(), &self.edits);
            }
            self.end_search(SearchStatus::Stopped, context);
            self.show_added(context);
        }
        self.catch_up(context);
        context.notify();
    }

    /// Ends the search and gives the results up, because their window was closed (FINDFILES-073).
    pub(crate) fn give_up(&mut self, context: &mut Context<'_, Self>) {
        self.is_open = false;
        self.is_kept = false;
        self.used_groupings.clear();
        self.sorting = None;
        self.empty_results(context);
        context.notify();
    }

    /// Starts a run that looks for `pattern` in the place of `planned`, as far as `access` allows.
    fn begin_run(&self, planned: &PlannedSearch, pattern: TextPattern, access: Arc<SearchAccess>, context: &Context<'_, Self>) -> Result<SearchRun, String> {
        let files = self.places.files_in(&planned.place, &planned.choices, context)?;
        Ok(SearchRun::start(pattern, files, access, context.background_executor()))
    }

    /// Shows what `run` does as the operation `operation`, which searches as `planned` says, or replaces when there is a new text.
    fn follow_run(&mut self, run: SearchRun, operation: u64, (planned, new_text): (PlannedSearch, Option<NewText>), context: &mut Context<'_, Self>) {
        let is_of_the_user = !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_));
        let status = Self::running(run, context);
        let PlannedSearch { choices, place } = planned;
        let search = ActiveSearch { operation, status, choices, new_text, place, summary_before: None, is_continued: false, is_of_the_user };
        self.results.describe(&description(&search));
        self.search = Some(search);
        context.notify();
    }

    /// Returns the status of a search whose `run` is followed until it ends.
    fn running(mut run: SearchRun, context: &Context<'_, Self>) -> SearchStatus {
        let (news, ending) = (run.news(), run.take_ending());
        let following = context.spawn(async move |set, task_context| {
            while news.recv().await.is_ok() {
                if set.update(task_context, Self::take_over).is_err() {
                    return;
                }
                task_context.background_executor().timer(TAKE_OVER_INTERVAL).await;
            }
            let outcome = match ending {
                Some(ended) => ended.await,
                None => Ok(()),
            };
            if set.update(task_context, |this, update_context| this.finish_run(outcome, update_context)).is_err() {
                tracing::debug!("a search ended after its results were gone");
            }
        });
        SearchStatus::Running { run, following }
    }

    /// Takes over what the search has found since the last time.
    fn take_over(&mut self, context: &mut Context<'_, Self>) {
        if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
            self.results.add(run.take(), &self.edits);
            self.results.add_replaced(run.take_replaced());
            self.show_added(context);
            context.notify();
        }
    }

    /// Goes on with the next search that Refresh runs again after the threads of one have ended, or ends as `outcome` says.
    fn finish_run(&mut self, outcome: Result<(), String>, context: &mut Context<'_, Self>) {
        self.take_over(context);
        let was_stopped = self.search.as_ref().and_then(ActiveSearch::run).is_some_and(SearchRun::is_stopped);
        let next = if outcome.is_ok() && !was_stopped { self.waiting.pop_front() } else { None };
        let ended = match next.map(|waiting| self.go_on_with(waiting, context)) {
            Some(Ok(())) => return,
            Some(Err(message)) => Err(message),
            None => outcome,
        };
        self.waiting.clear();
        let status = match ended {
            Ok(()) => {
                if let Some(replaced) = self.results.replaced() {
                    let message = replaced.message(was_stopped);
                    StatusMessage::set_guarded(context, self.guarded(message));
                }
                if was_stopped { SearchStatus::Stopped } else { SearchStatus::Finished }
            }
            Err(message) => {
                Refusal::show(context, self.guarded(message));
                if self.search.as_ref().is_some_and(|search| search.is_continued) { SearchStatus::Stopped } else { SearchStatus::Refused }
            }
        };
        self.end_search(status, context);
        // What came while the rows rested is shown now.
        self.show_added(context);
        self.catch_up(context);
        context.notify();
    }

    /// Returns `message`, which says how the search went, as guarded as what it looked for.
    fn guarded(&self, message: String) -> Guarded<String> {
        let of_query = self.search.as_ref().map(|search| search.choices.query.with_value(()));
        of_query.unwrap_or_default().with_value(message)
    }

    /// Looks for what `planned` says, too, as part of the same operation.
    fn go_on_with(&mut self, (planned, access): (PlannedSearch, Arc<SearchAccess>), context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(search) = &mut self.search {
            search.is_continued = true;
        }
        let pattern = SharedSearch::pattern_of(context, &planned.choices.query)?;
        let run = self.begin_run(&planned, pattern, access, context)?;
        self.results.begin_part(self.edits.next_number());
        let status = Self::running(run, context);
        if let Some(search) = &mut self.search
            && let SearchStatus::Running { run: ended, following } = mem::replace(&mut search.status, status)
        {
            drop(following);
            drop_in_background(ended, context);
        }
        Ok(())
    }

    /// Ends the search, if it runs, with `status`.
    fn end_search(&mut self, status: SearchStatus, context: &mut Context<'_, Self>) {
        if let Some(search) = self.search.as_mut().filter(|search| search.is_running())
            && let SearchStatus::Running { run, following } = mem::replace(&mut search.status, status)
        {
            run.stop();
            drop(following);
            let (operation, is_finished) = (search.operation, matches!(search.status, SearchStatus::Finished));
            // What the threads have not handed over yet can be much.
            drop_in_background(run, context);
            let outcome = if is_finished { self.outcome() } else { FileSearchOutcome::Stopped };
            FileSearches::report(context, operation, outcome);
        }
    }

    /// Returns what came of a search or a replacement that has gone through all files. Matches that could not be replaced are there all the same.
    fn outcome(&self) -> FileSearchOutcome<'static> {
        let listed = self.results.replaced().map_or_else(|| self.results.count(), |files| usize::try_from(files.replacement_count).unwrap_or(usize::MAX));
        let has_unwritten = self.results.replaced().is_some_and(|files| files.unwritten_count > 0);
        if listed == 0 && !has_unwritten { FileSearchOutcome::NotFound } else { FileSearchOutcome::Listed(listed) }
    }

    /// Ends the search, empties the results and forgets the filters.
    pub(crate) fn empty_results(&mut self, context: &mut Context<'_, Self>) {
        self.end_search(SearchStatus::Stopped, context);
        self.search = None;
        self.searches.clear();
        self.waiting.clear();
        drop_in_background(self.selection.clear(), context);
        self.catching_up = None;
        self.stop_showing(context);
        self.stop_hiding(context);
        drop_in_background(mem::take(&mut self.filters), context);
        let emptied = ResultList::new(self.results.next_id(), self.edits.next_number()).ordered(self.order());
        drop_in_background(mem::replace(&mut self.results, emptied), context);
        self.edits.forget_saved();
        self.edited.clear();
    }

    /// Takes note of what happened to a document, for the results in it (FINDFILES-039).
    pub(crate) fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        let (path, text) = match event {
            DocumentEditsEvent::Edited { path, after, .. } => (path, Some(after)),
            DocumentEditsEvent::Saved { path, .. } | DocumentEditsEvent::Discarded { path } => (path, None),
        };
        let key = key_of(path);
        let is_needed = self.is_running() || self.results.has_results_in(&key);
        match event {
            // This is noted at any time: when a search finds text that is not saved, closing the document takes back edits from before the search.
            DocumentEditsEvent::Edited { edit, .. } => self.edits.record(key.as_path(), slice::from_ref(edit)),
            DocumentEditsEvent::Saved { unsaved_count, .. } => self.edits.mark_saved(key.as_path(), unsaved_count),
            DocumentEditsEvent::Discarded { .. } => {
                self.edits.take_back_unsaved(key.as_path());
                // Places that are being worked out may follow the edits that are gone. The work begins again.
                self.catching_up = None;
                self.results.move_back(&key);
            }
        }
        if !matches!(event, DocumentEditsEvent::Saved { .. }) {
            self.tell_search(&key, text);
        }
        if is_needed {
            self.edited.insert(key);
            self.catch_up(context);
            context.notify();
        } else if text.is_none() {
            self.edits.forget_saved_in(key.as_path(), self.edits.next_number());
        }
    }

    /// Tells the search that runs that the document with the key `key` was edited, with its text, or `None` when it was closed without saving.
    fn tell_search(&self, key: &PathKey, text: Option<&TextSnapshot>) {
        let file = EditedFile { text: text.cloned(), first_edit: self.edits.next_number() };
        if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
            run.set_edited(key, file);
        }
    }

    /// Makes the results follow the edits after [`FOLLOW_DELAY`], unless that is under way. While something runs the edits are kept, because results that are
    /// still to come have to follow them too.
    fn catch_up(&mut self, context: &mut Context<'_, Self>) {
        if self.catching_up.is_some() || self.edited.is_empty() || self.is_running() {
            return;
        }
        self.catching_up = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(FOLLOW_DELAY).await;
            let Ok(Some((places, first_edit))) = service.update(task_context, |this, _| this.begin_catching_up()) else { return };
            let moved: Vec<MovedPlaces> = task_context.background_spawn(async move { places.into_iter().map(PlacesToMove::follow).collect() }).await;
            let caught_up = service.update(task_context, |this, update_context| {
                for places_of_file in moved {
                    this.results.move_to(places_of_file, &mut this.edits);
                }
                let Self { edited, edits, .. } = this;
                edited.retain(|key| edits.steps(key.as_path(), first_edit..u64::MAX).next().is_some());
                this.catching_up = None;
                this.follow_moved_places(update_context);
                this.catch_up(update_context);
                update_context.notify();
            });
            if caught_up.is_err() {
                tracing::debug!("the results were gone before they followed the edits");
            }
        }));
    }

    /// Returns the places that have to follow edits, and the number of the first edit that they do not follow then, after edits have come for a moment. While
    /// something runs it waits for its end.
    fn begin_catching_up(&mut self) -> Option<(Vec<PlacesToMove>, u64)> {
        if self.is_running() {
            self.catching_up = None;
            return None;
        }
        let first_edit = self.edits.next_number();
        let Self { edited, edits, results, .. } = self;
        // Edits that were kept for a search in case it would find something are not needed any more.
        for key in edited.iter().filter(|key| !results.has_results_in(key)) {
            edits.forget_saved_in(key.as_path(), first_edit);
        }
        edited.retain(|key| results.has_results_in(key));
        Some((results.places_to_move(edited, edits), first_edit))
    }

    /// Returns the state of the results with those of `part` (FINDFILES-062). Of a line in a file from a closed folder, or in a tool window about such a file,
    /// an agent is told only the place (MCPOPTIONS-054, OUTPUT-063).
    pub(crate) fn state(&self, part: StatePart, app: &App) -> Value {
        let mut state = self.results.to_json(part, &self.edits, &self.selection);
        if let Some(fields) = state.as_object_mut() {
            let access = FileAccess::now(app);
            if !access.is_unrestricted() {
                let results = fields.get_mut("results").and_then(Value::as_array_mut);
                for (position, result) in (part.start()..).zip(results.into_iter().flatten()) {
                    let withheld = self.results.at(position).and_then(|listed| listed.file.withheld_text(listed.result, &access, app));
                    if let Some((told, words)) = result.as_object_mut().zip(withheld) {
                        told.insert("text".to_owned(), Value::Null);
                        told.insert("highlights".to_owned(), Value::Null);
                        told.insert("withheld".to_owned(), words.into());
                    }
                }
            }
            fields.insert("search".to_owned(), self.search.as_ref().map_or(Value::Null, ActiveSearch::to_json));
        }
        state
    }
}
