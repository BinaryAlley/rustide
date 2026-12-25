//! The [`DiagnosticTools`] type.

use std::{borrow::Cow, collections::HashSet, time::Duration};

use gpui::{Context, Subscription};
use rustide_platform::PathDestination;
use rustide_user_interface::{FileAccess, ListSelection, SelectionChange, SettingsRegistry};

use crate::{
    collection_marks::CollectionMarks,
    diagnostic_tool::{DiagnosticTool, ENABLED_SETTING},
    event_log::EventLog,
    event_rows::{EventRowKey, EventRows},
    graph_kind::GraphKind,
    pause::{EventPlace, Pause, PauseKind, Resumption},
    place_destinations::PlaceDestinations,
    run_stretches::{RunStretch, RunStretches},
    session_event::{EventKind, FilterKind, NewEvent, SessionEvent},
    session_time::SessionTime,
    time_span::TimeSpan,
    time_view::TimeView,
    value_series::ValueSeries,
};

/// The kilobytes of a megabyte.
const MEGABYTE: f64 = 1_024.0;

/// The largest value of a scale until something is measured, and always that of the processor (DIAGTOOLS-042, DIAGTOOLS-045).
const FIRST_SCALE: f64 = 100.0;

/// What the window says before the first session (DIAGTOOLS-101).
const NOTHING_COLLECTED: &str = "Nothing was collected yet. Start debugging to see how a program uses the memory and the processor.";

/// What the window says while the user has switched the collecting off (DIAGTOOLS-006).
const SWITCHED_OFF: &str = "Diagnostic Tools is switched off. The options have it on the page Debugging > General.";

/// What the window says when the user switched the collecting on while a program is debugged (DIAGTOOLS-006).
const FROM_NEXT_SESSION: &str = "Diagnostic Tools is switched on now, and collects from the next debugging session on.";

/// How far a session has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CollectionStatus {
    /// There was none yet, or the last one was not collected.
    NotStarted,
    /// A program is debugged, and nothing is collected because that was switched off when it was started.
    Skipped,
    /// The program runs.
    Running,
    /// The program is paused.
    Paused,
    /// The session is over, and its data is kept.
    Ended,
}

/// What a tool has measured.
#[derive(Debug)]
pub(crate) struct Measurement {
    /// The values.
    pub(crate) values: ValueSeries,
    /// Whether the tool is part of the session.
    pub(crate) is_collected: bool,
    /// Why it cannot collect, when it cannot.
    pub(crate) problem: Option<String>,
}

/// What Diagnostic Tools has collected in the last debugging session, and which part of it is looked at. It works without a window.
///
/// It does not know where the numbers come from. Whoever measures calls [`Self::begin_session`], then the other functions as things happen, each with the time
/// that the program has run in this session, and [`Self::end_session`]. Without a session they change nothing. Measured values, collections, exceptions and
/// output may be told late, with the time at which they happened; one that comes after a later one of its kind counts as that one (DIAGTOOLS-145). Each call
/// costs the same however long the session is, so all of them can be made on the UI thread.
///
/// After [`Self::end_session`], collections, exceptions and output of the session that has ended are still taken, because the runtime tells of the last ones
/// late. They move neither the session time nor the view.
#[derive(Debug)]
pub struct DiagnosticTools {
    /// How far the session has come.
    status: CollectionStatus,
    /// Whether the user wants anything to be collected, which counts from the next session on.
    is_switched_on: bool,
    /// What is missing in the session because the runtime of the program does not tell it, in whole sentences.
    runtime_problem: Option<String>,
    /// How long the program has run in the session.
    now: SessionTime,
    /// The memory in megabytes.
    memory: Measurement,
    /// The share of all processors in percent.
    processor: Measurement,
    /// The garbage collections.
    collections: CollectionMarks,
    /// The stretches that the program ran.
    stretches: RunStretches,
    /// Where the paths of the places of the pauses led.
    destinations: PlaceDestinations,
    /// When the program went on last, in whichever way.
    ran_from: SessionTime,
    /// When it went on last with Continue, where the selection of a pause begins.
    continued_from: SessionTime,
    /// The events.
    events: EventLog,
    /// The number of the pause that the program stands at.
    present_event: Option<u64>,
    /// The number of the selected event.
    selected_event: Option<u64>,
    /// The rows of the selected event.
    selected_rows: ListSelection<EventRows>,
    /// What is searched for in the events.
    search: String,
    /// Counts the changes of the rows, so that the window makes them anew only then.
    rows_revision: u64,
    /// The part of the session in view.
    view: TimeView,
    /// The selected stretch.
    selection: Option<TimeSpan>,
    /// Whether a pause has selected it, and not the user.
    is_selected_by_pause: bool,
    /// The graphs that are folded away.
    folded: HashSet<GraphKind>,
    /// The subscription to the settings.
    _subscription: Subscription,
}

