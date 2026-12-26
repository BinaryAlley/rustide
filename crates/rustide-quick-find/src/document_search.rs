//! The [`DocumentSearch`] type.

use std::{
    collections::VecDeque,
    mem,
    ops::Range,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Focusable as _, Subscription, Task};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_editor::ZoomLevel;
use rustide_text::{Bias, ByteOffset, ComparedSide, TextComparison, TextVersion};
use rustide_text_search::{TextPattern, TextQuery};
use rustide_user_interface::{
    CommandDispatcher, CornerBox, DocumentWell, EditTarget, ExpressionTarget, NewText, SettingsRegistry, SharedSearch, TextMarkKind, TextSurfaceFocus,
    TextSurfaceHandle, drop_in_background,
};

use crate::{
    box_look::{BoxLook, MatchNumber},
    box_place::BoxPlace,
    document_area::WHOLE_DOCUMENT,
    file_operation::FocusPlace,
    find_box::FindBox,
    found::{Found, MarksOfTexts, Matches, PreparedSearch, is_same_comparison},
    incremental_search::{INCREMENTAL_KEY_CONTEXT, IncrementalEnd, IncrementalSearch},
    joined_layout::{JoinedLayout, TextPlace},
    last_step::{LastStep, LastStepStatus},
    match_search::{MatchInStep, MatchSearch, SearchStopped},
    ongoing_work::{BoxUsed, OngoingWork},
    open_box::OpenBox,
    running_search::RunningSearch,
    search_step::{SearchStep, StepDirection, StepGoal, StepPlace, StepStart},
    searched_area::SearchedArea,
    searched_text::SearchedText,
};

/// The word that the key context of the text has while the box is open.
pub(crate) const TEXT_KEY_CONTEXT: &str = "QuickFindBox";

/// How long edits are collected before the text is searched again. The marks move with them at once.
const SEARCH_AGAIN_DELAY: Duration = Duration::from_millis(100);

/// The search in one text, an open document or what a tool window shows: its box while that is open, the steps from match to match and the replacements, and
/// the one search that runs.
///
/// Whatever is needed is asked for by changing what the box looks for or by adding a step. [`Self::go_on`] then compares that with what was found, and starts a
/// search for what is missing only when none runs. So never more than one runs, and nothing waits but the newest need, however fast somebody types
/// (QUICKFIND-016).
#[derive(Debug)]
pub(crate) struct DocumentSearch {
    /// Which text it is.
    pub(crate) text: SearchedText,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// What shows it, as the user may use it.
    pub(crate) surface: TextSurfaceHandle,
    /// The box, while it is open.
    pub(crate) open: Option<OpenBox>,
    /// The incremental search, while one runs. The box is open then, in its small form.
    pub(crate) incremental: Option<IncrementalSearch>,
    /// The number of the last area that the box looked in.
    pub(crate) last_area: u64,
    /// What was found last for a step that looked for something else than the box, or in all of the document while the box looks in an area.
    found_for_steps: Option<Found>,
    /// The steps that wait for matches, in the order in which they were asked for.
    pub(crate) steps: VecDeque<SearchStep>,
    /// How the last step went. It tells something of the text that was searched then and of what was looked for, and is as guarded as both.
    pub(crate) last_step: Option<Guarded<LastStep>>,
    /// The search that runs.
    pub(crate) running: Option<RunningSearch>,
    /// What was started in the box, while it goes on.
    pub(crate) work: Option<OngoingWork>,
    /// Whether Find in Files does something for the box now.
    pub(crate) is_in_files: bool,
    /// Searches again after edits, while there are some that the matches do not know.
    collecting_edits: Option<Task<()>>,
    /// The text and the selection when the search looked at them last.
    seen: Option<SeenText>,
    /// What draws the removed lines that are shown in the text, with the subscription to it, while there are any (COMPARE-053).
    pub(crate) removed: Option<(TextSurfaceHandle, Option<Subscription>)>,
    /// The subscriptions to the text and the settings.
    _subscriptions: Vec<Subscription>,
}

/// The state of a text that the search compares with the one before.
#[derive(Debug, Clone)]
pub(crate) struct SeenText {
    /// The version.
    pub(crate) version: TextVersion,
    /// What is selected at the main caret.
    pub(crate) selected: Range<ByteOffset>,
    /// How often the user had clicked into the text.
    click_count: u64,
    /// The removed lines that are shown in the text, if there are any.
    removed: Option<SeenRemovedLines>,
}

/// The removed lines of a comparison as they were when the search looked at them.
#[derive(Debug, Clone)]
struct SeenRemovedLines {
    /// The comparison.
    comparison: TextComparison,
    /// What is selected in the left text, when that takes in removed lines or is a caret in one.
    selected: Option<Range<ByteOffset>>,
}

impl SeenText {
    /// Returns the comparison whose removed lines are shown in the text, if there is one.
    pub(crate) fn comparison(&self) -> Option<&TextComparison> {
        self.removed.as_ref().map(|removed| &removed.comparison)
    }

    /// Returns what is selected in the left text, when that takes in removed lines or is a caret in one.
    pub(crate) fn selected_removed(&self) -> Option<&Range<ByteOffset>> {
        self.removed.as_ref()?.selected.as_ref()
    }

    /// Returns whether the text is the same as in `other`, with the same removed lines in it.
    pub(crate) fn has_text_of(&self, other: &Self) -> bool {
        self.version == other.version && is_same_comparison(self.comparison(), other.comparison())
    }

    /// Returns whether the same is selected as in `other`, and the user has not clicked since.
    pub(crate) fn has_selection_of(&self, other: &Self) -> bool {
        self.selected == other.selected && self.selected_removed() == other.selected_removed() && self.click_count == other.click_count
    }

    /// Returns whether all that is selected is in removed lines, or the caret is in one.
    pub(crate) fn is_in_removed_lines(&self) -> bool {
        self.selected.is_empty() && self.selected_removed().is_some()
    }

    /// Returns the version of the text on `side`.
    pub(crate) fn version_of(&self, side: ComparedSide) -> TextVersion {
        self.comparison().filter(|_| side == ComparedSide::Left).map_or(self.version, |comparison| comparison.text(side).version())
    }
}

