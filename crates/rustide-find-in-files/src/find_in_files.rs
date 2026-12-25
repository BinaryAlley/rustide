//! The [`FindInFiles`] type.

use std::{mem, ops::Range, path::PathBuf, rc::Rc, slice};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription};
use rustide_commands::{CommandError, CommandId, CommandOrigin, Guarded};
use rustide_text::{TextEdit, TextVersion};
use rustide_text_search::{TextPattern, quoted};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentEdits, DocumentEditsEvent, DocumentFocus, DocumentWell, FileSearchOutcome, FileSearches, ListUsedLast,
    NewText, Setting, SettingsRegistry, SharedSearch, SolutionService, StatePart, StateRegistry, TextStep, go_to_place, place_in_document,
};
use rustide_workspace::EditLog;
use serde_json::{Value, json};

use crate::{
    active_step::{ActiveStep, StepStatus},
    chosen_part::ChosenPart,
    current_parts::{CurrentParts, FoundPart, MissingPart},
    edited_files::EditedFile,
    file_types::FileTypes,
    find_choice::FindChoice,
    find_commands::register_find_commands,
    find_page::FindPage,
    find_step::{FindStep, FoundMatch, OtherStart, StepCourse, StepDirection, StepStart},
    grouping::{GROUP_BY_SETTING, LIST_VIEW_SETTING},
    look_in::LookIn,
    path_key::PathKey,
    places_to_look_in::{PlacesToLookIn, key_of},
    refusal::Refusal,
    replacement::{ReplacementRequest, start_replacing},
    result_columns::COLUMNS_SETTING,
    result_set::{EarlierResults, PlannedSearch, ResultSet},
    search_choices::SearchChoices,
    search_place::SearchPlace,
    search_request::SearchRequest,
    search_round::{RoundStand, SearchRound},
    selected_match::SelectedMatch,
};

/// What the results are called among the lists whose places F8 goes through (FINDFILES-035).
pub(crate) const RESULTS_LIST: &str = "find-in-files";

/// How many windows can keep their results at the same time (FINDFILES-037).
const MOST_KEPT_WINDOWS: usize = 5;

/// Whether each search keeps its results (FINDFILES-078).
const KEEP_BY_DEFAULT: Setting<bool> = Setting {
    name: "find-in-files.keep-results-by-default",
    default: false,
    description: "Whether the results of every search with Find in Files are kept at once, so that the next search shows its own in another window.",
};

/// The state of the results (FINDFILES-062).
const RESULTS_STATE: &str = "find-in-files.results";

/// The state of what the next search does (FINDFILES-003).
const SEARCH_STATE: &str = "find-in-files.search";

/// A request whose parts make sense, once it is known where it looks.
struct CheckedRequest {
    /// What is looked for.
    pattern: TextPattern,
    /// What the results and the messages repeat.
    choices: SearchChoices,
    /// Where.
    place: SearchPlace,
    /// Where in the active document a step starts.
    start: StepBeginning,
}

/// Where in the active document a step starts.
#[derive(Debug, Clone)]
enum StepBeginning {
    /// At what is selected there.
    Selection,
    /// At this place, in bytes, unless a match is selected.
    Place(usize),
    /// At the end of this part, in bytes, at which it comes in, because the part was just selected.
    EdgeOf(Range<usize>),
}