impl Measurement {
    /// Returns one without values, of a tool that is part of the session if `is_collected`.
    fn new(is_collected: bool) -> Self {
        Self { values: ValueSeries::default(), is_collected, problem: None }
    }
}

/// What the measuring and the debugger tell.
impl DiagnosticTools {
    /// Creates it before the first session.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        Self {
            status: CollectionStatus::NotStarted,
            is_switched_on: SettingsRegistry::get(context, &ENABLED_SETTING),
            runtime_problem: None,
            now: SessionTime::default(),
            memory: Measurement::new(false),
            processor: Measurement::new(false),
            collections: CollectionMarks::default(),
            stretches: RunStretches::default(),
            destinations: PlaceDestinations::default(),
            ran_from: SessionTime::default(),
            continued_from: SessionTime::default(),
            events: EventLog::default(),
            present_event: None,
            selected_event: None,
            selected_rows: ListSelection::default(),
            search: String::new(),
            rows_revision: 0,
            view: TimeView::default(),
            selection: None,
            is_selected_by_pause: false,
            folded: HashSet::new(),
            // Which tools are chosen shows in the window.
            _subscription: context.observe_global::<SettingsRegistry>(|this, settings_context| {
                this.is_switched_on = SettingsRegistry::get(settings_context, &ENABLED_SETTING);
                settings_context.notify();
            }),
        }
    }

    /// Begins a session: the data of the one before is dropped, and the time begins at 0 (DIAGTOOLS-020, DIAGTOOLS-102). Afterwards [`Self::collects`] tells
    /// what to measure.
    pub fn begin_session(&mut self, context: &mut Context<'_, Self>) {
        self.status = CollectionStatus::Running;
        self.runtime_problem = None;
        self.now = SessionTime::default();
        self.memory = Measurement::new(DiagnosticTool::MemoryUsage.is_chosen(context));
        self.processor = Measurement::new(DiagnosticTool::CpuUsage.is_chosen(context));
        self.collections = CollectionMarks::default();
        self.stretches = RunStretches::default();
        self.destinations = PlaceDestinations::default();
        self.ran_from = SessionTime::default();
        self.continued_from = SessionTime::default();
        self.events = EventLog::default();
        self.events.search(&self.search);
        self.present_event = None;
        self.view.reset(self.now);
        self.selection = None;
        self.select_no_event();
        self.changed_rows(context);
    }

    /// Says that a program is debugged and nothing of it is collected, because the user has switched that off. The data of the session before is dropped
    /// (DIAGTOOLS-146). [`Self::end_session`] is called for it as well.
    pub fn skip_session(&mut self, context: &mut Context<'_, Self>) {
        self.begin_session(context);
        self.status = CollectionStatus::Skipped;
    }

    /// Returns whether the session collects what `tool` measures, which the user chose before it began.
    pub const fn collects(&self, tool: DiagnosticTool) -> bool {
        match tool {
            DiagnosticTool::CpuUsage => self.processor.is_collected,
            DiagnosticTool::MemoryUsage => self.memory.is_collected,
        }
    }

    /// Says that the program has run for `time`, also when nothing was measured then. The line with the session time follows this (DIAGTOOLS-015).
    pub fn advance(&mut self, time: Duration, context: &mut Context<'_, Self>) {
        if self.reach(time).is_some() {
            context.notify();
        }
    }

    /// Adds that the process had `bytes` of private memory at `time` (DIAGTOOLS-041).
    pub fn add_memory(&mut self, time: Duration, bytes: u64, context: &mut Context<'_, Self>) {
        if self.reach(time).is_none() || !self.memory.is_collected {
            return;
        }
        // A value came after all.
        self.memory.problem = None;
        let kilobytes = u32::try_from(bytes / 1_024).unwrap_or(u32::MAX);
        self.memory.values.push(time.into(), f64::from(kilobytes) / MEGABYTE);
        context.notify();
    }

    /// Adds that the program used `percent` of all processors together at `time` (DIAGTOOLS-045).
    pub fn add_processor_share(&mut self, time: Duration, percent: f64, context: &mut Context<'_, Self>) {
        if self.reach(time).is_none() || !self.processor.is_collected {
            return;
        }
        self.processor.problem = None;
        // Rounding of the measured times can give a little more than all.
        self.processor.values.push(time.into(), percent.min(FIRST_SCALE));
        context.notify();
    }

    /// Adds a garbage collection of `generation` at `time` (DIAGTOOLS-043).
    pub fn add_collection(&mut self, time: Duration, generation: u8, context: &mut Context<'_, Self>) {
        if let Some(happened) = self.time_of(time).filter(|_| self.memory.is_collected) {
            self.collections.push(happened, generation);
            context.notify();
        }
    }

    /// Says that the program has paused at `time`. What it ran since the last Continue is selected (DIAGTOOLS-033, DIAGTOOLS-050).
    pub fn pause(&mut self, time: Duration, pause: Pause, context: &mut Context<'_, Self>) {
        let Some(now) = self.reach(time) else { return };
        self.status = CollectionStatus::Paused;
        let span = TimeSpan::new(self.ran_from, now);
        let Pause { kind, place, thread } = pause;
        let event = NewEvent { kind: EventKind::Pause(kind), time: now, duration: Some(span.length()), place: place.clone(), thread, text: String::new() };
        let number = self.events.push(event);
        self.stretches.push(RunStretch { span, event: number, kind, place });
        self.ran_from = now;
        self.present_event = Some(number);
        let selected = TimeSpan::new(self.continued_from, now);
        if selected.length() > 0.0 {
            self.selection = Some(selected);
            self.is_selected_by_pause = true;
            self.view.make_room_for(selected);
        }
        self.changed_rows(context);
    }

    /// Says that the program stands at `place`, which is known only a moment after it has paused (DIAGTOOLS-140).
    pub fn place_pause(&mut self, place: &EventPlace, context: &mut Context<'_, Self>) {
        let Some(number) = self.present_event else { return };
        self.events.set_place(number, place);
        self.stretches.set_place(number, place);
        self.changed_rows(context);
    }

    /// Says that the path of the place of the last pause led to `destination` then, links followed. That can be known only after the program has gone on. As
    /// long as nobody says it, agents get the pause without its place (DIAGTOOLS-148).
    pub fn follow_place(&mut self, destination: PathDestination, context: &mut Context<'_, Self>) {
        if let Some(number) = self.stretches.last_event() {
            self.destinations.push(number, destination);
            self.changed_rows(context);
        }
    }

    /// Says that the paused program goes on. After Continue the view follows again, unless the user selected something (DIAGTOOLS-133).
    pub fn go_on(&mut self, resumption: Resumption, context: &mut Context<'_, Self>) {
        if self.status != CollectionStatus::Paused {
            return;
        }
        self.status = CollectionStatus::Running;
        self.present_event = None;
        self.ran_from = self.now;
        if resumption == Resumption::Continue {
            self.continued_from = self.now;
            if self.is_selected_by_pause && self.selection.take().is_some() {
                self.view.follow(self.now);
            }
        }
        self.changed_rows(context);
    }

    /// Adds an exception that the program threw at `time` in `thread` without pausing. `text` is its type and its message (DIAGTOOLS-073).
    pub fn add_exception(&mut self, time: Duration, thread: Option<u64>, text: &str, context: &mut Context<'_, Self>) {
        self.add_event(EventKind::Exception, time, thread, text, context);
    }

    /// Adds `text` that the program wrote at `time` in `thread` (DIAGTOOLS-073).
    pub fn add_output(&mut self, time: Duration, thread: Option<u64>, text: &str, context: &mut Context<'_, Self>) {
        self.add_event(EventKind::Output, time, thread, text, context);
    }

    /// Ends the session. Its data stays, and all of it is in view (DIAGTOOLS-100).
    pub fn end_session(&mut self, context: &mut Context<'_, Self>) {
        if self.is_in_session() {
            self.status = CollectionStatus::Ended;
            self.present_event = None;
            self.view.show_whole(self.now);
            self.changed_rows(context);
        } else if self.status == CollectionStatus::Skipped {
            self.status = CollectionStatus::NotStarted;
            context.notify();
        }
    }

    /// Says that `tool` cannot collect in this session, and why in one sentence, which stands in place of its graph (DIAGTOOLS-008).
    pub fn cannot_collect(&mut self, tool: DiagnosticTool, reason: &str, context: &mut Context<'_, Self>) {
        let measurement = match tool {
            DiagnosticTool::CpuUsage => &mut self.processor,
            DiagnosticTool::MemoryUsage => &mut self.memory,
        };
        measurement.problem = Some(reason.to_owned());
        context.notify();
    }

    /// Says in the sentence `problem` what is missing in this session because the runtime of the program does not tell it, and why. The graphs of the memory
    /// and the processor stay as they are (DIAGTOOLS-142).
    pub fn add_runtime_problem(&mut self, problem: &str, context: &mut Context<'_, Self>) {
        if self.is_in_session() {
            let known = self.runtime_problem.take();
            self.runtime_problem = Some(known.map_or_else(|| problem.to_owned(), |before| format!("{before} {problem}")));
            context.notify();
        }
    }

    /// Takes note that the program has run for `time`, and returns the present, or `None` outside a session.
    fn reach(&mut self, time: Duration) -> Option<SessionTime> {
        if !self.is_in_session() {
            return None;
        }
        self.now = self.now.later_of(time.into());
        self.view.advance(self.now);
        Some(self.now)
    }

    /// Returns when in the session something happened that is told to have been at `time`, or `None` without a session. The present reaches up to it, but after
    /// the end the session stands still, and nothing of it happened later (DIAGTOOLS-145).
    fn time_of(&mut self, time: Duration) -> Option<SessionTime> {
        if self.status == CollectionStatus::Ended {
            return Some(self.now.earlier_of(time.into()));
        }
        self.reach(time).map(|_| time.into())
    }

    /// Adds an event that is no pause.
    fn add_event(&mut self, kind: EventKind, time: Duration, thread: Option<u64>, text: &str, context: &mut Context<'_, Self>) {
        if let Some(happened) = self.time_of(time) {
            self.events.push(NewEvent { kind, time: happened, duration: None, place: None, thread, text: text.to_owned() });
            self.changed_rows(context);
        }
    }
}

