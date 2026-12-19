//! The [`FindInFiles`] type.

use std::{collections::BTreeSet, mem, path::PathBuf, rc::Rc, slice, sync::Arc, time::Duration};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_text::TextSnapshot;
use rustide_user_interface::{
    CommandDispatcher, DocumentEdits, DocumentEditsEvent, DocumentWell, FileAccess, SolutionService, StatePart, StateRegistry, StatusMessage,
    drop_in_background, open_at_place,
};
use rustide_workspace::EditLog;
use serde_json::{Value, json};

use crate::{
    active_search::{ActiveSearch, SearchStatus},
    active_step::{ActiveStep, StepStatus},
    edited_files::EditedFile,
    find_commands::register_find_commands,
    find_step::{FindStep, FoundMatch, StepDirection},
    path_key::PathKey,
    places_to_look_in::{PlacesToLookIn, key_of},
    result_list::{MovedPlaces, PlacesToMove, ResultList},
    search_choices::SearchChoices,
    search_place::SearchPlace,
    search_run::SearchRun,
    text_pattern::TextPattern,
};

/// How long results are collected before the next time they are shown: about a frame. The first ones show at once.
const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// How long the edits of documents are collected before the results follow them.
const FOLLOW_DELAY: Duration = Duration::from_millis(250);

/// The state of the results (FINDFILES-062).
const RESULTS_STATE: &str = "find-in-files.results";

/// The state of what the next search does (FINDFILES-003).
const SEARCH_STATE: &str = "find-in-files.search";

/// What is answered when there is nothing to go to.
const NO_RESULT: &str = "There is no result to go to.";

/// The most characters of the search text that a message in the status bar repeats.
const MAXIMUM_QUOTED_LENGTH: usize = 100;

/// Find in Files (specs/search/find-in-files.md): what to search for and where, the search that runs, and the list of what was found.
///
/// Files are found, read and searched on other threads ([`SearchRun`], [`FindStep`]). The user interface thread takes over what they found at most once a
/// frame, which costs the same however many files there are, and tells the observers.
#[derive(Debug)]
pub struct FindInFiles {
    /// The places to look in.
    places: PlacesToLookIn,
    /// The file of the solution that is open, to notice when it is closed.
    solution_path: Option<PathBuf>,
    /// The number of the last operation.
    last_operation: u64,
    /// The search that the results belong to, running or ended.
    search: Option<ActiveSearch>,
    /// The results.
    results: ResultList,
    /// The id of the result that was gone to last.
    selected: Option<u64>,
    /// The last find step, running or ended.
    step: Option<ActiveStep>,
    /// The edits that results do not follow yet, or that a search which runs has to know, and those that were not saved, which closing a document can take
    /// back; by the keys of the documents.
    edits: EditLog,
    /// The keys of the documents with edits that results do not follow yet.
    edited: BTreeSet<PathKey>,
    /// Makes the results follow the edits, while there are some to follow.
    catching_up: Option<Task<()>>,
    /// Notices when the solution is closed.
    _subscription: Subscription,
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
        let service = app.new(|context| Self {
            places: PlacesToLookIn::new(solution, documents),
            solution_path: None,
            last_operation: 0,
            search: None,
            results: ResultList::default(),
            selected: None,
            step: None,
            edits: EditLog::default(),
            edited: BTreeSet::new(),
            catching_up: None,
            _subscription: context.observe(solution, |this: &mut Self, _, observer_context| this.follow_solution(observer_context)),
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
        let place = self.places.place(choices.look_in, context)?;
        self.keep(&choices, &place, context);
        self.start_search(choices, pattern, place, context)
    }

    /// Runs the search of the results again in the same place (FINDFILES-038, FINDFILES-041), on behalf of whoever asks now, and returns the number of the
    /// operation.
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn refresh(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let Some(search) = &self.search else { return Err("There is no search to run again.".to_owned()) };
        let (choices, place) = (search.choices.clone(), search.place.clone());
        let pattern = TextPattern::new(&choices.query)?;
        self.start_search(choices, pattern, place, context)
    }

    /// Looks for the match of `choices` that `direction` leads to, goes there once it is found, and returns the number of the operation (FINDFILES-023).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn find_match(&mut self, choices: SearchChoices, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let pattern = TextPattern::new(&choices.query)?;
        let place = self.places.place(choices.look_in, context)?;
        self.keep(&choices, &place, context);
        self.start_step(choices, pattern, (&place, direction), context)
    }

