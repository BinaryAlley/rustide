//! The [`FindInFiles`] type.

use std::{collections::BTreeSet, mem, path::PathBuf, rc::Rc, slice, time::Duration};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription, Task};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_text::{TextEdit, TextSnapshot, TextVersion};
use rustide_text_search::{TextPattern, quoted};
use rustide_user_interface::{
    CommandDispatcher, DocumentEdits, DocumentEditsEvent, DocumentWell, ListSelection, SettingsRegistry, SharedSearch, SolutionService, StatePart,
    StateRegistry, StatusMessage, TextStep, drop_in_background, open_at_place,
};
use rustide_workspace::EditLog;
use serde_json::{Value, json};

use crate::{
    active_search::{ActiveSearch, SearchStatus},
    active_step::{ActiveStep, StepStatus},
    edited_files::EditedFile,
    file_types::FileTypes,
    find_commands::register_find_commands,
    find_page::FindPage,
    find_step::{FindStep, FoundMatch, StepDirection, StepStart},
    grouping::{GROUP_BY_SETTING, Grouping},
    new_text::NewText,
    path_key::PathKey,
    places_to_look_in::{PlacesToLookIn, key_of},
    replacement::{ReplacementRequest, start_replacing},
    result_filters::ResultFilters,
    result_list::{MovedPlaces, PlacesToMove, ResultList},
    result_rows::ResultRows,
    result_showing::ShowingResults,
    search_choices::SearchChoices,
    search_place::SearchPlace,
    search_run::SearchRun,
    selected_match::SelectedMatch,
};

/// How long results are collected before the next time they are shown: about a frame. The first ones show at once.
const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// How long the edits of documents are collected before the results follow them.
const FOLLOW_DELAY: Duration = Duration::from_millis(250);

/// The state of the results (FINDFILES-062).
const RESULTS_STATE: &str = "find-in-files.results";

/// The state of what the next search does (FINDFILES-003).
const SEARCH_STATE: &str = "find-in-files.search";

/// Find in Files (specs/search/find-in-files.md): what to search for and where, the search that runs, and the list of what was found.
///
/// Files are found, read and searched on other threads ([`SearchRun`], [`FindStep`]). The user interface thread takes over what they found at most once a
/// frame, which costs the same however many files there are, and tells the observers.
#[derive(Debug)]
pub struct FindInFiles {
    /// The places to look in.
    pub(crate) places: PlacesToLookIn,
    /// The file of the solution that is open, to notice when it is closed.
    solution_path: Option<PathBuf>,
    /// The number of the last operation.
    last_operation: u64,
    /// The search that the results belong to, running or ended.
    pub(crate) search: Option<ActiveSearch>,
    /// The results.
    pub(crate) results: ResultList,
    /// The rows of the results that are selected.
    pub(crate) selection: ListSelection<ResultRows>,
    /// What decides which results are shown.
    pub(crate) filters: ResultFilters,
    /// Which groups they stand in.
    pub(crate) grouping: Grouping,
    /// Finds out in the background which results are shown, while that takes long.
    pub(crate) showing: Option<ShowingResults>,
    /// The page that the window shows.
    pub(crate) page: FindPage,
    /// What the user typed into the window since the last search, or `None` while the window shows the text that was searched for last.
    pub(crate) typed_text: Option<String>,
    /// The file types in the window when they are too long to search with, or `None` while it shows those that the user chose last.
    pub(crate) typed_file_types: Option<FileTypes>,
    /// The new text that the user typed into the window since the last replacement, or `None` while the window shows that of the last one.
    pub(crate) typed_new_text: Option<String>,
    /// The last find step, running or ended.
    step: Option<ActiveStep>,
    /// What is closed when the last replacement has ended, which can go on after something else is searched for.
    replacing: Option<Receiver<()>>,
    /// The edits that results do not follow yet, or that a search which runs has to know, and those that were not saved, which closing a document can take
    /// back; by the keys of the documents.
    pub(crate) edits: EditLog,
    /// The keys of the documents with edits that results do not follow yet.
    edited: BTreeSet<PathKey>,
    /// Makes the results follow the edits, while there are some to follow.
    catching_up: Option<Task<()>>,
    /// The subscriptions to the solution, which can be closed, to the documents and to the settings.
    _subscriptions: [Subscription; 3],
}

