//! The [`WindowLayoutStore`] type.

use std::{collections::BTreeMap, mem, time::Duration};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, Context, Entity, FutureExt as _, Subscription, Task, Window, WindowBounds};
use rustide_workspace::{WindowLayoutFile, WindowLayoutFileError};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    DockLayout, DockingEvent, DockingService, FloatingHost, MainWindowPlace, Monitor, MonitorId,
    shown_toolbars::ShownToolbars,
    stored_main_window::{MainWindowOpening, StoredMainWindow},
    stored_tool_windows::StoredToolWindows,
    stored_toolbars::StoredToolbars,
    window_placing::{Placing, own_place},
};

/// How long after the last change the layout is written (DOCK-049).
const WRITE_DELAY: Duration = Duration::from_millis(500);

/// How long the main window waits for the stored layout (DOCK-054).
const READING_PATIENCE: Duration = Duration::from_millis(500);

/// The name of the section with the main window (ADR 0008).
const MAIN_WINDOW: &str = "mainWindow";

/// The name of the section with the tool windows (ADR 0008).
const TOOL_WINDOWS: &str = "toolWindows";

/// The name of the section with the arrangements that features have of the tool windows (ADR 0008).
const ARRANGEMENTS: &str = "toolWindowArrangements";

/// The name of the section with the toolbars (ADR 0008).
const TOOLBARS: &str = "toolbars";

/// What is behind [`crate::WindowLayout`]: what the file holds as far as this Rustide knows, and what it should hold.
///
/// One task on the background executor does everything with the file, in the order it is told to, so a later write never ends before an earlier one. It needs
/// nothing from the user interface thread, which may be busy ending Rustide.
pub(crate) struct WindowLayoutStore {
    /// What reads and writes the file. It comes before `orders`, so that it is dropped first: closing the channel wakes a task that waits for it while the
    /// channel is locked, and a task that cannot run any more is dropped right there, which needs the lock too.
    _file_task: Task<()>,
    /// Where writes are ordered.
    orders: Sender<WriteOrder>,
    /// What takes over what was read, until it has.
    reading: Option<Task<()>>,
    /// Who waits until the file was read.
    waiting: Vec<oneshot::Sender<()>>,
    /// Whether there are monitors whose places a program can choose. The system is asked only when the monitors change, not at every step of a moved window.
    can_choose_places: bool,
    /// What tells of other monitors.
    _monitor_subscription: Subscription,
    /// Whether the main window did not wait any longer, so that what is read changes nothing any more.
    is_too_late: bool,
    /// What was read and waits for the tool windows.
    stored: Option<StoredLayout>,
    /// The tool windows, once they are followed.
    docking: Option<FollowedDocking>,
    /// Where the main window was, if that was kept and read in time.
    stored_main_window: Option<StoredMainWindow>,
    /// The main window, once it is followed.
    main_window: Option<FollowedMainWindow>,
    /// How often somebody had shown or hidden toolbars when they began to be followed.
    toolbar_change_count: usize,
    /// What tells of toolbars that are shown or hidden.
    _toolbar_subscription: Subscription,
    /// What is kept, by the name of its section.
    sections: BTreeMap<&'static str, KeptSection>,
    /// What writes the changes once nothing has changed for a while.
    writing: Option<Task<()>>,
    /// Whether Rustide is exiting. What the windows do from then on, such as closing, is no change.
    is_finished: bool,
}

/// What was read from the file.
#[derive(Default)]
struct StoredLayout {
    /// Where the main window was, if that was kept.
    main_window: Option<StoredMainWindow>,
    /// Where the tool windows were in the usual arrangement, if that was kept.
    tool_windows: Option<DockLayout>,
    /// Where they were in the arrangements of features, by name.
    arrangements: BTreeMap<String, DockLayout>,
    /// Which toolbars were hidden, if that was kept.
    toolbars: Option<StoredToolbars>,
}

/// The tool windows that are followed.
struct FollowedDocking {
    /// The tool windows.
    service: Entity<DockingService>,
    /// What would have been kept of them when they began to be followed: the default layout.
    at_first: Value,
    /// How often they had been put back at their default places by then.
    reset_count: usize,
    /// What tells of changes.
    _subscriptions: [Subscription; 2],
}