/// What the commands do.
impl DiagnosticTools {
    /// Halves the time in the view (DIAGTOOLS-026).
    pub(crate) fn zoom_in(&mut self, context: &mut Context<'_, Self>) {
        self.view.zoom_in();
        context.notify();
    }

    /// Doubles the time in the view (DIAGTOOLS-026).
    pub(crate) fn zoom_out(&mut self, context: &mut Context<'_, Self>) {
        self.view.zoom_out(self.now, self.selection.is_some());
        context.notify();
    }

    /// Drops the selection and shows the present at the first scale (DIAGTOOLS-027), or the whole session after its end (DIAGTOOLS-138).
    pub(crate) fn reset_view(&mut self, context: &mut Context<'_, Self>) {
        self.selection = None;
        if self.status == CollectionStatus::Ended {
            self.view.show_whole(self.now);
        } else {
            self.view.reset(self.now);
        }
        self.changed_rows(context);
    }

    /// Fills the view with the selection (DIAGTOOLS-028).
    pub(crate) fn zoom_to_selection(&mut self, context: &mut Context<'_, Self>) {
        if let Some(selection) = self.selection {
            self.view.show(selection);
            context.notify();
        }
    }

    /// Selects what of `stretch` lies in the session, and lets the view stand still (DIAGTOOLS-030, DIAGTOOLS-032).
    ///
    /// # Errors
    ///
    /// Returns that nothing of the session lies in it.
    pub(crate) fn select_time(&mut self, stretch: TimeSpan, context: &mut Context<'_, Self>) -> Result<(), String> {
        let selected = TimeSpan::new(stretch.start().earlier_of(self.now), stretch.end().earlier_of(self.now));
        if selected.length() <= 0.0 || !self.has_data() {
            return Err("No time of the session lies between start and end.".to_owned());
        }
        self.selection = Some(selected);
        self.is_selected_by_pause = false;
        self.view.stand_still();
        self.changed_rows(context);
        Ok(())
    }