impl PartialEq for SeenText {
    fn eq(&self, other: &Self) -> bool {
        self.has_text_of(other) && self.has_selection_of(other)
    }
}

impl Eq for SeenText {}

/// What the matches say about a step.
enum StepAnswer {
    /// The match to go to, or `None` when there is none.
    Certain(StepOutcome),
    /// The match may come after those that were counted.
    AfterCounted(MatchSearch),
    /// The text cannot be looked for, for this reason.
    Refused(String),
}

/// What a step has come to.
struct StepOutcome {
    /// The match to go to, or `None` when there is none. With removed lines it is a place in the joined text.
    found: Option<MatchInStep>,
    /// Where the lines of both texts are, when removed lines were searched too.
    layout: Option<Arc<JoinedLayout>>,
    /// How many matches in removed lines the step has passed over.
    passed_over: usize,
}

impl DocumentSearch {
    /// Creates the search in `text`, which `surface` shows.
    pub(crate) fn new(text: impl Into<SearchedText>, surface: TextSurfaceHandle, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let followed = context.weak_entity();
        let follow: Rc<dyn Fn(&mut App)> = Rc::new(move |app| {
            if followed.update(app, Self::follow_text).is_err() {
                tracing::debug!("a text changed after its search was gone");
            }
        });
        let subscriptions = surface.observe(context, follow).into_iter().chain([context.observe_global::<SettingsRegistry>(Self::follow_options)]).collect();
        let mut search = Self {
            text: text.into(),
            documents: documents.clone(),
            surface,
            open: None,
            incremental: None,
            last_area: WHOLE_DOCUMENT,
            found_for_steps: None,
            steps: VecDeque::new(),
            last_step: None,
            running: None,
            work: None,
            is_in_files: false,
            collecting_edits: None,
            seen: None,
            removed: None,
            _subscriptions: subscriptions,
        };
        search.follow_removed_lines(context);
        search.seen = search.text_now(context);
        search
    }

    /// Returns what the open box looks for with what an agent needs to read it, or `None` while it is closed.
    pub(crate) fn box_query(&self) -> Option<&Guarded<TextQuery>> {
        self.open.as_ref().map(|open| &open.query)
    }

    /// Returns where the open box looks, or `None` while it is closed.
    pub(crate) fn place(&self) -> Option<BoxPlace> {
        self.open.as_ref().map(|open| open.place)
    }

    /// Returns whether the open box looks for `query` in `place`.
    pub(crate) fn looks_for(&self, query: &Guarded<TextQuery>, place: BoxPlace) -> bool {
        self.open.as_ref().is_some_and(|open| open.query.unguarded() == query.unguarded() && open.place == place)
    }

    /// Returns where in the text the search of the open box begins, or `None` while it is closed. For a removed line it is where that is shown.
    pub(crate) fn box_start(&self) -> Option<ByteOffset> {
        let start = self.open.as_ref().map(|open| open.start)?;
        if start.side == ComparedSide::Left { self.seen.as_ref().map(|seen| seen.selected.start) } else { Some(start.offset) }
    }

    /// Takes note that a command has found nothing in all of the place in which the open box looks.
    pub(crate) fn note_found_nowhere(&mut self, context: &mut Context<'_, Self>) {
        if let Some(open) = &mut self.open {
            open.is_nowhere = true;
            context.notify();
        }
    }

    /// Returns where the focus is.
    pub(crate) fn focus_place(&self, app: &App) -> FocusPlace {
        match EditTarget::current(app) {
            Some(EditTarget::Document(_)) | None => FocusPlace::Document,
            Some(EditTarget::ToolWindow(_) | EditTarget::ToolWindowHistory(_)) => FocusPlace::Elsewhere,
            Some(EditTarget::TextField(field)) => self.open.as_ref().map_or(FocusPlace::Elsewhere, |open| open.view.read(app).focus_place(&field)),
        }
    }

    /// Gives the focus to the part of the open box that is `place`, if it is one, with all the search text selected.
    pub(crate) fn focus_box(&self, place: FocusPlace, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.as_ref().filter(|_| matches!(place, FocusPlace::SearchText | FocusPlace::NewText)) else { return };
        open.view.update(context, |view, box_context| {
            view.select_text(&open.query, box_context);
            view.is_new_text_wanted = place == FocusPlace::NewText;
        });
        self.surface.focus(TextSurfaceFocus::CornerBox, context);
    }