    /// Ends the search and the find step that run (FINDFILES-021). What was found stays.
    ///
    /// # Errors
    ///
    /// Returns that nothing runs.
    pub(crate) fn stop(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.is_running() {
            return Err("No search is running.".to_owned());
        }
        self.end_search(SearchStatus::Stopped, context);
        self.end_step();
        self.catch_up(context);
        context.notify();
        Ok(())
    }

    /// Goes to the result whose id is `id` (FINDFILES-034).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such result, or its file may not or cannot be opened.
    pub(crate) fn go_to_result(service: &Entity<Self>, id: &str, app: &mut App) -> Result<(), String> {
        let position = id.parse().ok().and_then(|number| service.read(app).results.position_of(number));
        let position = position.ok_or_else(|| format!("There is no result with the id \"{id}\"."))?;
        service.read(app).check_result(position, app)?;
        Self::go_to_position(service, position, app)
    }

    /// Goes to the result after the selected one, or with `is_forward` off to the one before it, and begins again at the other end (FINDFILES-035). An agent
    /// skips the results in files that it may not use (FINDFILES-064).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened.
    pub(crate) fn go_to_neighbor(service: &Entity<Self>, is_forward: bool, app: &mut App) -> Result<(), String> {
        let this = service.read(app);
        let count = this.results.count();
        let selected = this.selected.and_then(|id| this.results.position_of(id));
        // Going on from before the first result, or from behind the last one, leads to all of them.
        let (mut position, mut remaining) = (selected.unwrap_or_else(|| if is_forward { count.saturating_sub(1) } else { 0 }), count);
        while remaining > 0 {
            position = if is_forward {
                position.saturating_add(1).checked_rem(count).unwrap_or_default()
            } else {
                position.checked_sub(1).unwrap_or_else(|| count.saturating_sub(1))
            };
            if this.check_result(position, app).is_ok() {
                return Self::go_to_position(service, position, app);
            }
            // The other results in the file are as closed as this one.
            let closed = this.results.positions_in_file(position);
            remaining = remaining.saturating_sub(closed.len().max(1));
            position = if is_forward { closed.end.saturating_sub(1) } else { closed.start };
        }
        Err(NO_RESULT.to_owned())
    }