    /// Puts `time` at the left edge of the view (DIAGTOOLS-025).
    ///
    /// # Errors
    ///
    /// Returns that no session is shown.
    pub(crate) fn scroll_to(&mut self, time: SessionTime, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.has_data() {
            return Err("There is nothing to scroll, because no session is shown.".to_owned());
        }
        self.view.scroll_to(time, self.now, self.selection.is_some());
        context.notify();
        Ok(())
    }

    /// Folds `graph` away, or unfolds it (DIAGTOOLS-040).
    pub(crate) fn toggle_graph(&mut self, graph: GraphKind, context: &mut Context<'_, Self>) {
        if !self.folded.remove(&graph) {
            self.folded.insert(graph);
        }
        context.notify();
    }

    /// Selects the event `number` (DIAGTOOLS-072).
    ///
    /// # Errors
    ///
    /// Returns that there is no such event.
    pub(crate) fn select_event(&mut self, number: u64, context: &mut Context<'_, Self>) -> Result<(), String> {
        let event = self.events.event(number).ok_or_else(|| format!("There is no event {number}."))?;
        let has_link = event.place().is_some();
        let rows = EventRows::default();
        // The rows with the link come later, but selecting single rows needs none. The event itself is selected last, so that the keys go on from it.
        if has_link {
            drop(self.selected_rows.select(&rows, EventRowKey::Link(number), SelectionChange::Only));
            drop(self.selected_rows.select(&rows, EventRowKey::Event(number), SelectionChange::Toggle));
        } else {
            drop(self.selected_rows.select(&rows, EventRowKey::Event(number), SelectionChange::Only));
        }
        self.selected_event = Some(number);
        self.changed_rows(context);
        Ok(())
    }