impl FindInFiles {
    /// Creates Find in Files over the open `solution` and the open `documents`, and registers its commands, states and settings.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of its commands, states or settings is already registered.
    pub fn create(solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>, app: &mut App) -> Result<Entity<Self>, CommandError> {
        let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
        SearchChoices::register_settings(app).map_err(duplicate)?;
        SettingsRegistry::register(app, &GROUP_BY_SETTING).map_err(duplicate)?;
        let service = app.new(|context| Self {
            places: PlacesToLookIn::new(solution, documents),
            solution_path: None,
            last_operation: 0,
            search: None,
            results: ResultList::default(),
            selection: ListSelection::default(),
            filters: ResultFilters::default(),
            grouping: SettingsRegistry::get(context, &GROUP_BY_SETTING),
            showing: None,
            page: FindPage::default(),
            typed_text: None,
            typed_file_types: None,
            typed_new_text: None,
            step: None,
            replacing: None,
            edits: EditLog::default(),
            edited: BTreeSet::new(),
            catching_up: None,
            _subscriptions: [
                context.observe(solution, |this: &mut Self, _, observer_context| this.follow_solution(observer_context)),
                context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
                context.observe_global::<SettingsRegistry>(Self::follow_grouping),
            ],
        });
        let followed = service.clone();
        DocumentEdits::follow(app, Rc::new(move |event, follower_app| followed.update(follower_app, |this, context| this.follow_edits(event, context))));
        register_find_commands(app, &service)?;
        Self::register_states(&service, app).map_err(duplicate)?;
        Ok(service)
    }

    /// Returns whether a search or a find step runs.
    pub(crate) fn is_running(&self) -> bool {
        self.search.as_ref().is_some_and(ActiveSearch::is_running) || self.step.as_ref().is_some_and(ActiveStep::is_running)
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

    /// Starts the search for every match of `choices` and returns the number of the operation (FINDFILES-020).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn find_all(&mut self, choices: SearchChoices, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let pattern = TextPattern::new(&choices.query)?;
        choices.file_types.check()?;
        let place = self.places.place(choices.look_in, context)?;
        self.keep(&choices, &place, context);
        self.start_search(choices, pattern, place, context)
    }