    /// Registers the states.
    fn register_states(service: &Entity<Self>, app: &mut App) -> Result<(), &'static str> {
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            RESULTS_STATE,
            "The results of Find in Files: those from firstResult on out of resultCount, in the order of their files, each a matching line with its id, path, line and column of the first match counted from 1, text, whether that is only a part of the line, the matches in it as highlights in bytes, and whether it is selected; the search they belong to with its operation, status (running, finished or stopped), text, options and place, or null when there is none; the numbers of matching lines, matching files, searched files and unread files; up to 1000 of the unread files, each with the reason; and whether there were more results than are kept.",
            Rc::new(move |reader_app, part| listed.read(reader_app).results_state(part)),
        )?;
        let shown = service.clone();
        StateRegistry::register(
            app,
            SEARCH_STATE,
            "What the next search of Find in Files does when it is not told otherwise: the text, the earlier texts with the latest first, whether capitals and small letters differ, whether only whole words match, whether the text is a regular expression, and where it looks; the places to look in, each with its id, label and whether it is there now; and the last Find Next, Find Previous or Skip File with its operation, status (running, found, notFound or stopped), the path, line and column of the match, and whether the search began again to get there, or null when there was none.",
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
        self.places.remember(place);
    }

    /// Starts looking for `pattern`, as `choices` say, in `place`, in place of the search that runs (FINDFILES-022).
    fn start_search(&mut self, choices: SearchChoices, pattern: TextPattern, place: SearchPlace, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let files = self.places.files_in(&place, context)?;
        let access = self.places.access(&place, context)?;
        self.empty_results(context);
        let mut run = SearchRun::start(pattern, files, Arc::clone(&access), context.background_executor());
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
        self.search = Some(ActiveSearch { operation, status: SearchStatus::Running { run, following }, choices, place, access });
        context.notify();
        Ok(operation)
    }

    /// Starts looking in `place` for the match of `pattern`, as `choices` say, that `direction` leads to, in place of the find step that runs.
    fn start_step(
        &mut self,
        choices: SearchChoices,
        pattern: TextPattern,
        (place, direction): (&SearchPlace, StepDirection),
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        let files = self.places.files_in(place, context)?;
        let origin = CommandDispatcher::origin(context);
        let access = self.places.access(place, context)?;
        let operation = self.next_operation();
        let start = self.places.step_start(context);
        let (step, finding) = FindStep::begin(pattern, files, (direction, start), access, context.background_executor());
        let first_edit = self.edits.next_number();
        let going = context.spawn(async move |service, task_context| {
            let outcome = finding.await;
            let Some(this) = service.upgrade() else { return };
            // Opening the file is still what was asked for then, by whoever asked.
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |step_app| match outcome {
                    Ok(Some(found)) => Self::go_to_match(&this, &found, (first_edit, direction), step_app),
                    Ok(None) => Self::end_without_match(&this, StepStatus::NotFound, format!("\"{}\" was not found.", quoted(&choices.query.text)), step_app),
                    Err(message) => Self::end_without_match(&this, StepStatus::Stopped, message, step_app),
                });
            });
        });
        self.step = Some(ActiveStep { operation, status: StepStatus::Running { step, _going: going } });
        context.notify();
        Ok(operation)
    }

    /// Takes over what the search has found since the last time.
    fn take_over(&mut self, context: &mut Context<'_, Self>) {
        if let Some(run) = self.search.as_ref().and_then(ActiveSearch::run) {
            self.results.add(run.take());
            context.notify();
        }
    }

    /// Ends the search after its threads have, as `outcome` says.
    fn finish_search(&mut self, outcome: Result<(), String>, context: &mut Context<'_, Self>) {
        self.take_over(context);
        let status = match outcome {
            Ok(()) => SearchStatus::Finished,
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

    /// Ends the search and empties the results.
    fn empty_results(&mut self, context: &mut Context<'_, Self>) {
        self.end_search(SearchStatus::Stopped, context);
        self.search = None;
        self.selected = None;
        self.catching_up = None;
        let emptied = ResultList::new(self.results.next_id(), self.edits.next_number());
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

    /// Checks whether whoever asks right now may open the file of the result at `position` (FINDFILES-064).
    ///
    /// # Errors
    ///
    /// Returns why not, or that there is no such result.
    fn check_result(&self, position: usize, app: &App) -> Result<(), String> {
        let Some((search, listed)) = self.search.as_ref().zip(self.results.at(position)) else { return Err(NO_RESULT.to_owned()) };
        search.access.check_for(&FileAccess::now(app), &listed.file.path, &listed.file.destination)
    }

    /// Goes to the result at `position` and selects it.
    fn go_to_position(service: &Entity<Self>, position: usize, app: &mut App) -> Result<(), String> {
        let this = service.read(app);
        let listed = this.results.at(position).ok_or_else(|| NO_RESULT.to_owned())?;
        let (id, place) = (listed.id, listed.place(&this.edits));
        // The file may have been opened since, by another way to write its path.
        let path = this.places.open_path(&listed.file.path, app).unwrap_or_else(|| listed.file.path.clone());
        let documents = this.places.documents().clone();
        open_at_place(&documents, &path, Some(place..place), app)?;
        service.update(app, |updated, context| {
            updated.selected = Some(id);
            context.notify();
        });
        Ok(())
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
            StatusMessage::set(app, begun_again);
        }
        let status = StepStatus::Found { path, position: start, has_begun_again: found.has_begun_again };
        service.update(app, |updated, context| updated.finish_step(status, context));
    }

    /// Ends the find step, which found nothing, with `status`, and says why in the status bar.
    fn end_without_match(service: &Entity<Self>, status: StepStatus, message: String, app: &mut App) {
        StatusMessage::set(app, message);
        service.update(app, |updated, context| updated.finish_step(status, context));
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
        let mut state = self.results.to_json(part, &self.edits, self.selected);
        if let Some(fields) = state.as_object_mut() {
            fields.insert("search".to_owned(), self.search.as_ref().map_or(Value::Null, ActiveSearch::to_json));
        }
        state
    }

    /// Returns the state of what the next search does (FINDFILES-003, FINDFILES-062).
    fn search_state(&self, app: &App) -> Value {
        let SearchChoices { query, look_in } = SearchChoices::chosen_last(app);
        json!({
            "text": query.text,
            "earlierTexts": SearchChoices::earlier_texts(app).texts(),
            "matchCase": query.should_match_case,
            "matchWholeWord": query.should_match_whole_word,
            "useRegularExpressions": query.should_use_expressions,
            "lookIn": look_in.name(),
            "lookInChoices": self.places.to_json(app),
            "step": self.step.as_ref().map(ActiveStep::to_json),
        })
    }
}

/// Returns `text` as a message in the status bar repeats it: in one line, and cut when it is long.
fn quoted(text: &str) -> String {
    text.chars().take(MAXIMUM_QUOTED_LENGTH).map(|character| if character.is_control() { ' ' } else { character }).collect()
}

#[cfg(test)]
#[path = "../tests/unit/find_in_files.rs"]
mod tests;