    /// Selects the stretch that the event `number` ended, and that event, or none when it was left out since (DIAGTOOLS-052).
    ///
    /// # Errors
    ///
    /// Returns that no stretch ended with such an event, or that it took no time.
    pub(crate) fn select_stretch(&mut self, number: u64, context: &mut Context<'_, Self>) -> Result<(), String> {
        let span = self.stretches.of_event(number).ok_or_else(|| format!("No stretch that the program ran ended with an event {number}."))?.span;
        self.select_time(span, context)?;
        if self.events.event(number).is_some() {
            return self.select_event(number, context);
        }
        // There are bars for more pauses than events, because output and exceptions take the room of these too.
        self.select_no_event();
        self.changed_rows(context);
        Ok(())
    }

    /// Shows or hides the events of `kind` (DIAGTOOLS-074).
    ///
    /// # Errors
    ///
    /// Returns that there are no events of that kind.
    pub(crate) fn toggle_event_kind(&mut self, kind: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let found = self.events.kinds().map(|(present, _, _)| present).find(|present| present.name() == kind);
        self.events.toggle_kind(found.ok_or_else(|| format!("There are no events of a kind \"{kind}\" that can be filtered."))?);
        self.changed_rows(context);
        Ok(())
    }

    /// Lists only the events that have `text` (DIAGTOOLS-075).
    pub(crate) fn search_events(&mut self, text: &str, context: &mut Context<'_, Self>) {
        text.clone_into(&mut self.search);
        self.events.search(text);
        self.changed_rows(context);
    }