    /// Runs the search of the results again in the same place (FINDFILES-038, FINDFILES-041), on behalf of whoever asks now, and returns the number of the
    /// operation. The filters stay (FINDFILES-072).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn refresh(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let Some(search) = &self.search else { return Err("There is no search to run again.".to_owned()) };
        let (choices, place) = (search.choices.clone(), search.place.clone());
        let pattern = TextPattern::new(&choices.query)?;
        let filters = self.filters.clone();
        let operation = self.start_search(choices, pattern, place, context)?;
        self.filters = filters;
        Ok(operation)
    }

    /// Looks for the match of `choices` that `direction` leads to, goes there once it is found, and returns the number of the operation (FINDFILES-023).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn find_match(&mut self, choices: SearchChoices, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let pattern = TextPattern::new(&choices.query)?;
        choices.file_types.check()?;
        let place = self.places.place(choices.look_in, context)?;
        self.keep(&choices, &place, context);
        self.start_step(choices, pattern, (&place, direction), context)
    }

    /// Replaces every match of `choices` by `new_text`, and returns the number of the operation (FINDFILES-051).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn replace_all(&mut self, choices: SearchChoices, new_text: NewText, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let pattern = TextPattern::new(&choices.query)?;
        choices.file_types.check()?;
        new_text.check()?;
        let place = self.places.place(choices.look_in, context)?;
        let request = ReplacementRequest {
            pattern,
            new_text: new_text.for_query(&choices.query),
            files: self.places.files_in(&place, &choices, context)?,
            access: self.places.access(&place, context)?,
            may_write_closed_files: choices.look_in.has_closed_files(),
            origin: CommandDispatcher::origin(context),
            description: describe(&choices, &new_text),
        };
        self.keep(&choices, &place, context);
        self.keep_new_text(&new_text, context);
        self.empty_results(context);
        self.results = mem::take(&mut self.results).for_replacement();
        let (run, ended) = start_replacing(context.weak_entity(), request, self.replacing.take(), context);
        self.replacing = Some(ended);
        Ok(self.follow_run(run, (choices, Some(new_text), place), context))
    }

    /// Replaces what is selected in the active document by `new_text` if it is a match of `choices`, and then looks for the next match and goes there. Returns
    /// the number of the operation (FINDFILES-050).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn replace_next(&mut self, choices: SearchChoices, new_text: &NewText, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let pattern = TextPattern::new(&choices.query)?;
        choices.file_types.check()?;
        new_text.check()?;
        let place = self.places.place(choices.look_in, context)?;
        let files = self.places.files_in(&place, &choices, context)?;
        let access = self.places.access(&place, context)?;
        let description = describe(&choices, new_text);
        let selected = self.places.step_start(context).zip(self.places.active_text(context)).map(|(start, (path, text))| {
            let replacement = new_text.for_query(&choices.query);
            SelectedMatch { start, path, text, pattern: pattern.clone(), new_text: replacement, files, access }
        });
        self.keep(&choices, &place, context);
        self.keep_new_text(new_text, context);
        let operation = self.next_operation();
        let Some(selected_match) = selected else {
            return self.begin_step(operation, choices, pattern, (&place, StepDirection::Next, None), context);
        };
        let origin = CommandDispatcher::origin(context);
        let (key, version) = (selected_match.start.key.clone(), selected_match.text.version());
        let replacing = context.background_spawn(async move { selected_match.replace() });
        let going = context.spawn(async move |service, task_context| {
            let edit = replacing.await;
            let Some(this) = service.upgrade() else { return };
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |step_app| {
                    let start = edit.and_then(|made| replace_selected(&this, made, (&key, version), description, step_app));
                    let outcome = this.update(step_app, |updated, update_context| {
                        let from = start.or_else(|| updated.places.step_start(update_context));
                        updated.begin_step(operation, choices, pattern, (&place, StepDirection::Next, from), update_context)
                    });
                    if let Err(message) = outcome {
                        Self::stop_step(&this, message, step_app);
                    }
                });
            });
        });
        self.step = Some(ActiveStep { operation, status: StepStatus::Running { step: None, _going: going } });
        context.notify();
        Ok(operation)
    }

    /// Ends the search and the find step that run (FINDFILES-021). What was found stays. A replacement ends a moment later, with the files that it is
    /// changing.
    ///
    /// # Errors
    ///
    /// Returns that nothing runs.
    pub(crate) fn stop(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.is_running() {
            return Err("No search is running.".to_owned());
        }
        match self.search.as_ref().filter(|search| search.is_replacing()).and_then(ActiveSearch::run) {
            Some(replacement) => replacement.stop(),
            None => self.end_search(SearchStatus::Stopped, context),
        }
        self.end_step();
        self.catch_up(context);
        context.notify();
        Ok(())
    }

    /// Registers the states.
    fn register_states(service: &Entity<Self>, app: &mut App) -> Result<(), &'static str> {
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            RESULTS_STATE,
            "The results of Find in Files: those from firstResult on out of resultCount, in the order of their files, each a matching line with its id, path, line and column of the first match counted from 1, text, whether that is only a part of the line, the matches in it as highlights in bytes, and whether it is selected; the search they belong to with its operation, status (running, finished or stopped), text, options and place, or null when there is none; the numbers of matching lines, matching files, searched files and unread files; up to 1000 of the unread files, each with the reason; after Replace All also the new text and whether it takes over capitals, the numbers of replacements and of files that could not be changed, and up to 1000 of these files, each with the reason; and whether there were more results than are kept.",
            Rc::new(move |reader_app, part| listed.read(reader_app).results_state(part)),
        )?;
        let shown = service.clone();
        StateRegistry::register(
            app,
            SEARCH_STATE,
            "What the next search of Find in Files does when it is not told otherwise: the text, the earlier texts with the latest first, whether capitals and small letters differ, whether only whole words match, whether the text is a regular expression, and where it looks; the file types, the earlier ones with the latest first, the rows of their list, each with whether it is the chosen one, and whether open documents that belong to no project are searched with the entire solution; for replacing the new text, the earlier new texts with the latest first, and whether the new text takes over capitals; the places to look in, each with its id, label and whether it is there now; and the last Find Next, Find Previous, Skip File or Replace Next with its operation, status (running, found, notFound or stopped), the path, line and column of the match, and whether the search began again to get there, or null when there was none.",
            Rc::new(move |reader_app| shown.read(reader_app).search_state(reader_app)),
        )
    }

    /// Returns the number of the next operation.
    const fn next_operation(&mut self) -> u64 {
        self.last_operation = self.last_operation.saturating_add(1);
        self.last_operation
    }

    /// Keeps `choices`, which search `place`, for the next time, when it is the user who chose them (FINDFILES-007, FINDFILES-064).
    fn keep(&mut self, choices: &SearchChoices, place: &SearchPlace, context: &mut Context<'_, Self>) {
        if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return;
        }
        choices.keep(context);
        self.typed_text = None;
        self.typed_file_types = None;
        self.places.remember(place);
    }

    /// Keeps `new_text` for the next time, when it is the user who chose it.
    fn keep_new_text(&mut self, new_text: &NewText, context: &mut Context<'_, Self>) {
        if !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            new_text.keep(context);
            self.typed_new_text = None;
        }
    }

    /// Starts looking for `pattern`, as `choices` say, in `place`, in place of the search that runs (FINDFILES-022).
    fn start_search(&mut self, choices: SearchChoices, pattern: TextPattern, place: SearchPlace, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let files = self.places.files_in(&place, &choices, context)?;
        let access = self.places.access(&place, context)?;
        self.empty_results(context);
        let run = SearchRun::start(pattern, files, access, context.background_executor());
        Ok(self.follow_run(run, (choices, None, place), context))
    }

    /// Shows what `run` does, which searches as the choices say, or replaces when there is a new text, in the place. Returns the number of the operation.
    fn follow_run(
        &mut self,
        mut run: SearchRun,
        (choices, new_text, place): (SearchChoices, Option<NewText>, SearchPlace),
        context: &mut Context<'_, Self>,
    ) -> u64 {
        let (news, ending) = (run.news(), run.take_ending());
        let following = context.spawn(async move |service, task_context| {
            while news.recv().await.is_ok() {
                if service.update(task_context, Self::take_over).is_err() {
                    return;
                }
                task_context.background_executor().timer(TAKE_OVER_INTERVAL).await;
            }
            let outcome = match ending {
                Some(ended) => ended.await,
                None => Ok(()),
            };
            if service.update(task_context, |this, update_context| this.finish_search(outcome, update_context)).is_err() {
                tracing::debug!("a search ended after the feature was gone");
            }
        });
        let operation = self.next_operation();
        let is_of_the_user = !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_));
        self.search = Some(ActiveSearch { operation, status: SearchStatus::Running { run, following }, choices, new_text, place, is_of_the_user });
        context.notify();
        operation
    }

    /// Starts looking in `place` for the match of `pattern`, as `choices` say, that `direction` leads to from the caret on, in place of the find step that
    /// runs.
    fn start_step(
        &mut self,
        choices: SearchChoices,
        pattern: TextPattern,
        (place, direction): (&SearchPlace, StepDirection),
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        let operation = self.next_operation();
        let start = self.places.step_start(context);
        self.begin_step(operation, choices, pattern, (place, direction, start), context)
    }

    /// Does the same from `start` on, as the operation with the number `operation`, which it returns.
    fn begin_step(
        &mut self,
        operation: u64,
        choices: SearchChoices,
        pattern: TextPattern,
        (place, direction, start): (&SearchPlace, StepDirection, Option<StepStart>),
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        let files = self.places.files_in(place, &choices, context)?;
        let origin = CommandDispatcher::origin(context);
        let access = self.places.access(place, context)?;
        let (step, finding) = FindStep::begin(pattern, files, (direction, start), access, context.background_executor());
        let first_edit = self.edits.next_number();
        let going = context.spawn(async move |service, task_context| {
            let outcome = finding.await;
            let Some(this) = service.upgrade() else { return };
            // Opening the file is still what was asked for then, by whoever asked.
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |step_app| match outcome {
                    Ok(Some(found)) => Self::go_to_match(&this, &found, (first_edit, direction), step_app),
                    Ok(None) => {
                        SharedSearch::warn(step_app, format!("\"{}\" was not found.", choices.query.quoted()));
                        this.update(step_app, |updated, update_context| updated.finish_step(StepStatus::NotFound, update_context));
                    }
                    Err(message) => Self::stop_step(&this, message, step_app),
                });
            });
        });
        self.step = Some(ActiveStep { operation, status: StepStatus::Running { step: Some(step), _going: going } });
        context.notify();
        Ok(operation)
    }

    /// Takes over what the search has found since the last time.
    fn take_over(&mut self, context: &mut Context<'_, Self>) {
        if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
            self.results.add(run.take());
            self.results.add_replaced(run.take_replaced());
            self.show_added(context);
            context.notify();
        }
    }

    /// Ends the search after its threads have, as `outcome` says.
    fn finish_search(&mut self, outcome: Result<(), String>, context: &mut Context<'_, Self>) {
        self.take_over(context);
        let was_stopped = self.search.as_ref().and_then(ActiveSearch::run).is_some_and(SearchRun::is_stopped);
        let status = match outcome {
            Ok(()) => {
                if let Some(replaced) = self.results.replaced() {
                    let message = replaced.message(was_stopped);
                    StatusMessage::set(context, message);
                }
                if was_stopped { SearchStatus::Stopped } else { SearchStatus::Finished }
            }
            Err(message) => {
                StatusMessage::set(context, message);
                SearchStatus::Stopped
            }
        };
        self.end_search(status, context);
        self.catch_up(context);
        context.notify();
    }

    /// Ends the search, if it runs, with `status`.
    fn end_search(&mut self, status: SearchStatus, context: &mut Context<'_, Self>) {
        if let Some(search) = self.search.as_mut().filter(|search| search.is_running())
            && let SearchStatus::Running { run, following } = mem::replace(&mut search.status, status)
        {
            run.stop();
            drop(following);
            // What the threads have not handed over yet can be much.
            drop_in_background(run, context);
        }
    }

    /// Ends the find step, if it runs. It opens nothing.
    fn end_step(&mut self) {
        if let Some(step) = self.step.as_mut().filter(|step| step.is_running()) {
            step.status = StepStatus::Stopped;
        }
    }

    /// Ends the search, empties the results and forgets the filters.
    fn empty_results(&mut self, context: &mut Context<'_, Self>) {
        self.end_search(SearchStatus::Stopped, context);
        self.search = None;
        drop_in_background(self.selection.clear(), context);
        self.catching_up = None;
        self.showing = None;
        self.filters = ResultFilters::default();
        let emptied = ResultList::new(self.results.next_id(), self.edits.next_number()).grouped(self.grouping);
        drop_in_background(mem::replace(&mut self.results, emptied), context);
        if !self.is_running() {
            self.edits.forget_saved();
            self.edited.clear();
        }
    }

    /// Ends everything and empties the results when the solution was closed (FINDFILES-041).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let open_path = self.places.solution_path(context);
        if self.solution_path == open_path {
            return;
        }
        let was_open = mem::replace(&mut self.solution_path, open_path).is_some();
        if was_open {
            self.end_step();
            self.empty_results(context);
            context.notify();
        }
    }

    /// Takes note of what happened to a document, for the results in it (FINDFILES-039).
    fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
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
            self.tell_searches(&key, text);
        }
        if is_needed {
            self.edited.insert(key);
            self.catch_up(context);
            context.notify();
        } else if text.is_none() {
            self.edits.forget_saved_in(key.as_path(), self.edits.next_number());
        }
    }

    /// Tells what searches now that the document with the key `key` was edited, with its text, or `None` when it was closed without saving.
    fn tell_searches(&self, key: &PathKey, text: Option<&TextSnapshot>) {
        let file = EditedFile { text: text.cloned(), first_edit: self.edits.next_number() };
        if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
            run.set_edited(key, file.clone());
        }
        if let Some(step) = self.step.as_ref().and_then(ActiveStep::running) {
            step.set_edited(key, file);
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

    /// Ends the find step, which went in `direction` and began when `first_edit` was the number of the next edit, by going to the match that it found.
    fn go_to_match(service: &Entity<Self>, found: &FoundMatch, (first_edit, direction): (u64, StepDirection), app: &mut App) {
        let this = service.read(app);
        let [start, end] =
            [found.place.start, found.place.end].map(|position| this.edits.map(found.key.as_path(), position, found.first_edit.unwrap_or(first_edit)));
        let path = this.places.open_path(&found.path, app).unwrap_or_else(|| found.path.clone());
        let documents = this.places.documents().clone();
        let outcome = open_at_place(&documents, &path, Some(start..end), app);
        let begun_again = match direction {
            StepDirection::Next | StepDirection::SkipFile => "The search went on from the first file, because it had reached the end.",
            StepDirection::Previous => "The search went on from the last file, because it had reached the beginning.",
        };
        if let Err(message) = outcome {
            StatusMessage::set(app, message);
        } else if found.has_begun_again {
            SharedSearch::inform(app, begun_again);
        }
        let status = StepStatus::Found { path, position: start, has_begun_again: found.has_begun_again };
        service.update(app, |updated, context| updated.finish_step(status, context));
    }

    /// Ends the find step, which could not look everywhere, and says why with `message` in the status bar.
    fn stop_step(service: &Entity<Self>, message: String, app: &mut App) {
        StatusMessage::set(app, message);
        service.update(app, |updated, context| updated.finish_step(StepStatus::Stopped, context));
    }

    /// Ends the find step with `status`.
    fn finish_step(&mut self, status: StepStatus, context: &mut Context<'_, Self>) {
        if let Some(step) = &mut self.step {
            step.status = status;
        }
        self.catch_up(context);
        context.notify();
    }

    /// Returns the state of the results with those of `part` (FINDFILES-062).
    fn results_state(&self, part: StatePart) -> Value {
        let mut state = self.results.to_json(part, &self.edits, &self.selection);
        if let Some(fields) = state.as_object_mut() {
            fields.insert("search".to_owned(), self.search.as_ref().map_or(Value::Null, ActiveSearch::to_json));
        }
        state
    }

    /// Returns the state of what the next search does (FINDFILES-003, FINDFILES-062).
    fn search_state(&self, app: &App) -> Value {
        let SearchChoices { query, look_in, file_types, should_include_miscellaneous_files } = SearchChoices::chosen_last(app);
        let file_type_row = |text: String| json!({ "isChosen": text == file_types.text(), "text": text });
        let new_text = NewText::chosen_last(app);
        json!({
            "text": query.text,
            "earlierTexts": SharedSearch::earlier_texts(app).texts(),
            "matchCase": query.should_match_case,
            "matchWholeWord": query.should_match_whole_word,
            "useRegularExpressions": query.should_use_expressions,
            "lookIn": look_in.name(),
            "fileTypes": file_types.text(),
            "earlierFileTypes": FileTypes::earlier_texts(app).texts(),
            "fileTypeChoices": FileTypes::rows(app).into_iter().map(file_type_row).collect::<Vec<_>>(),
            "includeMiscellaneousFiles": should_include_miscellaneous_files,
            "newText": new_text.text,
            "earlierNewTexts": NewText::earlier_texts(app).texts(),
            "preserveCase": new_text.should_preserve_case,
            "lookInChoices": self.places.to_json(app),
            "step": self.step.as_ref().map(ActiveStep::to_json),
        })
    }
}