    /// Returns what the state calls the open list of the box, or `None` when none is open.
    pub(crate) fn open_list_name(&self, app: &App) -> Option<&'static str> {
        self.open.as_ref()?.view.read(app).open_list_name(app)
    }

    /// Returns how large the text is drawn that the box lies over (QUICKFIND-039).
    pub(crate) fn zoom(&self, app: &App) -> ZoomLevel {
        self.surface.zoom(app).unwrap_or_default()
    }

    /// Returns what the open list of the box offers, if it is one of expressions (FINDFILES-075).
    pub(crate) fn listed_expressions(&self, app: &App) -> Option<ExpressionTarget> {
        self.open.as_ref()?.view.read(app).listed_expressions(app)
    }

    /// Returns how the last step went, or `None` when there was none.
    pub(crate) const fn last_step(&self) -> Option<&Guarded<LastStep>> {
        self.last_step.as_ref()
    }

    /// Opens the box, or begins anew with the one that is open: it looks for `query` from `start` on, or from the caret without one (QUICKFIND-003). The focus
    /// goes to it with all its text selected when it `takes_focus`.
    pub(crate) fn open(&mut self, query: Guarded<TextQuery>, start: Option<TextPlace>, takes_focus: bool, context: &mut Context<'_, Self>) {
        let place = self.place().unwrap_or_else(|| self.text.whole());
        self.open_in(place, (query, start), takes_focus, context);
    }

    /// Opens the box as [`Self::open`] does, looking in `place`. An area that it looks in already stays, but not one whose text is gone, and a selection only
    /// while nothing else is selected.
    pub(crate) fn open_in(
        &mut self,
        place: BoxPlace,
        (query, start): (Guarded<TextQuery>, Option<TextPlace>),
        takes_focus: bool,
        context: &mut Context<'_, Self>,
    ) {
        self.follow_text(context);
        let begin = start.unwrap_or_else(|| self.caret_place(context));
        if self.open.is_none() {
            let search = context.entity();
            let new_text = NewText::chosen_last(context).text;
            let view = context.new(|box_context| FindBox::new(&search, (&query, &new_text), box_context));
            let focus_handle = view.focus_handle(context);
            let key_context = if self.incremental.is_some() { INCREMENTAL_KEY_CONTEXT } else { TEXT_KEY_CONTEXT };
            let corner_box = CornerBox { view: view.clone().into(), focus_handle, key_context };
            self.surface.set_corner_box(Some(corner_box), context);
            let nothing = TextQuery { text: String::new(), ..query.unguarded().clone() };
            let pattern = TextPattern::new(&nothing);
            self.open = Some(OpenBox {
                pattern,
                query: Guarded::open(nothing),
                new_text,
                is_replace_shown: false,
                place: self.text.whole(),
                area: None,
                blocks: None,
                finding_blocks: None,
                waits_for_block: false,
                is_nowhere: false,
                start: begin,
                found: None,
                left_out: None,
                view,
            });
        }
        if let Some(open) = &mut self.open {
            open.start = begin;
        }
        let is_gone = self.area().is_some_and(SearchedArea::is_gone);
        if self.place() != Some(place) || is_gone || (place == BoxPlace::Selection && self.has_selection(context)) {
            self.begin_place(place, context);
        }
        if let Some(open) = self.open.as_ref().filter(|_| takes_focus) {
            open.view.update(context, |view, box_context| view.select_text(&query, box_context));
            self.surface.focus(TextSurfaceFocus::CornerBox, context);
        }
        self.look_for(query, false, context);
        context.emit(BoxUsed);
        // It goes on here when the box looked for that already, but now in another place.
        self.go_on(context);
    }

    /// Makes the open box look for `query`. The view goes to the first match when it `shows_match` (QUICKFIND-010). Without an open box nothing happens.
    pub(crate) fn look_for(&mut self, query: Guarded<TextQuery>, shows_match: bool, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.as_mut().filter(|open| open.query != query) else { return };
        let pattern = TextPattern::new(query.unguarded());
        open.pattern.clone_from(&pattern);
        open.query.clone_from(&query);
        open.is_nowhere = false;
        self.end_steps_of_the_user();
        self.collecting_edits = None;
        match pattern {
            Ok(pattern) if shows_match => self.steps.push_back(SearchStep::new(StepGoal::Show, (query, pattern), StepStart::Box)),
            Ok(_) => {}
            Err(_) => self.replace_box_matches(None, context),
        }
        self.go_on(context);
        context.notify();
    }

    /// Closes the box (QUICKFIND-004): the marks go, the search ends, and the view goes back to the caret. The text gets the focus when it `takes_focus`.
    pub(crate) fn close(&mut self, takes_focus: bool, context: &mut Context<'_, Self>) {
        if self.incremental.is_some() {
            return self.end_incremental(IncrementalEnd::Other, context);
        }
        self.end_steps_of_the_user();
        self.give_up_unknown_blocks(context);
        self.collecting_edits = None;
        self.replace_box_matches(None, context);
        self.open = None;
        self.surface.set_corner_box(None, context);
        self.surface.set_searched_area(None, context);
        if let Some((surface, selected)) = self.selected_text(context) {
            surface.show_range(selected, context);
        }
        if takes_focus {
            self.surface.focus(TextSurfaceFocus::Text, context);
        }
        self.go_on(context);
        context.notify();
    }

    /// Adds the step `goal` to a match of `query`, which `pattern` is made of, from `start` on.
    pub(crate) fn add_step(&mut self, goal: StepGoal, (query, pattern): (Guarded<TextQuery>, TextPattern), start: StepStart, context: &mut Context<'_, Self>) {
        self.follow_text(context);
        let mut step = SearchStep::new(goal, (query, pattern), start);
        if step.replacement().is_some() {
            step.place = self.place_when_asked(context);
            step.selected = self.seen.clone().filter(|_| self.steps.is_empty());
        }
        if step.is_of_the_user() {
            SharedSearch::take_message_back(context);
            // Without an open box the step says nothing about which one was used.
            if self.open.is_some() {
                context.emit(BoxUsed);
            }
        }
        if let Some(operation) = step.operation() {
            let replacement_count = step.replacement().map(|_| 0);
            self.last_step = Some(self.guarded(&step.query, LastStep { operation, status: LastStepStatus::Running, replacement_count }, context));
        }
        self.steps.push_back(step);
        self.go_on(context);
        context.notify();
    }

    /// Returns what the box shows, or `None` while it is closed.
    pub(crate) fn look(&self, app: &App) -> Option<BoxLook> {
        let open = self.open.as_ref()?;
        let now = self.text_now(app);
        let error = open.error().cloned();
        let number = if open.query.unguarded().text.is_empty() || error.is_some() {
            Some(MatchNumber { selected: None, count: 0, is_complete: true })
        } else {
            now.as_ref().and_then(|seen| Some((seen, open.matches_at(seen)?))).map(|(seen, matches)| MatchNumber {
                selected: matches.index_of(seen).map(|index| index.saturating_add(1)),
                count: matches.ranges().len(),
                is_complete: matches.rest().is_none(),
            })
        };
        let is_stepping =
            self.last_step.as_ref().map(Guarded::unguarded).is_some_and(|step| step.status == LastStepStatus::Running && step.replacement_count.is_none());
        Some(BoxLook {
            query: open.query.clone(),
            error,
            number,
            place: open.place,
            place_label: self.place_label(open.place, app),
            is_nowhere: open.is_nowhere,
            takes_long: self.takes_long(),
            is_searching: is_stepping || self.running.as_ref().is_some_and(|running| !running.is_replacement),
            direction: StepDirection::last(app),
        })
    }

    /// Takes note of what changed in the text: edits, after which it is searched again in a moment, and movements of the caret, which is then where the search
    /// begins (QUICKFIND-018). The box closes when the text is gone.
    pub(crate) fn follow_text(&mut self, context: &mut Context<'_, Self>) {
        if self.open.is_some() && self.text.is_gone(self.documents.read(context), context) {
            self.close(false, context);
        }
        self.follow_removed_lines(context);
        let now = self.text_now(context);
        if now == self.seen {
            return;
        }
        let before = mem::replace(&mut self.seen, now.clone());
        self.move_area(context);
        let start = self.open.as_ref().map(|open| {
            let (then, _) = before.as_ref().zip(now.as_ref()).filter(|(then, seen)| self.has_caret_stayed(then, seen, context))?;
            self.place_now(open.start, then, context)
        });
        if let Some(moved_start) = start {
            self.begin_at(moved_start, context);
        }
        let is_same_text = match (&before, &now) {
            (Some(then), Some(seen)) => then.has_text_of(seen),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if is_same_text {
            self.follow_user(before.as_ref().map(|seen| seen.click_count) != now.as_ref().map(|seen| seen.click_count), context);
        } else {
            drop_in_background(self.found_for_steps.take(), context);
            if before.is_some() && self.steps.is_empty() {
                self.collect_edits(context);
            } else {
                self.go_on(context);
            }
        }
        if !before.as_ref().zip(now.as_ref()).is_some_and(|(then, seen)| then.has_selection_of(seen)) {
            self.mark_selected_match(context);
        }
        self.follow_incremental(before.as_ref(), now.as_ref(), context);
        context.notify();
    }

    /// Makes `start` the place where the search of the box begins, or without one the caret, which somebody has put elsewhere then.
    fn begin_at(&mut self, start: Option<TextPlace>, app: &App) {
        let begin = start.unwrap_or_else(|| self.caret_place(app));
        if let Some(open) = &mut self.open {
            open.start = begin;
            if let Some(area) = open.area.as_mut().filter(|_| start.is_none()) {
                area.begins_at_edge = false;
            }
        }
    }

    /// Returns whether the selection of `now` is that of `before`, moved by nothing but the edits between.
    fn has_caret_stayed(&self, before: &SeenText, now: &SeenText, app: &App) -> bool {
        let is_moved = |side, from: &Range<ByteOffset>, to: &Range<ByteOffset>| {
            let moved = |offset, bias| self.surface_of(side)?.map_offset(offset, before.version_of(side), bias, app);
            [Bias::Left, Bias::Right].into_iter().any(|bias| moved(from.start, bias).zip(moved(from.end, bias)).is_some_and(|(start, end)| *to == (start..end)))
        };
        let has_removed_stayed = match (before.selected_removed(), now.selected_removed()) {
            (Some(from), Some(to)) => is_moved(ComparedSide::Left, from, to),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        has_removed_stayed && is_moved(ComparedSide::Right, &before.selected, &now.selected)
    }

    /// Follows the options, which all boxes share (QUICKFIND-006), but an incremental search goes by none of them. Only the view of the document in front goes
    /// to a match for it.
    fn follow_options(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.open.as_ref().filter(|_| self.incremental.is_none()) else { return };
        let query = open.query.clone().map(|shown| TextQuery { text: shown.text, ..SharedSearch::last_query(context).unguarded().clone() });
        let is_active = self.text.is_in_front(self.documents.read(context), context);
        self.look_for(query, is_active, context);
        context.notify();
    }

    /// Searches again after [`SEARCH_AGAIN_DELAY`], unless that is under way.
    fn collect_edits(&mut self, context: &mut Context<'_, Self>) {
        if self.open.is_none() || self.collecting_edits.is_some() {
            return;
        }
        self.collecting_edits = Some(context.spawn(async move |search, task_context| {
            task_context.background_executor().timer(SEARCH_AGAIN_DELAY).await;
            let gone_on = search.update(task_context, |this, update_context| {
                this.collecting_edits = None;
                this.go_on(update_context);
            });
            if gone_on.is_err() {
                tracing::debug!("a search was gone before it followed the edits");
            }
        }));
    }

    /// Takes the steps whose matches are known, and then searches for the next thing that is needed, if no search runs. One that nobody needs is stopped, and
    /// so is one that a replacement would have to wait for, because it has to be repeated afterwards anyway. The steps of the user wait while the block is not
    /// known that they are to stay in.
    pub(crate) fn go_on(&mut self, context: &mut Context<'_, Self>) {
        self.meet_needs(context);
        self.follow_work(context);
    }

    /// Does what [`Self::go_on`] says.
    fn meet_needs(&mut self, context: &mut Context<'_, Self>) {
        self.move_area(context);
        let is_waited_for = self.waits_for_area() || (!self.steps.is_empty() && self.first_ready_step().is_none());
        if self.collecting_edits.is_none() || is_waited_for {
            self.find_blocks(context);
        }
        self.find_blocks_of_steps(context);
        while self.running.is_none()
            && let Some(step) = self.first_ready_step().cloned()
        {
            if let Some(replacement) = step.replacement() {
                if step.replaces_selection() && !self.keeps_selection(&step, context) {
                    self.steps.pop_front();
                    self.give_up(&step, "Nothing was replaced, because something else was selected meanwhile.", context);
                    continue;
                }
                self.start_replacement(&step, replacement, context);
                return;
            }
            let Some(answer) = self.answer(&step, context) else { break };
            let outcome = match answer {
                StepAnswer::Certain(outcome) => Ok(outcome),
                StepAnswer::Refused(message) => Err(message),
                StepAnswer::AfterCounted(search) => {
                    self.start_search_after_counted(&step, search, context);
                    return;
                }
            };
            self.steps.pop_front();
            self.finish_step(&step, outcome, context);
        }
        if let Some(running) = &self.running {
            let is_in_the_way = self.steps.front().is_some_and(|step| step.replacement().is_some()) || !self.needs(&running.query, running.area);
            if is_in_the_way && !running.is_replacement {
                running.stop();
            }
        } else if let Some((query, pattern, area)) = self.next_need(context) {
            self.start_search((query, area), pattern, context);
        }
    }

    /// Returns the first step, unless it has to wait for the block that it is to stay in.
    fn first_ready_step(&self) -> Option<&SearchStep> {
        let waits = |step: &SearchStep| match step.place {
            StepPlace::OfBox => self.waits_for_block(),
            StepPlace::BlockAt(..) => true,
            StepPlace::Document | StepPlace::Area(_) => false,
        };
        self.steps.front().filter(|step| !(step.is_of_the_user() && waits(step)))
    }

    /// Returns whether what is selected is still what it was when `step` was asked for, but for edits. The first time that the step has its turn, it is.
    fn keeps_selection(&mut self, step: &SearchStep, app: &App) -> bool {
        let Some(now) = self.text_now(app) else { return true };
        if let Some(asked) = &step.selected {
            return self.has_caret_stayed(asked, &now, app);
        }
        if let Some(first) = self.steps.front_mut() {
            first.selected = Some(now);
        }
        true
    }

    /// Returns whether the box or a step looks for `query` in the area with the number `area`.
    fn needs(&self, query: &TextQuery, area: u64) -> bool {
        self.is_in_box(query, area) || self.steps.iter().any(|step| step.query.unguarded() == query && self.area_of(step) == area)
    }

    /// Returns whether the box looks for `query` in the area with the number `area`.
    pub(crate) fn is_in_box(&self, query: &TextQuery, area: u64) -> bool {
        self.box_query().map(Guarded::unguarded) == Some(query) && self.area_number() == area
    }

    /// Returns the number of the area that `step` searches: a step of the user that of the box, or the one it was asked for in, and one of an agent the whole
    /// document (QUICKFIND-034).
    pub(crate) fn area_of(&self, step: &SearchStep) -> u64 {
        match &step.place {
            StepPlace::Area(area) if step.is_of_the_user() => area.number,
            StepPlace::OfBox | StepPlace::BlockAt(..) if step.is_of_the_user() => self.area_number(),
            StepPlace::OfBox | StepPlace::BlockAt(..) | StepPlace::Document | StepPlace::Area(_) => WHOLE_DOCUMENT,
        }
    }

    /// Returns what has to be looked for next, and the number of the area where: something new in the box first, because the user waits for it, then the first
    /// step, then the box again after edits. The query is a plain one here, as in [`Found`] and [`RunningSearch`], which only compare it.
    fn next_need(&self, app: &App) -> Option<(TextQuery, TextPattern, u64)> {
        let now = self.text_now(app)?;
        let area = self.area_number();
        let of_box = self.open.as_ref().filter(|_| !self.waits_for_area()).and_then(|open| Some((open, open.pattern.as_ref().ok()?)));
        let of_step = || self.first_ready_step().map(|step| (step.query.unguarded().clone(), step.pattern.clone(), self.area_of(step)));
        match of_box {
            Some((open, pattern)) if !open.was_searched() => Some((open.query.unguarded().clone(), pattern.clone(), area)),
            Some((open, pattern)) => of_step().or_else(|| {
                let is_known = open.found.as_ref().is_some_and(|found| found.answers(open.query.unguarded(), area, &now));
                (!is_known && self.collecting_edits.is_none()).then(|| (open.query.unguarded().clone(), pattern.clone(), area))
            }),
            None => of_step(),
        }
    }

    /// Starts looking for `query`, which `pattern` is made of, in the area with the number `area`. When the box has nothing for it yet, what is on the screen
    /// comes first.
    fn start_search(&mut self, (query, area): (TextQuery, u64), pattern: TextPattern, context: &mut Context<'_, Self>) {
        let Some(text) = self.surface.text_snapshot(context) else { return };
        let version = text.version();
        let comparison = self.text_now(context).and_then(|now| now.comparison().cloned());
        let parts = self.parts_of(area, version);
        let is_new = self.is_in_box(&query, area) && self.open.as_ref().is_some_and(|open| !open.was_searched());
        let visible = if is_new { self.surface.visible_range(context) } else { None };
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (stops_first, stops_rest) = (Arc::clone(&is_stopped), Arc::clone(&is_stopped));
        let (looked_for, refused) = (query.clone(), comparison.clone());
        let following = context.spawn(async move |search, task_context| {
            let preparing = task_context.background_spawn(async move {
                let prepared = PreparedSearch::new(&pattern, (version, comparison.as_ref()), || text.to_text(), parts)?;
                let marks = visible.map_or([None, None], |range| prepared.marks_near(range, &stops_first));
                Ok::<_, String>((prepared, marks, comparison))
            });
            let (matches, searched) = match preparing.await {
                Ok((prepared, marks, searched)) => {
                    let marked = search.update(task_context, |this, update_context| this.mark_near((&looked_for, area), marks, update_context));
                    if marked.is_err() {
                        return;
                    }
                    (task_context.background_spawn(async move { Matches::find(prepared, &stops_rest) }).await, searched)
                }
                Err(message) => (Some(Err(message)), refused),
            };
            let found = matches.map(|outcome| Found { query: looked_for, area, version, comparison: searched, matches: outcome });
            if search.update(task_context, |this, update_context| this.end_search(found, update_context)).is_err() {
                tracing::debug!("a search ended after its document was closed");
            }
        });
        self.running = Some(RunningSearch::new((query, area), is_stopped, following));
    }

    /// Marks what was found on the screen for `query` in the area with the number `area`, before all of it is searched.
    fn mark_near(&self, (query, area): (&TextQuery, u64), marks: MarksOfTexts, context: &mut Context<'_, Self>) {
        if marks.iter().any(Option::is_some) && self.is_in_box(query, area) {
            let [matches, _] = self.text.mark_kinds();
            self.set_marks(matches, marks, context);
        }
    }

    /// Shows `marks` as those of `kind` in the text and in the removed lines in it.
    fn set_marks(&self, kind: &'static TextMarkKind, [marks, of_removed]: MarksOfTexts, context: &mut Context<'_, Self>) {
        self.surface.set_marks(kind, marks, context);
        if let Some((removed, _)) = &self.removed {
            removed.set_marks(kind, of_removed, context);
        }
    }

    /// Takes over `found`, or nothing when the search was stopped, and goes on. Matches of an older text are shown too, where they are now, until there are
    /// newer ones.
    fn end_search(&mut self, found: Option<Found>, context: &mut Context<'_, Self>) {
        self.running = None;
        if let Some(ended) = found {
            if self.is_in_box(&ended.query, ended.area) {
                self.replace_box_matches(Some(ended), context);
            } else {
                drop_in_background(self.found_for_steps.replace(ended), context);
            }
        }
        self.go_on(context);
        context.notify();
    }

    /// Makes `found` what the box shows and marks.
    fn replace_box_matches(&mut self, found: Option<Found>, context: &mut Context<'_, Self>) {
        let Some(open) = &mut self.open else { return };
        let marks = found.as_ref().and_then(|new| new.matches.as_ref().ok()).map_or([None, None], |matches| matches.marks(None));
        let earlier = mem::replace(&mut open.found, found);
        open.left_out = None;
        let [kind, _] = self.text.mark_kinds();
        self.set_marks(kind, marks, context);
        self.mark_selected_match(context);
        drop_in_background(earlier, context);
    }

    /// Marks the match that is selected, if one is. While the matches are older than the text nobody can say so. With an incremental search the match has only
    /// this mark, and the others have theirs (QUICKFIND-037).
    fn mark_selected_match(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = &mut self.open else { return };
        let selected = self.seen.as_ref().and_then(|seen| {
            let matches = open.matches_at(seen)?;
            let index = matches.index_of(seen)?;
            Some((index, matches.mark_of(index, seen)))
        });
        let left_out = selected.as_ref().map(|(index, _)| *index).filter(|_| self.incremental.is_some());
        let mut other_marks = None;
        if open.left_out != left_out
            && let Some(matches) = open.found.as_ref().and_then(|found| found.matches.as_ref().ok())
        {
            other_marks = Some(matches.marks(left_out));
            open.left_out = left_out;
        }
        let [of_all, of_selected] = self.text.mark_kinds();
        self.set_marks(of_selected, selected.map_or([None, None], |(_, mark)| mark), context);
        if let Some(marks) = other_marks {
            self.set_marks(of_all, marks, context);
        }
    }

    /// Returns what was found for `step` in the text as it is `now`, if it was looked for.
    fn found_for(&self, step: &SearchStep, now: &SeenText) -> Option<&Found> {
        let of_box = self.open.as_ref().and_then(|open| open.found.as_ref());
        let area = self.area_of(step);
        of_box.into_iter().chain(&self.found_for_steps).find(|found| found.answers(step.query.unguarded(), area, now))
    }

    /// Returns what is known about the match that `step` goes to, or `None` while the text as it is now was not searched for it.
    fn answer(&self, step: &SearchStep, app: &App) -> Option<StepAnswer> {
        let now = self.text_now(app)?;
        let matches = match &self.found_for(step, &now)?.matches {
            Ok(matches) => matches,
            Err(message) => return Some(StepAnswer::Refused(message.clone())),
        };
        let passes = step.passes_over_removed_lines();
        let search = self.match_search(step, &now, matches, app).passing_over_removed_lines(matches.layout().filter(|_| passes));
        let mut first = search.clone();
        let outcome = |found: Option<MatchInStep>| {
            let place = found.as_ref().map(|known| &known.place);
            let passed_over = if passes { matches.passed_over(search.origin(), place, &matches.selection(&now)) } else { 0 };
            StepAnswer::Certain(StepOutcome { found, layout: matches.layout().cloned(), passed_over })
        };
        Some(match first.look_at(if passes { matches.replaceable() } else { matches.ranges() }) {
            Some(found) => outcome(Some(found)),
            None if matches.rest().is_some() => StepAnswer::AfterCounted(search),
            None => outcome(first.finish()),
        })
    }

    /// Returns the search among `matches` for the one that `step` goes to in the text as it is `now`.
    fn match_search(&self, step: &SearchStep, now: &SeenText, matches: &Matches, app: &App) -> MatchSearch {
        let direction = step.direction();
        let layout = matches.layout();
        let start_at = |place: TextPlace| layout.map_or(place.offset, |known| known.start_at(place));
        // Right after it was chosen, an area is gone through from its edge, whichever end of the selection has the caret (QUICKFIND-034).
        let chosen_now = self.area().filter(|area| area.begins_at_edge && step.start == StepStart::Box);
        if let Some(extent) = chosen_now.and_then(|area| layout.map_or_else(|| area.parts().cloned(), |known| Some(known.parts(area.parts()?)))?.extent()) {
            return MatchSearch::new(direction, if direction == StepDirection::Next { extent.start } else { extent.end }, None);
        }
        let begin = match &step.start {
            StepStart::Box => self.open.as_ref().map(|open| start_at(open.start)),
            StepStart::Caret => Some(start_at(self.caret_place(app))),
            StepStart::Incremental => {
                let begin = self.incremental.as_ref().map_or_default(|search| start_at(search.origin));
                return MatchSearch::new(direction, begin, None).ending_before_origin();
            }
            StepStart::Beside(side, place, version) => {
                let end = if direction == StepDirection::Next { place.end } else { place.start };
                let moved = self.surface_of(*side).and_then(|surface| surface.map_offset(end, *version, Bias::Left, app));
                moved.map(|offset| TextPlace { side: *side, offset }).map(|behind| match layout {
                    Some(known) if direction == StepDirection::Next => known.start_behind(behind),
                    Some(_) | None => start_at(behind),
                })
            }
        }
        .unwrap_or_default();
        // The selection can begin before the caret, and a match in it does not come before it.
        let selected = matches.selection(now);
        let origin = if direction == StepDirection::Previous { begin.min(selected.start) } else { begin };
        MatchSearch::new(direction, origin, (step.goal != StepGoal::Show).then_some(selected))
    }

    /// Goes on with `search` for `step` among the matches after those that were counted.
    fn start_search_after_counted(&mut self, step: &SearchStep, search: MatchSearch, context: &mut Context<'_, Self>) {
        let Some(now) = self.text_now(context) else { return };
        let Some(matches) = self.found_for(step, &now).and_then(|found| found.matches.as_ref().ok()) else { return };
        let Some(rest) = matches.rest().map(Arc::clone) else { return };
        let (counted, layout) = (Arc::clone(matches.ranges()), matches.layout().cloned());
        let is_stopped = Arc::new(AtomicBool::new(false));
        let stops = Arc::clone(&is_stopped);
        let following = context.spawn(async move |this, task_context| {
            let outcome = task_context.background_spawn(async move { search.run(&counted, &rest, &stops) }).await;
            let ended = this.update(task_context, |document_search, update_context| {
                // How many were passed over among so many nobody counts.
                let ended = outcome.map(|found| StepOutcome { found, layout, passed_over: 0 });
                document_search.end_search_after_counted(ended, &now, update_context);
            });
            if ended.is_err() {
                tracing::debug!("a step ended after its document was closed");
            }
        });
        self.running = Some(RunningSearch::new((step.query.unguarded().clone(), self.area_of(step)), is_stopped, following));
    }

    /// Ends the first step with `outcome`, unless the search was stopped or the text is not the one that was `searched` any more; then the step begins again.
    fn end_search_after_counted(&mut self, outcome: Result<StepOutcome, SearchStopped>, searched: &SeenText, context: &mut Context<'_, Self>) {
        let Some(running) = self.running.take() else { return };
        let is_current = self.text_now(context).is_some_and(|seen| seen.has_text_of(searched));
        if is_current
            && let Ok(ended) = outcome
            && let Some(step) = self.steps.pop_front_if(|step| *step.query.unguarded() == running.query)
        {
            self.finish_step(&step, Ok(ended), context);
        }
        self.go_on(context);
        context.notify();
    }

    /// Ends `step` with `outcome`: the match, or `None` when there is none, or why nothing could be looked for.
    fn finish_step(&mut self, step: &SearchStep, outcome: Result<StepOutcome, String>, context: &mut Context<'_, Self>) {
        let (operation, origin, replacement_count) = match step.goal {
            StepGoal::Select { operation, origin, replacement_count, .. } => (operation, origin, replacement_count),
            StepGoal::SelectIncrementally(_) => {
                if let Ok(known) = outcome
                    && known.found.is_some()
                    && self.go_to_match(step, &known, CommandOrigin::User, context).is_ok()
                    && let Some(running) = &mut self.incremental
                {
                    running.has_selected = true;
                }
                return;
            }
            StepGoal::Show | StepGoal::Replace(_) => {
                if let Ok(StepOutcome { found: Some(found), layout, .. }) = outcome {
                    self.show_match(&found.place, layout.as_deref(), context);
                }
                return;
            }
        };
        let status = match outcome.and_then(|known| self.go_to_match(step, &known, origin, context)) {
            Ok(()) => LastStepStatus::Found,
            // What was asked for is done. That there is no other match is nothing to complain about.
            Err(_) if replacement_count > Some(0) => LastStepStatus::Found,
            Err(message) => {
                if step.is_of_the_user() {
                    let told = self.guarded(&step.query, message.clone(), context);
                    SharedSearch::warn(context, told);
                }
                LastStepStatus::NotFound(message)
            }
        };
        self.set_last_step(self.guarded(&step.query, LastStep { operation, status, replacement_count }, context));
    }

    /// Selects the match that `step` has come to for `origin`, and says so when the search began again at the other end to get there or has passed over
    /// matches in removed lines.
    ///
    /// # Errors
    ///
    /// Returns that there is no match, or why they may not do that.
    fn go_to_match(&mut self, step: &SearchStep, known: &StepOutcome, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        let passed_over = passed_over_message(known.passed_over);
        let Some(found) = &known.found else {
            return Err(passed_over.map_or_else(|| not_found(step.query.unguarded()), |passed| format!("Nothing was replaced. {passed}")));
        };
        let ends = known.layout.as_ref().map(|layout| layout.ends_of(&found.place));
        // It is still what was asked for then, by whoever asked, so this looks again at what they may use.
        CommandDispatcher::run_for(context, origin, |app| match ends {
            Some(both) => self.select_in_both(both, app),
            None => self.select(found.place.clone(), app),
        })?;
        if let Some(open) = &mut self.open {
            open.start = ends.map_or_else(|| found.place.start.into(), |[start, _]| start);
            if let Some(area) = &mut open.area {
                area.begins_at_edge = false;
            }
        }
        self.seen = self.text_now(context);
        self.mark_selected_match(context);
        let mut told = None;
        if found.has_begun_again {
            let end = if step.direction() == StepDirection::Next { "start" } else { "end" };
            let searched = match self.place() {
                Some(BoxPlace::CurrentBlock) => "block",
                Some(BoxPlace::Selection) => "selection",
                Some(BoxPlace::CurrentWindow) => "window",
                Some(_) | None => "document",
            };
            told = Some(format!("The search began again at the {end} of the {searched}."));
        }
        let sentences: Vec<String> = told.into_iter().chain(passed_over).collect();
        if !sentences.is_empty() && step.is_of_the_user() {
            let message = self.guarded(&step.query, sentences.join(" "), context);
            SharedSearch::inform(context, message);
        }
        Ok(())
    }

    /// Returns `told`, which tells what became of a search for `query` in the text as it is now, with what an agent needs to read it: what it needs for the
    /// query and for the text (DEBUGRUN-082).
    pub(crate) fn guarded<T>(&self, query: &Guarded<TextQuery>, told: T, app: &App) -> Guarded<T> {
        query.with_value(told).also_needing(self.text.needs(app))
    }

    /// Makes `step` the state of the last step, unless another one was asked for since. It stays as guarded as it was, because the tool window can show another
    /// text by now.
    pub(crate) fn set_last_step(&mut self, step: Guarded<LastStep>) {
        if let Some(last) = self.last_step.take_if(|last| last.unguarded().operation == step.unguarded().operation) {
            self.last_step = Some(step.also_needing(last.needs()));
        }
    }

    /// Selects `place` for whoever asks now.
    ///
    /// # Errors
    ///
    /// Returns why they may not do that.
    fn select(&self, place: Range<ByteOffset>, app: &mut App) -> Result<(), String> {
        let surface = self.text.surface(self.documents.read(app), app)?;
        surface.select_range(place, app);
        Ok(())
    }

    /// Selects what is seen from one of `ends` to the other, in the text and in the removed lines in it, for whoever asks now.
    ///
    /// # Errors
    ///
    /// Returns why they may not do that, or that there are no removed lines any more.
    pub(crate) fn select_in_both(&self, ends: [TextPlace; 2], app: &mut App) -> Result<(), String> {
        self.text.surface(self.documents.read(app), app)?;
        let joined = self.text.joined(self.documents.read(app), app).ok_or("The removed lines are not shown any more.")?;
        (joined.select)(ends.map(|end| (end.side, end.offset)), app);
        Ok(())
    }

    /// Scrolls to the match at `place`, which with `layout` is a place in the joined text. Of one in both texts the start is shown.
    fn show_match(&self, place: &Range<ByteOffset>, layout: Option<&JoinedLayout>, context: &mut Context<'_, Self>) {
        let first = layout.and_then(|known| known.pieces_of(place).next());
        let (side, range) = first.unwrap_or_else(|| (ComparedSide::Right, place.clone()));
        if let Some(surface) = self.surface_of(side).cloned() {
            surface.show_range(range, context);
        }
    }

    /// Follows which removed lines are shown in the text. Marks do not stay in those that are not shown there any more, because another box can belong to them.
    fn follow_removed_lines(&mut self, context: &mut Context<'_, Self>) {
        let shown = self.text.joined(self.documents.read(context), context).map(|joined| joined.removed);
        if shown.as_ref().map(TextSurfaceHandle::id) == self.removed.as_ref().map(|(known, _)| known.id()) {
            return;
        }
        if self.removed.is_some() {
            for kind in self.text.mark_kinds() {
                self.set_marks(kind, [None, None], context);
            }
        }
        let followed = context.weak_entity();
        let follow: Rc<dyn Fn(&mut App)> = Rc::new(move |app| {
            if followed.update(app, Self::follow_text).is_err() {
                tracing::debug!("removed lines changed after their search was gone");
            }
        });
        self.removed = shown.map(|surface| {
            let subscription = surface.observe(context, follow);
            (surface, subscription)
        });
    }

    /// Returns what draws the text on `side`: the removed lines on the left, if there are any, and the text itself on the right.
    pub(crate) fn surface_of(&self, side: ComparedSide) -> Option<&TextSurfaceHandle> {
        match side {
            ComparedSide::Left => self.removed.as_ref().map(|(surface, _)| surface),
            ComparedSide::Right => Some(&self.surface),
        }
    }

    /// Returns where `place` of the text as it was in `then` is now, or `None` when that is not known.
    pub(crate) fn place_now(&self, place: TextPlace, then: &SeenText, app: &App) -> Option<TextPlace> {
        let offset = self.surface_of(place.side)?.map_offset(place.offset, then.version_of(place.side), Bias::Right, app)?;
        Some(TextPlace { offset, ..place })
    }

    /// Returns where the caret is, which can be in a removed line, or the start of the text while there is none.
    pub(crate) fn caret_place(&self, app: &App) -> TextPlace {
        let removed = self.text_now(app).filter(SeenText::is_in_removed_lines).and_then(|_| self.surface_of(ComparedSide::Left)?.caret(app));
        removed.map_or_else(|| self.caret(app).unwrap_or_default().into(), |offset| TextPlace { side: ComparedSide::Left, offset })
    }

    /// Returns what is selected, with the surface that shows it: that of the removed lines when all of it is in those.
    pub(crate) fn selected_text(&self, app: &App) -> Option<(TextSurfaceHandle, Range<ByteOffset>)> {
        let now = self.text_now(app)?;
        let removed = now.selected_removed().filter(|_| now.is_in_removed_lines()).cloned().zip(self.surface_of(ComparedSide::Left).cloned());
        Some(removed.map_or_else(|| (self.surface.clone(), now.selected.clone()), |(range, surface)| (surface, range)))
    }

    /// Ends the steps that the user asked for, when they look for something else now or close the box. Replacements are carried out all the same
    /// (QUICKFIND-024).
    fn end_steps_of_the_user(&mut self) {
        let (ended, left): (VecDeque<_>, VecDeque<_>) =
            mem::take(&mut self.steps).into_iter().partition(|step| step.is_of_the_user() && step.replacement().is_none());
        self.steps = left;
        if let Some(last) = self.last_step.take_if(|last| ended.iter().any(|step| step.operation() == Some(last.unguarded().operation))) {
            let has_replaced = last.unguarded().replacement_count > Some(0);
            self.last_step = has_replaced.then(|| last.map(|step| LastStep { status: LastStepStatus::Found, ..step }));
        }
    }

    /// Returns where the caret is.
    pub(crate) fn caret(&self, app: &App) -> Option<ByteOffset> {
        self.surface.caret(app)
    }

    /// Returns the version of the text and what is selected, or `None` while there is no text.
    pub(crate) fn text_now(&self, app: &App) -> Option<SeenText> {
        Some(SeenText {
            version: self.surface.text_snapshot(app)?.version(),
            selected: self.surface.selected_range(app)?,
            click_count: self.surface.click_count(app)?,
            removed: self
                .text
                .joined(self.documents.read(app), app)
                .filter(|_| self.removed.is_some())
                .map(|joined| SeenRemovedLines { comparison: joined.comparison, selected: joined.selected_removed }),
        })
    }
}

/// Why nothing is replaced in the text of a tool window.
pub(crate) const CANNOT_BE_CHANGED: &str = "This text can be searched, but not changed.";

/// Returns the sentence that says that `count` matches in removed lines were passed over, unless there were none (COMPARE-053).
pub(crate) fn passed_over_message(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 match in removed lines was passed over.".to_owned()),
        _ => Some(format!("{count} matches in removed lines were passed over.")),
    }
}

/// Returns the sentence that says that nothing was found for `query`. It is as guarded as the query and the text that was searched.
pub(crate) fn not_found(query: &TextQuery) -> String {
    format!("\"{}\" was not found.", query.quoted())
}

#[cfg(test)]
#[path = "../tests/unit/document_search.rs"]
mod tests;