    /// Takes note that the graphs are `width` pixels wide.
    pub(crate) fn set_width(&mut self, width: f64, context: &mut Context<'_, Self>) {
        if (self.view.width() - width).abs() > 0.5 {
            self.view.set_width(width, self.now);
            context.notify();
        }
    }

    /// Selects no event.
    fn select_no_event(&mut self) {
        self.selected_event = None;
        drop(self.selected_rows.clear());
    }

    /// Takes note that other events are listed than before.
    fn changed_rows(&mut self, context: &mut Context<'_, Self>) {
        self.rows_revision = self.rows_revision.wrapping_add(1);
        context.notify();
    }
}

/// What the window and the states read.
impl DiagnosticTools {
    /// Returns how far the session has come.
    pub(crate) const fn status(&self) -> CollectionStatus {
        self.status
    }

    /// Returns whether there is something to look at: a session goes on, or one was collected and the collecting is not switched off now (DIAGTOOLS-146).
    pub(crate) fn has_data(&self) -> bool {
        self.is_in_session() || (self.status == CollectionStatus::Ended && self.is_switched_on)
    }

    /// Returns whether the window shows nothing but that the collecting is switched off (DIAGTOOLS-006).
    pub(crate) fn is_switched_off(&self) -> bool {
        !self.is_switched_on && !self.is_in_session()
    }