/// Returns what a replacement as `choices` say by `new_text` is called (FINDFILES-057).
fn describe(choices: &SearchChoices, new_text: &NewText) -> SharedString {
    format!("Replace '{}' with '{}'", quoted(&choices.query.text), quoted(&new_text.text)).into()
}

/// Makes `edit` in the active document as a step called `name`, if that is still the one with the key `key` and its text has the version `version`. Returns
/// where the next match is looked for: behind the new text. Otherwise nothing changes.
fn replace_selected(
    service: &Entity<FindInFiles>,
    edit: TextEdit,
    (key, version): (&PathKey, TextVersion),
    name: SharedString,
    app: &mut App,
) -> Option<StepStart> {
    let entry = service.read(app).places.documents().read(app).active().filter(|entry| key_of(entry.path()) == *key)?.clone();
    let end = edit.range.start.get().saturating_add(edit.text.len());
    if let Err(message) = entry.change_text(TextStep { name, version, edits: vec![edit] }, app) {
        // Most likely the user typed meanwhile, or an agent may not change the document.
        tracing::debug!(message, "the selected match was not replaced");
        return None;
    }
    Some(StepStart { key: key.clone(), selection: end..end })
}

#[cfg(test)]
#[path = "../tests/unit/find_in_files.rs"]
mod tests;