impl FollowedDocking {
    /// Returns whether the tool windows were put back at their default places since they are followed.
    fn was_reset(&self, app: &App) -> bool {
        self.service.read(app).reset_count() != self.reset_count
    }
}

/// The main window, which is followed.
struct FollowedMainWindow {
    /// What is kept of it.
    place: MainWindowPlace,
    /// How it was when that was last looked at, unless it was minimized.
    last_seen: Option<WindowBounds>,
    /// The monitor that it is on. It is looked up only when that changes, not at every step of a move.
    monitor: Option<MonitorId>,
    /// Whether Rustide itself moves it now, which is no change.
    is_being_placed: bool,
    /// Whether `place` is where the window is, because the user has moved or resized it.
    is_moved: bool,
    /// What tells of changes.
    _subscriptions: [Subscription; 2],
}

/// A section of the file.
struct KeptSection {
    /// What the file holds, or will once everything ordered is written; `None` when it must be written anyhow. While nothing was read and nothing has changed,
    /// it is what this Rustide has.
    written: Option<Value>,
    /// What it should hold.
    current: Value,
}

impl KeptSection {
    /// Returns a section in which nothing has changed yet.
    fn unchanged(current: Value) -> Self {
        Self { written: Some(current.clone()), current }
    }

    /// Returns whether it has to be written.
    fn is_due(&self) -> bool {
        self.written.as_ref() != Some(&self.current)
    }
}

/// Sections to write to the file.
struct WriteOrder {
    /// The sections.
    sections: Map<String, Value>,
    /// Who is told whether they were written.
    finished: oneshot::Sender<bool>,
}

impl WindowLayoutStore {
    /// Creates a store that begins to read `file`.
    pub(crate) fn new(file: WindowLayoutFile, context: &mut Context<'_, Self>) -> Self {
        let (orders, received_orders) = async_channel::unbounded();
        let (read, stored) = oneshot::channel();
        let file_task = context.background_spawn(serve_file(file, read, received_orders));
        let reading = context.spawn(async move |store, task_context| {
            let Ok(stored) = stored.await else { return };
            if store.update(task_context, |this, update_context| this.take_over(stored, update_context)).is_err() {
                tracing::debug!("the window layout was gone before its file was read");
            }
        });
        let store = context.weak_entity();
        let monitor_subscription = context.observe_displays(move |_, app| {
            let can_choose_places = !Monitor::all(app).is_empty();
            if store.update(app, |this, _| this.can_choose_places = can_choose_places).is_err() {
                tracing::debug!("the monitors have changed after the window layout was gone");
            }
        });
        Self {
            _file_task: file_task,
            orders,
            reading: Some(reading),
            waiting: Vec::new(),
            can_choose_places: !Monitor::all(context).is_empty(),
            _monitor_subscription: monitor_subscription,
            is_too_late: false,
            stored: None,
            docking: None,
            stored_main_window: None,
            main_window: None,
            toolbar_change_count: ShownToolbars::change_count(context),
            _toolbar_subscription: context.observe_global::<ShownToolbars>(Self::toolbars_changed),
            sections: BTreeMap::from([(TOOLBARS, KeptSection::unchanged(toolbars_section(context)))]),
            writing: None,
            is_finished: false,
        }
    }

    /// Follows the tool windows of `docking`.
    pub(crate) fn follow(&mut self, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) {
        let at_first = tool_windows_section(docking, self.can_choose_places, context);
        self.sections.insert(TOOL_WINDOWS, KeptSection::unchanged(at_first.clone()));
        let service = docking.read(context);
        let arrangements = arrangements_section(service.arrangements(), keeps_places(service, self.can_choose_places));
        self.sections.insert(ARRANGEMENTS, KeptSection::unchanged(arrangements));
        let subscriptions = [
            context.observe(docking, |this, _, update_context| this.tool_windows_changed(update_context)),
            context.subscribe(docking, |this, _, event: &DockingEvent, update_context| match event {
                DockingEvent::FloatingWindowMoved(_) => this.tool_windows_changed(update_context),
                DockingEvent::FocusRequested(_) | DockingEvent::PositionMenuRequested(_) | DockingEvent::Closed(_) | DockingEvent::WorkGoesOnInMainWindow => {}
            }),
        ];
        let reset_count = docking.read(context).reset_count();
        self.docking = Some(FollowedDocking { service: docking.clone(), at_first, reset_count, _subscriptions: subscriptions });
        self.place_tool_windows(context);
    }