    /// Returns what the window says in place of the data when there is nothing to look at.
    pub(crate) fn message(&self) -> Option<&'static str> {
        if self.has_data() {
            None
        } else if self.is_switched_off() {
            Some(SWITCHED_OFF)
        } else if self.status == CollectionStatus::Skipped {
            Some(FROM_NEXT_SESSION)
        } else {
            Some(NOTHING_COLLECTED)
        }
    }

    /// Returns what is missing in the session because the runtime does not tell it, in whole sentences (DIAGTOOLS-142).
    pub(crate) fn runtime_problem(&self) -> Option<&str> {
        self.runtime_problem.as_deref().filter(|_| self.has_data())
    }

    /// Returns whether a session goes on.
    pub(crate) fn is_in_session(&self) -> bool {
        matches!(self.status, CollectionStatus::Running | CollectionStatus::Paused)
    }

    /// Returns how long the program has run.
    pub(crate) const fn now(&self) -> SessionTime {
        self.now
    }

    /// Returns the part of the session in view.
    pub(crate) const fn view(&self) -> &TimeView {
        &self.view
    }

    /// Returns the selected stretch.
    pub(crate) const fn selection(&self) -> Option<TimeSpan> {
        self.selection
    }

    /// Returns what was measured for `graph`, which is nothing for the track with the events.
    pub(crate) const fn measurement(&self, graph: GraphKind) -> Option<&Measurement> {
        match graph {
            GraphKind::Events => None,
            GraphKind::Memory => Some(&self.memory),
            GraphKind::Processor => Some(&self.processor),
        }
    }

    /// Returns the largest value of the scale of `graph`: a tenth more than the largest value of the memory, and always 100 for the processor
    /// (DIAGTOOLS-042, DIAGTOOLS-045).
    pub(crate) fn scale(&self, graph: GraphKind) -> f64 {
        let largest = self.memory.values.largest().filter(|_| graph == GraphKind::Memory);
        largest.map_or(FIRST_SCALE, |value| (value * 11.0 / 10.0).round().max(1.0))
    }

    /// Returns the graphs that the session has.
    pub(crate) fn graphs(&self) -> impl Iterator<Item = GraphKind> {
        GraphKind::ALL.into_iter().filter(|graph| self.measurement(*graph).is_none_or(|measurement| measurement.is_collected))
    }

    /// Returns whether `graph` is folded away.
    pub(crate) fn is_folded(&self, graph: GraphKind) -> bool {
        self.folded.contains(&graph)
    }

    /// Returns the garbage collections.
    pub(crate) const fn collections(&self) -> &CollectionMarks {
        &self.collections
    }

    /// Returns the stretches that the program ran.
    pub(crate) const fn stretches(&self) -> &RunStretches {
        &self.stretches
    }

    /// Returns the events.
    pub(crate) const fn events(&self) -> &EventLog {
        &self.events
    }

    /// Returns the events to list, as rows.
    pub(crate) fn event_rows(&self) -> EventRows {
        self.events.rows(self.selection, self.selected_event).with_present(self.present_event)
    }

    /// Returns the events to list for the one with `access`, as rows without a link. What is searched for is not looked for in the places that this one is not
    /// told of (DIAGTOOLS-148). Each event of them is told with [`Self::told_event`].
    pub(crate) fn told_rows(&self, access: &FileAccess) -> EventRows {
        if access.is_unrestricted() || self.search.is_empty() {
            return self.events.rows(self.selection, None);
        }
        self.events.rows_where(self.selection, |event| self.events.finds(&self.told_event(event, access)))
    }

    /// Returns `event` as the one with `access` is told of it: without its place when that lies outside the folders that this one may use (DIAGTOOLS-148).
    pub(crate) fn told_event<'event>(&self, event: &'event SessionEvent, access: &FileAccess) -> Cow<'event, SessionEvent> {
        let is_hidden = event.place().is_some() && self.told_place(event.number(), event.place(), access).is_none();
        if is_hidden { Cow::Owned(event.without_place()) } else { Cow::Borrowed(event) }
    }

    /// Returns `place`, where the event `number` happened, if the one with `access` may be told of it (DIAGTOOLS-148).
    pub(crate) fn told_place<'place>(&self, number: u64, place: Option<&'place EventPlace>, access: &FileAccess) -> Option<&'place EventPlace> {
        place.filter(|told| access.check_told_file(&told.file, self.destinations.of(number)).is_ok())
    }

    /// Returns the place of the selected event if it has one that the one with `access` may be told of.
    pub(crate) fn selected_place(&self, access: &FileAccess) -> Option<&EventPlace> {
        let event = self.selected_event()?;
        self.told_place(event.number(), event.place(), access)
    }

    /// Returns a number that is another one whenever other rows are listed.
    pub(crate) const fn rows_revision(&self) -> u64 {
        self.rows_revision
    }

    /// Returns the number of the pause that the program stands at.
    pub(crate) const fn present_event(&self) -> Option<u64> {
        self.present_event
    }

    /// Returns the number of the selected event.
    pub(crate) const fn selected_event_number(&self) -> Option<u64> {
        self.selected_event
    }

    /// Returns the selected event.
    fn selected_event(&self) -> Option<&SessionEvent> {
        self.events.event(self.selected_event?)
    }

    /// Returns which rows are selected.
    pub(crate) const fn selected_rows(&self) -> &ListSelection<EventRows> {
        &self.selected_rows
    }

    /// Returns what is searched for in the events.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Returns whether Reset View changes anything (DIAGTOOLS-012, DIAGTOOLS-138).
    pub(crate) fn can_reset_view(&self) -> bool {
        let is_reset = match self.status {
            CollectionStatus::NotStarted | CollectionStatus::Skipped => return false,
            CollectionStatus::Ended => self.view.is_whole(),
            CollectionStatus::Running | CollectionStatus::Paused => self.view.is_following() && self.view.is_at_first_scale(),
        };
        self.has_data() && (self.selection.is_some() || !is_reset)
    }

    /// Returns whether the user chose other tools than those of the session that goes on (DIAGTOOLS-016).
    pub(crate) fn has_other_tools_chosen(&self, [cpu_usage, memory_usage]: [bool; 2]) -> bool {
        self.is_in_session() && (cpu_usage != self.processor.is_collected || memory_usage != self.memory.is_collected)
    }

    /// Returns what the filter's menu shows: each kind that has events, how many, and whether they are listed.
    pub(crate) fn event_kinds(&self) -> impl Iterator<Item = (FilterKind, usize, bool)> {
        self.events.kinds()
    }

    /// Returns why the pause at the end of `stretch` happened, as the window calls it.
    pub(crate) const fn pause_label(stretch: &RunStretch) -> &'static str {
        PauseKind::label(stretch.kind)
    }
}