/// Find in Files (specs/search/find-in-files.md): what to search for and where, and the windows with what was found.
///
/// Each window has its own search and its own results ([`ResultSet`]). A find step looks for one match on other threads ([`FindStep`]).
#[derive(Debug)]
pub struct FindInFiles {
    /// The places to look in.
    pub(crate) places: PlacesToLookIn,
    /// The file of the solution that is open, to notice when it is closed.
    solution_path: Option<PathBuf>,
    /// The parts of the active document that can be searched.
    pub(crate) parts: Entity<CurrentParts>,
    /// The number of the last operation.
    last_operation: u64,
    /// The results of every window that was ever there, in the order of their numbers. One whose window was closed is used again.
    sets: Vec<Entity<ResultSet>>,
    /// Those of the window that was used last, on which the commands act (FINDFILES-073). There is one before the first search too, without a window.
    used_last: Entity<ResultSet>,
    /// Those that were used before it, the latest last.
    used_before: Vec<Entity<ResultSet>>,
    /// The page that the window shows.
    pub(crate) page: FindPage,
    /// What the user typed into the window since the last search, or `None` while the window shows the text that was searched for last.
    pub(crate) typed_text: Option<Guarded<String>>,
    /// What the user typed into Look in, unless that is just what the window calls the place that was chosen last (FINDFILES-082).
    pub(crate) typed_look_in: Option<String>,
    /// The file types in the window when they are too long to search with, or `None` while it shows those that the user chose last.
    pub(crate) typed_file_types: Option<FileTypes>,
    /// The new text that the user typed into the window since the last replacement, or `None` while the window shows that of the last one.
    pub(crate) typed_new_text: Option<String>,
    /// Whether the user wants the next results added to those of a window (FINDFILES-037). Rustide does not keep it.
    pub(crate) should_append: bool,
    /// The number of the window that the user chose for that, or `None` for the one that was used last.
    pub(crate) append_window: Option<usize>,
    /// The last find step, running or ended.
    step: Option<ActiveStep>,
    /// The round that the last step went on with, until it ends (QUICKFIND-035).
    round: Option<SearchRound>,
    /// What is closed when the last replacement has ended, which can go on after something else is searched for.
    replacing: Option<Receiver<()>>,
    /// The edits that a find step which runs has to know, and those that were not saved, which closing a document can take back; by the keys of the documents.
    /// Every [`ResultSet`] takes note of the same edits for its results, under the same numbers.
    pub(crate) edits: EditLog,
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
        SettingsRegistry::register(app, &GROUP_BY_SETTING).map_err(duplicate)?;
        SettingsRegistry::register(app, &LIST_VIEW_SETTING).map_err(duplicate)?;
        SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(duplicate)?;
        SettingsRegistry::register(app, &KEEP_BY_DEFAULT).map_err(duplicate)?;
        let service = app.new(|context| {
            let places = PlacesToLookIn::new(solution, documents);
            let parts = context.new(|parts_context| CurrentParts::new(documents, parts_context));
            let first = Self::new_set(1, (&places, &EditLog::default()), context);
            Self {
                places,
                parts,
                solution_path: None,
                last_operation: 0,
                sets: vec![first.clone()],
                used_last: first,
                used_before: Vec::new(),
                page: FindPage::default(),
                typed_text: None,
                typed_look_in: None,
                typed_file_types: None,
                typed_new_text: None,
                should_append: false,
                append_window: None,
                step: None,
                round: None,
                replacing: None,
                edits: EditLog::default(),
                _subscription: context.observe(solution, |this: &mut Self, _, observer_context| this.follow_solution(observer_context)),
            }
        });
        let followed = service.clone();
        DocumentEdits::follow(app, Rc::new(move |event, follower_app| followed.update(follower_app, |this, context| this.follow_edits(event, context))));
        register_find_commands(app, &service)?;
        Self::register_states(&service, app).map_err(duplicate)?;
        Ok(service)
    }

    /// Returns the results of the window that was used last.
    pub(crate) const fn used_last(&self) -> &Entity<ResultSet> {
        &self.used_last
    }

    /// Returns the results of every window that is there, in the order of their numbers.
    pub(crate) fn open_sets(&self, app: &App) -> Vec<Entity<ResultSet>> {
        self.sets.iter().filter(|set| set.read(app).is_open).cloned().collect()
    }

    /// Returns the results of every window that was ever there, in the order of their numbers.
    pub(crate) fn sets(&self) -> &[Entity<ResultSet>] {
        &self.sets
    }

    /// Returns the results of the window with the number `number`, if it is there.
    pub(crate) fn open_set(&self, number: usize, app: &App) -> Option<Entity<ResultSet>> {
        self.sets.iter().find(|set| set.read(app).is_open && set.read(app).number == number).cloned()
    }

    /// Returns the results of the window whose number is written as `text`.
    ///
    /// # Errors
    ///
    /// Returns that it is not there.
    pub(crate) fn open_set_named(&self, text: &str, app: &App) -> Result<Entity<ResultSet>, String> {
        let set = text.parse().ok().and_then(|number| self.open_set(number, app));
        set.ok_or_else(|| format!("There is no window with results that has the number \"{text}\"."))
    }

    /// Takes note that the user or an agent went to the window of `set`, on which the commands act then.
    pub(crate) fn use_window(&mut self, set: &Entity<ResultSet>, context: &mut Context<'_, Self>) {
        if !set.read(context).is_open {
            // Going back in the navigation history shows a window that was closed, without results.
            set.update(context, |shown, set_context| {
                shown.is_open = true;
                set_context.notify();
            });
        }
        ListUsedLast::use_list(context, RESULTS_LIST);
        self.set_used_last(set, context);
    }

    /// Makes the window of `set` the one that was used last.
    fn set_used_last(&mut self, set: &Entity<ResultSet>, context: &mut Context<'_, Self>) {
        if self.used_last != *set {
            self.used_before.retain(|used| used != set);
            self.used_before.push(mem::replace(&mut self.used_last, set.clone()));
            context.notify();
        }
    }

    /// Gives the results of `set` up, because its window was closed. The commands act on the window that was used before it then, if there is one.
    pub(crate) fn give_up(&mut self, set: &Entity<ResultSet>, context: &mut Context<'_, Self>) {
        set.update(context, ResultSet::give_up);
        if self.append_window == Some(set.read(context).number) {
            self.append_window = None;
        }
        if self.used_last == *set
            && let Some(other) = self.used_before.iter().rev().find(|used| used.read(context).is_open).cloned()
        {
            self.set_used_last(&other, context);
        }
        if self.open_sets(context).is_empty() {
            ListUsedLast::leave(context, RESULTS_LIST);
        }
        context.notify();
    }

    /// Returns the results of the window to which those of the next search are added when the user wants that: the one that the user chose, or the one that was
    /// used last. It is `None` while no window is there.
    pub(crate) fn window_to_append_to(&self, app: &App) -> Option<Entity<ResultSet>> {
        let chosen = self.append_window.and_then(|number| self.open_set(number, app));
        chosen.or_else(|| Some(self.used_last.clone()).filter(|set| set.read(app).is_open))
    }

    /// Returns whether the results `set` can be kept, or be given free again.
    pub(crate) fn can_toggle_kept(&self, set: &ResultSet, app: &App) -> bool {
        set.is_open && (set.is_kept || self.has_room_to_keep(app))
    }

    /// Keeps the results of the window that was used last, so that the next search uses another one, or gives them free again (FINDFILES-073).
    ///
    /// # Errors
    ///
    /// Returns why neither is possible.
    pub(crate) fn toggle_kept(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.used_last.read(context).is_open {
            return Err("There are no results to keep.".to_owned());
        }
        if !self.can_toggle_kept(self.used_last.read(context), context) {
            return Err(format!("The results of {MOST_KEPT_WINDOWS} windows are kept already. Close one of them, or give its results free."));
        }
        self.used_last.update(context, |set, set_context| {
            set.is_kept = !set.is_kept;
            set_context.notify();
        });
        Ok(())
    }

    /// Returns whether a search, a replacement or a find step runs that Stop ends: one in another window than the one used last goes on.
    pub(crate) fn is_running(&self, app: &App) -> bool {
        self.can_stop(self.used_last.read(app))
    }

    /// Returns whether Stop has something to end when it acts on the window with the results `set`: what runs there, or a find step, which has no window.
    pub(crate) fn can_stop(&self, set: &ResultSet) -> bool {
        set.is_running() || self.step.as_ref().is_some_and(ActiveStep::is_running)
    }

    /// Returns whether anything goes on: a search or a replacement in any window, with its rows, or a find step (FINDFILES-031).
    pub(crate) fn is_at_work(&self, app: &App) -> bool {
        self.step.as_ref().is_some_and(ActiveStep::is_running) || self.sets.iter().any(|set| set.read(app).is_at_work())
    }

    /// Returns whether a replacement runs in the window that was used last.
    pub(crate) fn is_replacing(&self, app: &App) -> bool {
        self.used_last.read(app).is_replacing()
    }

    /// Starts the search for every match of `request` and returns the number of the operation (FINDFILES-020). The results are added to those of the window
    /// `append_to`, if one is given, and have a window of their own otherwise.
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn find_all(&mut self, request: &SearchRequest, append_to: Option<&Entity<ResultSet>>, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let CheckedRequest { pattern, choices, place, .. } = self.checked(request, context)?;
        self.keep(request, &place, context);
        self.start_search((PlannedSearch { choices, place }, pattern), append_to, context)
    }

    /// Runs the searches of the window that was used last again in the same places, on behalf of whoever asks now, and returns the number of the operation
    /// ([`ResultSet::refresh`]).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn refresh(&mut self, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let operation = self.next_operation();
        self.used_last.update(context, |set, set_context| set.refresh(operation, set_context))?;
        Ok(operation)
    }

    /// Returns what `request` asks for, with the place where it looks.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be carried out.
    fn checked(&self, request: &SearchRequest, app: &mut App) -> Result<CheckedRequest, String> {
        let mut choices = request.choices.clone();
        let pattern = SharedSearch::pattern_of(app, &choices.query)?;
        if FindChoice::FileTypes.fits(Some(&choices.look_in)) {
            choices.file_types.check()?;
        }
        let mut start = request.start_at.map_or(StepBeginning::Selection, StepBeginning::Place);
        let is_current = choices.look_in == LookIn::CurrentDocument;
        let place = match (&request.tool_window, &request.part) {
            (Some(id), part) if is_current => PlacesToLookIn::text_of_tool_window(id, part.clone(), app)?,
            (None, Some((parts, label))) if is_current => self.places.part_of_document(parts.clone(), label, app)?,
            (None, None) => {
                if let Some(FoundPart { part, parts, begins_at_edge }) = self.part_of(request, app)? {
                    if let Some(extent) = parts.extent().filter(|_| begins_at_edge) {
                        start = StepBeginning::EdgeOf(extent.start.get()..extent.end.get());
                    }
                    SearchPlace::Part(part)
                } else {
                    choices.document_part = ChosenPart::EntireDocument;
                    self.places.place(&choices.look_in, app)?
                }
            }
            _ => return Err("Only the current document can be searched in parts or in a tool window.".to_owned()),
        };
        Ok(CheckedRequest { pattern, choices, place, start })
    }

    /// Returns the part of the current document that `request` is limited to, or `None` when it is not. A part that was chosen before and is not there any more
    /// counts as the entire document (FINDFILES-087). While nobody knows yet, somebody looks for it, so that the next request can have it.
    ///
    /// # Errors
    ///
    /// Returns why there is no such part when the request names it, or that nobody knows yet.
    fn part_of(&self, request: &SearchRequest, app: &mut App) -> Result<Option<FoundPart>, String> {
        if request.choices.look_in != LookIn::CurrentDocument {
            return Ok(None);
        }
        match self.parts.read(app).find(request.choices.document_part, app) {
            Err(MissingPart::Nowhere(_)) if !request.names_part => Ok(None),
            Err(missing) => {
                if matches!(missing, MissingPart::Unknown(_)) {
                    self.parts.update(app, CurrentParts::find_once);
                }
                Err(missing.into_reason())
            }
            Ok(found) => Ok(found),
        }
    }

    /// Looks for the match of `request` that `direction` leads to, goes there once it is found, and returns the number of the operation (FINDFILES-023).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn find_match(&mut self, request: &SearchRequest, direction: StepDirection, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let CheckedRequest { pattern, choices, place, start } = self.checked(request, context)?;
        self.keep(request, &place, context);
        self.use_part(&choices, &place, context);
        let operation = self.next_operation();
        let stand = self.round_to_go_on((request, &choices), direction, context);
        let round = request.goes_in_rounds.then(|| self.places.round_course(stand, context));
        let course = StepCourse { direction, start: self.places.step_start(context), other_start: self.other_start(start, direction, context), round };
        self.begin_step(operation, (choices, pattern), &place, (course, request.focus), context)
    }

    /// Returns how far the round is that a step of `request` for `choices` in `direction` goes on with. It is `None` when it begins a new one, because it looks
    /// for something else, or because the caret is not at the match any more to which the last step went.
    fn round_to_go_on(&self, (request, choices): (&SearchRequest, &SearchChoices), direction: StepDirection, app: &App) -> Option<RoundStand> {
        let round = self.round.as_ref().filter(|_| request.goes_in_rounds)?;
        let entry = self.places.documents().read(app).active()?;
        let is_same = round.query == *choices.query.unguarded() && round.look_in == choices.look_in && round.direction == direction;
        let is_there = key_of(entry.path()) == round.key && entry.selected_range(app) == Some(place_in_document(entry, &round.last, app));
        (is_same && is_there).then(|| round.stand.clone())
    }

    /// Takes note that a step looks in `place`, so that the next one knows that the selection is the work of this one.
    fn use_part(&self, choices: &SearchChoices, place: &SearchPlace, context: &mut Context<'_, Self>) {
        let part = if let SearchPlace::Part(part) = place { Some(part) } else { None };
        self.parts.update(context, |parts, parts_context| parts.use_part(choices.document_part, part, parts_context));
    }

    /// Returns where in the active document a step in `direction` starts that begins at `start`, if that is not the selection.
    fn other_start(&self, start: StepBeginning, direction: StepDirection, app: &App) -> Option<OtherStart> {
        let offset = match start {
            StepBeginning::Selection => return None,
            StepBeginning::Place(offset) => offset,
            StepBeginning::EdgeOf(part) if direction == StepDirection::Previous => part.end,
            StepBeginning::EdgeOf(part) => part.start,
        };
        self.places.active_text(app).map(|(_, text)| OtherStart { text, offset })
    }

    /// Replaces every match of `request` by `new_text`, and returns the number of the operation (FINDFILES-051).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn replace_all(&mut self, request: &SearchRequest, new_text: NewText, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let CheckedRequest { pattern, choices, place, .. } = self.checked(request, context)?;
        new_text.check()?;
        let searched = &choices;
        let replacement = ReplacementRequest {
            pattern,
            new_text: new_text.for_query(searched.query.unguarded()),
            files: self.places.files_in(&place, searched, context)?,
            part: if let SearchPlace::Part(part) = &place { Some(part.clone()) } else { None },
            access: self.places.access(&place, context)?,
            may_write_closed_files: searched.look_in.has_closed_files(),
            origin: CommandDispatcher::origin(context),
            description: describe(searched, &new_text),
        };
        self.keep(request, &place, context);
        self.keep_new_text(request, &new_text, context);
        let set = self.set_for_next_search(context);
        set.update(context, ResultSet::begin_replacement);
        let (run, ended) = start_replacing(context.weak_entity(), replacement, self.replacing.take(), context);
        self.replacing = Some(ended);
        let operation = self.next_operation();
        set.update(context, |shown, set_context| shown.follow_replacement(run, operation, (PlannedSearch { choices, place }, new_text), set_context));
        self.open_window(&set, context);
        Ok(operation)
    }

    /// Replaces what is selected in the active document by `new_text` if it is a match of `request`, and then looks for the next match and goes there. Returns
    /// the number of the operation (FINDFILES-050).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn replace_next(&mut self, request: &SearchRequest, new_text: &NewText, context: &mut Context<'_, Self>) -> Result<u64, String> {
        let CheckedRequest { pattern, choices, place, start: beginning } = self.checked(request, context)?;
        new_text.check()?;
        let files = self.places.files_in(&place, &choices, context)?;
        let access = self.places.access(&place, context)?;
        let description = describe(&choices, new_text);
        let selected = self.places.step_start(context).zip(self.places.active_text(context)).map(|(start, (path, text))| {
            let replacement = new_text.for_query(choices.query.unguarded());
            SelectedMatch { start, path, text, pattern: pattern.clone(), new_text: replacement, files, access }
        });
        self.keep(request, &place, context);
        self.keep_new_text(request, new_text, context);
        self.use_part(&choices, &place, context);
        let operation = self.next_operation();
        let stand = self.round_to_go_on((request, &choices), StepDirection::Next, context);
        let goes_in_rounds = request.goes_in_rounds;
        let (other_start, focus) = (self.other_start(beginning, StepDirection::Next, context), request.focus);
        let course = move |places: &PlacesToLookIn, (start, instead): (Option<StepStart>, Option<OtherStart>), known: Option<RoundStand>, app: &App| {
            StepCourse { direction: StepDirection::Next, start, other_start: instead, round: goes_in_rounds.then(|| places.round_course(known, app)) }
        };
        let Some(selected_match) = selected else {
            let of_all = course(&self.places, (None, None), None, context);
            return self.begin_step(operation, (choices, pattern), &place, (of_all, focus), context);
        };
        let after_replacing = stand.clone().unwrap_or_else(|| selected_match.round_stand());
        let origin = CommandDispatcher::origin(context);
        let needs = choices.query.needs().clone();
        let (key, version) = (selected_match.start.key.clone(), selected_match.text.version());
        let replacing = context.background_spawn(async move { selected_match.replace() });
        let going = context.spawn(async move |service, task_context| {
            let edit = replacing.await;
            let Some(this) = service.upgrade() else { return };
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |step_app| {
                    let start = edit.and_then(|made| replace_selected(&this, made, (&key, version), description, step_app));
                    let of_query = choices.query.with_value(());
                    let outcome = this.update(step_app, |updated, update_context| {
                        let taken = match start {
                            Some(behind) => course(&updated.places, (Some(behind), None), Some(after_replacing), update_context),
                            None => course(&updated.places, (updated.places.step_start(update_context), other_start), stand, update_context),
                        };
                        updated.begin_step(operation, (choices, pattern), &place, (taken, focus), update_context)
                    });
                    if let Err(message) = outcome {
                        Self::stop_step(&this, of_query.with_value(message), step_app);
                    }
                });
            });
        });
        self.follow_step(ActiveStep { operation, needs, status: StepStatus::Running { step: None, _going: going } }, context);
        Ok(operation)
    }

    /// Makes `step` the one that runs. Another one that runs ends by that.
    fn follow_step(&mut self, step: ActiveStep, context: &mut Context<'_, Self>) {
        if self.step.as_ref().is_none_or(|earlier| earlier.operation != step.operation) {
            self.end_step(context);
        }
        self.step = Some(step);
        context.notify();
    }

    /// Ends the search in the window that was used last, and the find step (FINDFILES-021). What was found stays. A replacement ends a moment later, with the
    /// files that it is changing.
    ///
    /// # Errors
    ///
    /// Returns that nothing runs.
    pub(crate) fn stop(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.is_running(context) {
            return Err("No search is running.".to_owned());
        }
        self.used_last.update(context, |set, set_context| {
            if set.is_running() {
                set.stop(set_context);
            }
        });
        self.end_step(context);
        context.notify();
        Ok(())
    }

    /// Ends the operation with the number `operation`, whichever window it is in. A replacement ends a moment later, with the files that it is changing.
    ///
    /// # Errors
    ///
    /// Returns that it does not run.
    pub(crate) fn stop_operation(&mut self, operation: u64, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.step.as_ref().is_some_and(|step| step.is_running() && step.operation == operation) {
            self.end_step(context);
            context.notify();
            return Ok(());
        }
        let is_it = |set: &&Entity<ResultSet>| set.read(context).search.as_ref().is_some_and(|search| search.is_running() && search.operation == operation);
        let set = self.sets.iter().find(is_it).cloned().ok_or("That search is not running.")?;
        set.update(context, ResultSet::stop);
        Ok(())
    }

    /// Registers the states.
    fn register_states(service: &Entity<Self>, app: &mut App) -> Result<(), &'static str> {
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            RESULTS_STATE,
            "The results of Find in Files in the window that was used last: those from firstResult on out of resultCount, in the order of their files, each a matching line with its id, path, line and column of the first match counted from 1, text, whether that is only a part of the line, the matches in it as highlights in bytes, and whether it is selected; the search they belong to with its operation, status (running, finished or stopped), text, options and place, or null when there is none; the numbers of matching lines, matching files, searched files and unread files; up to 1000 of the unread files, each with the reason; after Replace All also the new text and whether it takes over capitals, the numbers of replacements and of files that could not be changed, and up to 1000 of these files, each with the reason; and whether there were more results than are kept. When some are from an output that is kept from AI agents, there are none, their number is null, and withheld says so and names the permission that the user can switch on.",
            Rc::new(move |reader_app, part| listed.read(reader_app).results_state(part, reader_app)),
        )?;
        let shown = service.clone();
        StateRegistry::register(
            app,
            SEARCH_STATE,
            "What the next search of Find in Files does when it is not told otherwise: the text, the earlier texts with the latest first, whether capitals and small letters differ, whether only whole words match, whether the text is a regular expression, where it looks, and which part of the current document; the file types, the earlier ones with the latest first, the rows of their list, each with whether it is the chosen one, and whether open documents that belong to no project are searched with the entire solution; for replacing the new text, the earlier new texts with the latest first, and whether the new text takes over capitals; whether the results of Find All are added to those of a window, and the number of that window, or null when there is none; the places to look in, each with its id, label and whether it is there now; and the last Find Next, Find Previous, Skip File or Replace Next with its operation, status (running, found, notFound, roundEnded when there is no other match in a round that visits each once, or stopped), the path, line and column of the match, and whether the search began again to get there, or null when there was none. A text that comes from an output which is kept from AI agents is null, and withheld says so and names the permission that the user can switch on; a step that looked for such a text has only its operation and withheld.",
            Rc::new(move |reader_app| shown.read(reader_app).search_state(reader_app)),
        )
    }

    /// Returns the number of the next operation.
    const fn next_operation(&mut self) -> u64 {
        self.last_operation = self.last_operation.saturating_add(1);
        self.last_operation
    }

    /// Keeps the choices of `request`, which searches `place`, for the next time, when it is the user who chose them in the window (FINDFILES-007,
    /// FINDFILES-064).
    fn keep(&mut self, request: &SearchRequest, place: &SearchPlace, context: &mut Context<'_, Self>) {
        if request.is_apart || matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            return;
        }
        request.choices.keep(context);
        self.typed_text = None;
        self.typed_look_in = None;
        self.typed_file_types = None;
        self.places.remember(place);
    }

    /// Keeps `new_text` for the next time, when it is the user who chose it for `request` in the window.
    fn keep_new_text(&mut self, request: &SearchRequest, new_text: &NewText, context: &mut Context<'_, Self>) {
        if !request.is_apart && !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
            new_text.keep(context);
            self.typed_new_text = None;
        }
    }

    /// Starts looking for what `planned` says. The results are added to those of `append_to`, if it is given. Otherwise they take the place of those in a
    /// window that does not keep its results, in which the search ends that runs (FINDFILES-022).
    pub(crate) fn start_search(
        &mut self,
        planned: (PlannedSearch, TextPattern),
        append_to: Option<&Entity<ResultSet>>,
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        let (set, earlier) = match append_to {
            Some(chosen) => (chosen.clone(), EarlierResults::Kept),
            None => (self.set_for_next_search(context), EarlierResults::Replaced),
        };
        let operation = self.next_operation();
        set.update(context, |shown, set_context| shown.start_search(operation, planned, earlier, set_context))?;
        self.open_window(&set, context);
        Ok(operation)
    }

    /// Returns where the next search shows its results: in the window that was used last, or else in another one, unless their results are kept, or in a new
    /// one. Since not all can be kept there is always one.
    fn set_for_next_search(&mut self, context: &mut Context<'_, Self>) -> Entity<ResultSet> {
        let is_free = |set: &&Entity<ResultSet>| !set.read(context).is_kept;
        let used = [&self.used_last].into_iter().chain(self.used_before.iter().rev()).filter(|set| set.read(context).is_open).find(is_free);
        if let Some(free) = used.or_else(|| self.sets.iter().find(is_free)) {
            return free.clone();
        }
        let set = Self::new_set(self.sets.len().saturating_add(1), (&self.places, &self.edits), context);
        self.sets.push(set.clone());
        set
    }

    /// Creates the results of the window with the number `number`, which know `edits`, and tells the observers of Find in Files when they change.
    fn new_set(number: usize, (places, edits): (&PlacesToLookIn, &EditLog), context: &mut Context<'_, Self>) -> Entity<ResultSet> {
        let set = context.new(|set_context| ResultSet::new(number, places.clone(), edits.clone(), set_context));
        context.observe(&set, |_, _, observer_context| observer_context.notify()).detach();
        set
    }

    /// Makes the window of `set` the one that was used last. When it was not there, its results are kept at once if the user wants that (FINDFILES-078).
    fn open_window(&mut self, set: &Entity<ResultSet>, context: &mut Context<'_, Self>) {
        let is_kept = SettingsRegistry::get(context, &KEEP_BY_DEFAULT) && self.has_room_to_keep(context);
        set.update(context, |shown, _| {
            shown.is_open = true;
            shown.is_kept |= is_kept;
        });
        ListUsedLast::use_list(context, RESULTS_LIST);
        self.set_used_last(set, context);
        context.notify();
    }

    /// Returns whether one more window can keep its results.
    fn has_room_to_keep(&self, app: &App) -> bool {
        self.sets.iter().filter(|set| set.read(app).is_kept).count() < MOST_KEPT_WINDOWS
    }

    /// Starts looking in `place` for a match of `pattern`, as `choices` say, on `course`, in place of the find step that runs, as the operation with the number
    /// `operation`, which it returns. Once the match is found, `focus` says what happens to the focus.
    pub(crate) fn begin_step(
        &mut self,
        operation: u64,
        (choices, pattern): (SearchChoices, TextPattern),
        place: &SearchPlace,
        (course, focus): (StepCourse, DocumentFocus),
        context: &mut Context<'_, Self>,
    ) -> Result<u64, String> {
        let direction = course.direction;
        let goes_on = course.round.as_ref().is_some_and(|round| round.going.is_some());
        let files = self.places.files_in(place, &choices, context)?;
        let origin = CommandDispatcher::origin(context);
        let access = self.places.access(place, context)?;
        let (step, finding) = FindStep::begin(pattern, files, course, access, context.background_executor());
        let first_edit = self.edits.next_number();
        let needs = choices.query.needs().clone();
        let going = context.spawn(async move |service, task_context| {
            let outcome = finding.await;
            let Some(this) = service.upgrade() else { return };
            // Opening the file is still what was asked for then, by whoever asked.
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |step_app| match outcome {
                    Ok(Some(found)) => Self::go_to_match(&this, &found, &choices, (first_edit, direction, focus), step_app),
                    Ok(None) if goes_on => {
                        SharedSearch::inform(step_app, choices.query.with_value(FileSearches::NO_MORE_MATCHES.to_owned()));
                        Self::finish_step(&this, (StepStatus::RoundEnded, FileSearchOutcome::NotFound), step_app);
                    }
                    Ok(None) => {
                        SharedSearch::warn(step_app, choices.query.with_value(format!("\"{}\" was not found.", choices.query.unguarded().quoted())));
                        Self::finish_step(&this, (StepStatus::NotFound, FileSearchOutcome::NotFound), step_app);
                    }
                    Err(message) => Self::stop_step(&this, choices.query.with_value(message), step_app),
                });
            });
        });
        self.follow_step(ActiveStep { operation, needs, status: StepStatus::Running { step: Some(step), _going: going } }, context);
        Ok(operation)
    }

    /// Ends the find step, if it runs. It opens nothing.
    fn end_step(&mut self, context: &mut Context<'_, Self>) {
        if let Some(step) = self.step.as_mut().filter(|step| step.is_running()) {
            step.status = StepStatus::Stopped;
            FileSearches::report(context, step.operation, FileSearchOutcome::Stopped);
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
            self.end_step(context);
            for set in &self.sets {
                set.update(context, |shown, set_context| {
                    shown.is_kept = false;
                    shown.empty_results(set_context);
                    set_context.notify();
                });
            }
            context.notify();
        }
    }

    /// Takes note of what happened to a document, for the results in it (FINDFILES-039) and for a find step that runs.
    fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        for set in &self.sets {
            set.update(context, |shown, set_context| shown.follow_edits(event, set_context));
        }
        let (path, text) = match event {
            DocumentEditsEvent::Edited { path, after, .. } => (path, Some(after)),
            DocumentEditsEvent::Saved { path, .. } | DocumentEditsEvent::Discarded { path } => (path, None),
        };
        let key = key_of(path);
        match event {
            DocumentEditsEvent::Edited { edit, .. } => self.edits.record(key.as_path(), slice::from_ref(edit)),
            DocumentEditsEvent::Saved { unsaved_count, .. } => self.edits.mark_saved(key.as_path(), unsaved_count),
            DocumentEditsEvent::Discarded { .. } => self.edits.take_back_unsaved(key.as_path()),
        }
        self.follow_round(&key, event);
        if !self.step.as_ref().is_some_and(ActiveStep::is_running) {
            if text.is_none() {
                self.edits.forget_saved_in(key.as_path(), self.edits.next_number());
            }
        } else if let Some(step) = self.step.as_ref().and_then(ActiveStep::running).filter(|_| !matches!(event, DocumentEditsEvent::Saved { .. })) {
            step.set_edited(&key, EditedFile { text: text.cloned(), first_edit: self.edits.next_number() });
        }
    }

    /// Keeps the round at its match after `event` of the document with the key `key`. When that match is gone, or the document was closed and its text is that
    /// of the file again, the round is over (QUICKFIND-035).
    fn follow_round(&mut self, key: &PathKey, event: DocumentEditsEvent<'_>) {
        let Some(round) = self.round.as_mut().filter(|round| round.key == *key) else { return };
        let goes_on = match event {
            DocumentEditsEvent::Edited { edit, .. } => round.keep_match_at(edit),
            DocumentEditsEvent::Saved { .. } => true,
            DocumentEditsEvent::Discarded { .. } => false,
        };
        if !goes_on {
            self.round = None;
        }
    }

    /// Ends the find step, which looked for what `choices` say in `direction` and began when `first_edit` was the number of the next edit, by going to the
    /// match that it found, with the focus as `focus` says.
    fn go_to_match(
        service: &Entity<Self>,
        found: &FoundMatch,
        choices: &SearchChoices,
        (first_edit, direction, focus): (u64, StepDirection, DocumentFocus),
        app: &mut App,
    ) {
        let this = service.read(app);
        let [start, end] =
            [found.place.start, found.place.end].map(|position| this.edits.map(found.key.as_path(), position, found.first_edit.unwrap_or(first_edit)));
        let path = this.places.open_path(&found.path, app).unwrap_or_else(|| found.path.clone());
        let documents = this.places.documents().clone();
        let opened = go_to_place(&documents, &path, Some(start..end), focus, app);
        let begun_again = match (direction, &found.stand) {
            (StepDirection::Next | StepDirection::SkipFile, None) => "The search went on from the first file, because it had reached the end.",
            (StepDirection::Previous, None) => "The search went on from the last file, because it had reached the beginning.",
            (StepDirection::Next | StepDirection::SkipFile, Some(_)) => "The search began again at the start of the document.",
            (StepDirection::Previous, Some(_)) => "The search began again at the end of the document.",
        };
        if let Err(message) = opened {
            Self::stop_step(service, choices.query.with_value(message), app);
            return;
        }
        if found.has_begun_again {
            SharedSearch::inform(app, choices.query.with_value(begun_again.to_owned()));
        }
        if let Some(stand) = found.stand.clone() {
            let SearchChoices { query, look_in, .. } = choices.clone();
            let round = SearchRound { query: query.unguarded().clone(), look_in, direction, key: found.key.clone(), last: start..end, stand };
            service.update(app, |updated, _| updated.round = Some(round));
        }
        let status = StepStatus::Found { path: path.clone(), position: start, has_begun_again: found.has_begun_again };
        Self::finish_step(service, (status, FileSearchOutcome::WentTo(&path)), app);
    }

    /// Ends the find step, which could not look everywhere, and says why with `message` in the status bar.
    fn stop_step(service: &Entity<Self>, message: Guarded<String>, app: &mut App) {
        Refusal::show(app, message);
        Self::finish_step(service, (StepStatus::Stopped, FileSearchOutcome::Stopped), app);
    }

    /// Ends the find step with `status`, and tells whoever started it what came of it.
    fn finish_step(service: &Entity<Self>, (status, outcome): (StepStatus, FileSearchOutcome<'_>), app: &mut App) {
        let is_end_of_round = matches!(status, StepStatus::RoundEnded);
        let operation = service.update(app, |updated, context| {
            updated.parts.update(context, CurrentParts::note_end_of_step);
            updated.edits.forget_saved();
            if is_end_of_round {
                updated.round = None;
            }
            context.notify();
            let step = updated.step.as_mut()?;
            step.status = status;
            Some(step.operation)
        });
        match operation {
            Some(ended) if is_end_of_round => FileSearches::report_end_of_round(app, ended),
            Some(ended) => FileSearches::report(app, ended, outcome),
            None => {}
        }
    }

    /// Returns the state of the results in the window that was used last, with those of `part` (FINDFILES-062), or that they are withheld from whoever reads
    /// it.
    pub(crate) fn results_state(&self, part: StatePart, app: &App) -> Value {
        let set = self.used_last.read(app);
        match set.check_reading(app) {
            Ok(()) => set.state(part, app),
            Err(withheld) => json!({ "withheld": withheld, "results": [], "firstResult": part.start(), "resultCount": null }),
        }
    }

    /// Returns the state of what the next search does (FINDFILES-003, FINDFILES-062). A text that is kept from whoever reads is null, and `withheld` says so
    /// (DEBUGRUN-082).
    fn search_state(&self, app: &App) -> Value {
        let SearchChoices { query, look_in, document_part, file_types, should_include_miscellaneous_files, should_include_subfolders } =
            SearchChoices::chosen_last(app);
        let file_type_row = |text: String| json!({ "isChosen": text == file_types.text(), "text": text });
        let new_text = NewText::chosen_last(app);
        let withheld = AgentPermissions::check_needs(app, query.needs()).err();
        let query = query.unguarded();
        let mut state = json!({
            "text": withheld.is_none().then_some(&query.text),
            "earlierTexts": SharedSearch::earlier_texts(app).texts(),
            "matchCase": query.should_match_case,
            "matchWholeWord": query.should_match_whole_word,
            "useRegularExpressions": query.should_use_expressions,
            "lookIn": look_in.name(),
            "documentPart": document_part.name(),
            "fileTypes": file_types.text(),
            "earlierFileTypes": FileTypes::earlier_texts(app).texts(),
            "fileTypeChoices": FileTypes::rows(app).into_iter().map(file_type_row).collect::<Vec<_>>(),
            "includeMiscellaneousFiles": should_include_miscellaneous_files,
            "includeSubfolders": should_include_subfolders,
            "newText": new_text.text,
            "earlierNewTexts": NewText::earlier_texts(app).texts(),
            "preserveCase": new_text.should_preserve_case,
            "appendResults": self.should_append,
            "appendWindow": self.window_to_append_to(app).map(|set| set.read(app).number),
            "lookInChoices": self.places.to_json(app),
            "step": self.step.as_ref().map(|step| step.to_json(app)),
        });
        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
            fields.insert("withheld".to_owned(), words.into());
        }
        state
    }
}

/// Returns what a replacement as `choices` say by `new_text` is called (FINDFILES-057). The name stands among the steps to undo, where everybody reads it, so
/// it leaves a guarded text out (DEBUGRUN-082).
fn describe(choices: &SearchChoices, new_text: &NewText) -> SharedString {
    if !choices.query.needs().is_empty() {
        return format!("Replace with '{}'", quoted(&new_text.text)).into();
    }
    format!("Replace '{}' with '{}'", quoted(&choices.query.unguarded().text), quoted(&new_text.text)).into()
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