    /// Returns where the main window opens, if that was kept.
    pub(crate) fn main_window_opening(&self, app: &App) -> Option<MainWindowOpening> {
        self.stored_main_window.as_ref().map(|stored| stored.opening(app))
    }

    /// Follows the main window `window`, which opens with the bounds `opened_with`.
    pub(crate) fn follow_main_window(&mut self, window: &mut Window, opened_with: WindowBounds, context: &mut Context<'_, Self>) {
        let monitor = Monitor::id_of(window, context);
        let place = self
            .stored_main_window
            .as_ref()
            .map_or_else(|| MainWindowPlace::after(None, opened_with, monitor.clone()), |stored| stored.main_window_place(opened_with.get_bounds()));
        self.sections.insert(MAIN_WINDOW, KeptSection::unchanged(main_window_section(&place, self.can_choose_places)));
        let subscriptions =
            [context.observe_window_bounds(window, Self::main_window_changed), context.observe_window_display(window, Self::main_window_monitor_changed)];
        let last_seen = seen_bounds(window);
        self.main_window = Some(FollowedMainWindow { place, last_seen, monitor, is_being_placed: false, is_moved: false, _subscriptions: subscriptions });
    }

    /// Takes note that Rustide itself moves the main window `window`, which is no change.
    pub(crate) fn main_window_placed(&mut self, step: Placing, window: &Window) {
        let Some(main_window) = &mut self.main_window else { return };
        main_window.is_being_placed = step == Placing::Begins;
        main_window.last_seen = seen_bounds(window);
    }

    /// Takes note that the main window is somewhere else, or maximized, or no longer so (MAINWIN-051).
    fn main_window_changed(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(main_window) = self.main_window.as_mut().filter(|main_window| !main_window.is_being_placed) else { return };
        let Some(seen) = seen_bounds(window).filter(|seen| Some(*seen) != main_window.last_seen) else { return };
        main_window.last_seen = Some(seen);
        main_window.is_moved |= matches!(seen, WindowBounds::Windowed(_));
        self.note_main_window(seen, context);
    }

    /// Takes note that the main window is on another monitor, which gpui says only after the step that brought it there.
    fn main_window_monitor_changed(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(main_window) = &mut self.main_window else { return };
        main_window.monitor = Monitor::id_of(window, context);
        if let Some(bounds) = own_place(window).filter(|_| main_window.is_moved) {
            self.note_main_window(WindowBounds::Windowed(bounds), context);
        }
    }

    /// Takes note that the main window was `seen`.
    fn note_main_window(&mut self, seen: WindowBounds, context: &mut Context<'_, Self>) {
        let Some(main_window) = &mut self.main_window else { return };
        let place = MainWindowPlace::after(Some(&main_window.place), seen, main_window.monitor.clone());
        if place != main_window.place {
            let section = main_window_section(&place, self.can_choose_places);
            main_window.place = place;
            self.note(MAIN_WINDOW, section, context);
        }
    }

    /// Returns a task that ends when what the file holds is in force, or after [`READING_PATIENCE`]. What is read later changes nothing any more.
    pub(crate) fn loaded(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        if self.reading.is_none() {
            return Task::ready(());
        }
        let (sender, loaded) = oneshot::channel();
        self.waiting.push(sender);
        let executor = context.background_executor().clone();
        context.spawn(async move |store, task_context| {
            if loaded.with_timeout(READING_PATIENCE, &executor).await.is_ok() {
                return;
            }
            tracing::warn!("reading the window layout takes too long, so the default one is shown");
            if store.update(task_context, |this, _| this.is_too_late = this.reading.is_some()).is_err() {
                tracing::debug!("the window layout was gone before its file was read");
            }
        })
    }

    /// Orders the write of everything that the file does not have yet, also while it is still being read, and takes note of nothing more. The returned task
    /// ends when that is done. Why something could not be written is in the log already, so it does not say it again.
    pub(crate) fn finish(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.is_finished = true;
        self.writing = None;
        let Some((_, finished)) = self.order_write() else { return Task::ready(Ok(())) };
        context.background_spawn(async move {
            if finished.await.is_err() {
                tracing::debug!("Rustide exits without having written the window layout");
            }
            Ok(())
        })
    }

    /// Takes over `stored`, which was read from the file.
    fn take_over(&mut self, mut stored: StoredLayout, context: &mut Context<'_, Self>) {
        self.reading = None;
        self.stored_main_window = stored.main_window.take().filter(|_| !self.is_too_late);
        if let Some(toolbars) = stored.toolbars.take() {
            self.restore_toolbars(toolbars, context);
        }
        self.stored = Some(stored);
        self.place_tool_windows(context);
        for waiting in mem::take(&mut self.waiting) {
            if waiting.send(()).is_err() {
                tracing::debug!("nobody waits for the window layout any more");
            }
        }
    }

    /// Puts the tool windows where they were, once the file was read and they are followed. When the user has changed something meanwhile, that replaces what
    /// is in the file instead (DOCK-054).
    fn place_tool_windows(&mut self, context: &mut Context<'_, Self>) {
        self.adopt_arrangements(context);
        let Some(docking) = &self.docking else { return };
        let Some(layout) = self.stored.as_mut().and_then(|stored| stored.tool_windows.take()) else { return };
        let Some(section) = self.sections.get_mut(TOOL_WINDOWS) else { return };
        let has_file_the_default = section.written.as_ref() == Some(&docking.at_first);
        section.current = tool_windows_section(&docking.service, self.can_choose_places, context);
        let is_untouched = section.current == docking.at_first && !docking.was_reset(context);
        if is_untouched && !self.is_too_late && !self.is_finished {
            docking.service.update(context, |service, service_context| service.restore(layout, service_context));
            section.current = tool_windows_section(&docking.service, self.can_choose_places, context);
            if has_file_the_default {
                section.written = Some(section.current.clone());
            }
        }
        self.write_later(context);
    }

    /// Hands the arrangements that were read over to the tool windows, once those are followed. They change nothing that can be seen, so it is never too late.
    fn adopt_arrangements(&mut self, context: &mut Context<'_, Self>) {
        let (Some(docking), Some(stored)) = (&self.docking, &mut self.stored) else { return };
        let Some(section) = self.sections.get_mut(ARRANGEMENTS) else { return };
        let arrangements = mem::take(&mut stored.arrangements);
        let is_place_kept = keeps_places(docking.service.read(context), self.can_choose_places);
        section.written = Some(arrangements_section(arrangements.iter().map(|(name, layout)| (name.as_str(), layout)), is_place_kept));
        docking.service.update(context, |service, _| service.adopt_arrangements(arrangements));
        section.current = arrangements_section(docking.service.read(context).arrangements(), is_place_kept);
        self.write_later(context);
    }

    /// Takes note of where the tool windows are now. The default layout that the user has asked for replaces the one in the file, also when that was not read
    /// yet and nobody can say whether it is another one.
    fn tool_windows_changed(&mut self, context: &mut Context<'_, Self>) {
        let Some(docking) = &self.docking else { return };
        let current = tool_windows_section(&docking.service, self.can_choose_places, context);
        let service = docking.service.read(context);
        let arrangements = arrangements_section(service.arrangements(), keeps_places(service, self.can_choose_places));
        if self.reading.is_some()
            && docking.was_reset(context)
            && let Some(section) = self.sections.get_mut(TOOL_WINDOWS)
        {
            section.written = None;
            self.write_later(context);
        }
        self.note(TOOL_WINDOWS, current, context);
        self.note(ARRANGEMENTS, arrangements, context);
    }

    /// Hides the toolbars that were hidden, once the file was read, unless it is too late or the user has shown or hidden toolbars meanwhile (DOCK-054).
    fn restore_toolbars(&mut self, stored: StoredToolbars, context: &mut Context<'_, Self>) {
        let is_untouched = ShownToolbars::change_count(context) == self.toolbar_change_count;
        if is_untouched && !self.is_too_late && !self.is_finished {
            ShownToolbars::restore(context, stored.hidden);
            self.sections.insert(TOOLBARS, KeptSection::unchanged(toolbars_section(context)));
        }
    }

    /// Takes note of which toolbars are hidden now. What the user does before the file was read replaces what is in it, also when nobody can say yet whether
    /// that is something else.
    fn toolbars_changed(&mut self, context: &mut Context<'_, Self>) {
        if self.reading.is_some()
            && let Some(section) = self.sections.get_mut(TOOLBARS)
        {
            section.written = None;
            self.write_later(context);
        }
        let current = toolbars_section(context);
        self.note(TOOLBARS, current, context);
    }

    /// Takes note that the section `name` should hold `current`, and writes it later if that is a change.
    fn note(&mut self, name: &'static str, current: Value, context: &mut Context<'_, Self>) {
        let Some(section) = self.sections.get_mut(name).filter(|section| section.current != current && !self.is_finished) else { return };
        section.current = current;
        self.write_later(context);
    }

    /// Writes what the file does not have yet once nothing has changed for [`WRITE_DELAY`].
    fn write_later(&mut self, context: &mut Context<'_, Self>) {
        if self.is_finished || !self.sections.iter().any(|(name, section)| is_written_now(name, section, self.reading.is_some())) {
            self.writing = None;
            return;
        }
        let delay = context.background_executor().timer(WRITE_DELAY);
        self.writing = Some(context.spawn(async move |store, task_context| {
            delay.await;
            if store.update(task_context, Self::write).is_err() {
                tracing::debug!("the window layout was gone before it was written");
            }
        }));
    }

    /// Orders the write of everything that the file does not have yet, and takes note when it fails: it is tried again with the next change and when Rustide
    /// exits.
    fn write(&mut self, context: &mut Context<'_, Self>) {
        let Some((sections, finished)) = self.order_write() else { return };
        let followed = context.spawn(async move |store, task_context| {
            if finished.await.unwrap_or_default() {
                return;
            }
            let noted = store.update(task_context, |this, _| {
                for (name, section) in &mut this.sections {
                    if section.written.as_ref() == sections.get(*name) {
                        section.written = None;
                    }
                }
            });
            if noted.is_err() {
                tracing::debug!("the window layout was gone before it was written");
            }
        });
        followed.detach();
    }

    /// Orders the write of everything that the file does not have yet. Returns what is written and what tells whether it was, or `None` when nothing is due.
    fn order_write(&mut self) -> Option<(Map<String, Value>, oneshot::Receiver<bool>)> {
        let mut sections = Map::new();
        let is_reading = self.reading.is_some();
        for (name, section) in self.sections.iter_mut().filter(|(name, section)| is_written_now(name, section, is_reading)) {
            section.written = Some(section.current.clone());
            sections.insert((*name).to_owned(), section.current.clone());
        }
        if sections.is_empty() {
            return None;
        }
        let (finished, receiver) = oneshot::channel();
        if self.orders.try_send(WriteOrder { sections: sections.clone(), finished }).is_err() {
            tracing::warn!("nothing writes the window layout any more");
        }
        Some((sections, receiver))
    }
}

impl StoredLayout {
    /// Returns what `sections` of the file say.
    ///
    /// # Errors
    ///
    /// Returns what in them cannot be (DOCK-052).
    fn read(sections: &Map<String, Value>) -> Result<Self, String> {
        let main_window = sections.get(MAIN_WINDOW).map(StoredMainWindow::read).transpose()?;
        let tool_windows = sections.get(TOOL_WINDOWS).map(StoredToolWindows::read).transpose()?;
        let arrangements = sections.get(ARRANGEMENTS).map(read_arrangements).transpose()?.unwrap_or_default();
        let toolbars = sections.get(TOOLBARS).map(StoredToolbars::read).transpose()?;
        Ok(Self { main_window, tool_windows, arrangements, toolbars })
    }
}

/// Returns the arrangements that `section` of the file describes, by name.
///
/// # Errors
///
/// Returns what in it cannot be (DOCK-052).
fn read_arrangements(section: &Value) -> Result<BTreeMap<String, DockLayout>, String> {
    let arrangements = section.as_object().ok_or("the arrangements of the tool windows have no names")?;
    arrangements.iter().map(|(name, stored)| Ok((name.clone(), StoredToolWindows::read(stored)?))).collect()
}

/// Returns whether the section `name` is to be written now. While the file is still being read (`is_reading`), nobody knows which arrangements it has, and a
/// write would lose them.
fn is_written_now(name: &str, section: &KeptSection, is_reading: bool) -> bool {
    section.is_due() && !(is_reading && name == ARRANGEMENTS)
}

/// Returns how `window` is, with the place where it really is while it has one of its own; `None` while it is minimized.
fn seen_bounds(window: &Window) -> Option<WindowBounds> {
    match window.window_bounds() {
        WindowBounds::Windowed(_) => own_place(window).map(WindowBounds::Windowed),
        other @ (WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_)) => Some(other),
    }
}

/// Returns what is kept of the main window at `place`, whose monitor need not be known when `can_choose_places`.
fn main_window_section(place: &MainWindowPlace, can_choose_places: bool) -> Value {
    to_section(&StoredMainWindow::new(place, can_choose_places))
}

/// Returns whether the places of the tool windows of `docking` are kept without a monitor: when a program `can_choose_places`, or when floating ones are inside
/// the main window, which no desktop has a say in (DOCK-070).
fn keeps_places(docking: &DockingService, can_choose_places: bool) -> bool {
    can_choose_places || docking.floating_host() == FloatingHost::MainWindow
}

/// Returns what is kept of the usual arrangement of `docking`. A place without a monitor is only kept as [`keeps_places`] says.
fn tool_windows_section(docking: &Entity<DockingService>, can_choose_places: bool, app: &App) -> Value {
    let service = docking.read(app);
    let stored = StoredToolWindows::of(service.usual_layout(), keeps_places(service, can_choose_places));
    to_section(&stored)
}

/// Returns what is kept of `arrangements`, each with its name. A place without a monitor is only kept when `is_place_kept`.
fn arrangements_section<'name>(arrangements: impl Iterator<Item = (&'name str, &'name DockLayout)>, is_place_kept: bool) -> Value {
    let sections = arrangements.map(|(name, layout)| (name.to_owned(), to_section(&StoredToolWindows::of(layout, is_place_kept))));
    Value::Object(sections.collect())
}

/// Returns what is kept of the toolbars.
fn toolbars_section(app: &App) -> Value {
    to_section(&StoredToolbars { hidden: ShownToolbars::hidden(app) })
}

/// Returns `stored` as a section of the file.
fn to_section(stored: &impl Serialize) -> Value {
    serde_json::to_value(stored).unwrap_or_else(|error| {
        tracing::error!(%error, "the window layout cannot be written as JSON");
        Value::Null
    })
}

/// Reads `file` and sends what it holds to `read`, then writes what each of `orders` says until no more can come. Of several failures in a row only the first
/// one is logged as a warning (DOCK-052).
async fn serve_file(file: WindowLayoutFile, read: oneshot::Sender<StoredLayout>, orders: Receiver<WriteOrder>) {
    let stored = read_layout(&file);
    let mut is_failing = stored.is_none();
    if read.send(stored.unwrap_or_default()).is_err() {
        tracing::debug!("nobody waits for the window layout any more");
    }
    while let Ok(WriteOrder { sections, finished }) = orders.recv().await {
        let written = file.write(&sections);
        match &written {
            Err(error) if is_failing => tracing::debug!(%error, "the window layout was not written again"),
            Err(error) => tracing::warn!(%error, "the window layout was not written"),
            Ok(()) => {}
        }
        is_failing = written.is_err();
        if finished.send(written.is_ok()).is_err() {
            tracing::debug!("nobody waits for the window layout to be written any more");
        }
    }
}

/// Returns what `file` holds. A file that holds something impossible gets another name, as a damaged one does. The result is `None` when the file can be
/// neither used nor replaced.
fn read_layout(file: &WindowLayoutFile) -> Option<StoredLayout> {
    let sections = match file.read() {
        Ok(sections) => sections,
        Err(error) => {
            tracing::warn!(%error, "the window layout is the default one");
            return matches!(error, WindowLayoutFileError::Broken { .. }).then(StoredLayout::default);
        }
    };
    let reason = match StoredLayout::read(&sections) {
        Ok(stored) => return Some(stored),
        Err(reason) => reason,
    };
    match file.set_aside(&sections) {
        Ok(kept_as) => {
            tracing::warn!(reason, ?kept_as, "the window layout is the default one, because the kept one cannot be");
            Some(StoredLayout::default())
        }
        Err(error) => {
            tracing::warn!(reason, %error, "the window layout is the default one, because the kept one cannot be");
            None
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/window_layout_store.rs"]
mod tests;
