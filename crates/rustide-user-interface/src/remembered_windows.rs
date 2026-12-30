//! The [`RememberedWindows`] type.

use std::{mem, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Task, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_workspace::SolutionStateFolder;

use crate::{
    ExitWork, RegistrationError, RememberedPlace, RememberedWindow, SettingsRegistry, SolutionState, register_exit_work,
    remembered_window::{PlaceWriter, RegisteredWindow},
    window_memory::{WindowMemory, WritingOccasion},
};

/// How long a change waits before it is written, so that several are written together (SOLSTATE-024, SOLSTATE-045).
const WRITING_DELAY: Duration = Duration::from_secs(5);

/// How long Rustide waits for the files when it exits (EXITING-011).
const WRITING_PATIENCE: Duration = Duration::from_secs(2);

/// Remembers what the windows show with a solution, and puts it back with it (specs/shell/solution-folder-state.md, SOLSTATE-040 to SOLSTATE-047).
///
/// Only a Rustide with a window does that: the application calls [`Self::start`] once. A window takes part with [`register_remembered_window`].
#[derive(Debug)]
pub struct RememberedWindows {
    /// What reads and writes the files.
    memory: WindowMemory,
    /// How far it is with the open solution.
    phase: Phase,
    /// Writes the last changes after a while.
    writing: Option<Task<()>>,
}

/// How far the service is with the open solution.
#[derive(Debug)]
enum Phase {
    /// There is no solution, or nothing can be remembered about it.
    Closed,
    /// The places are about to be put back. What is remembered stays as it is until then. Dropping the task gives up.
    Returning {
        /// Reads the places.
        _task: Task<()>,
    },
    /// What the windows show is remembered in this folder.
    Remembering(SolutionStateFolder),
    /// What is remembered stays as it is, because an agent opened the solution (SOLSTATE-045).
    LeftAlone,
}

/// The windows that take part, and the service once it was started.
#[derive(Default)]
struct WindowRegistry {
    /// The windows, in the order in which they were registered.
    windows: Vec<RegisteredWindow>,
    /// The service.
    service: Option<Entity<RememberedWindows>>,
}

impl Global for WindowRegistry {}

impl RememberedWindows {
    /// Begins to remember what the windows show. When Rustide exits, it waits for the last write.
    pub fn start(app: &mut App) {
        let service = app.new(|context| Self { memory: WindowMemory::new(context), phase: Phase::Closed, writing: None });
        let finishing = service.clone();
        let finish = Rc::new(move |finish_app: &mut App| finishing.update(finish_app, Self::finish));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Places of windows", limit: WRITING_PATIENCE, finish }) {
            tracing::error!(%error, "Rustide does not wait for what the windows show to be remembered when it exits");
        }
        app.default_global::<WindowRegistry>().service = Some(service);
    }

    /// Takes in that the solution was read which [`SolutionState::folder`] belongs to now, and which `opener` has opened.
    pub(crate) fn solution_opened(app: &mut App, opener: CommandOrigin) {
        if let Some(service) = Self::main(app) {
            service.update(app, |this, context| this.begin_return(opener, context));
        }
    }

    /// Takes in that the open solution, if any, is closed, before any window shows something else.
    pub(crate) fn solution_closes(app: &mut App) {
        if let Some(service) = Self::main(app) {
            service.update(app, |this, context| this.write_last(context));
        }
    }

    /// Returns the service of `app`, if one was started.
    fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<WindowRegistry>()?.service.clone()
    }

    /// Returns the windows that take part.
    fn windows(app: &App) -> Vec<RegisteredWindow> {
        app.try_global::<WindowRegistry>().map_or_default(|registry| registry.windows.clone())
    }

    /// Returns what all windows show.
    fn places(app: &App) -> Vec<(&'static str, PlaceWriter)> {
        Self::windows(app).iter().map(|window| (window.name, window.place(app))).collect()
    }

    /// Begins to put back what the windows showed with the solution that was just read and that `opener` has opened. For an agent every window begins afresh.
    fn begin_return(&mut self, opener: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(folder) = SolutionState::folder(context) else { return };
        let is_for_agent = matches!(opener, CommandOrigin::Agent(_));
        let windows = if is_for_agent { Vec::new() } else { Self::windows(context) };
        let read = self.memory.read(folder.clone(), windows.iter().map(|window| (window.name, window.reader)).collect());
        // Until then the settings have their defaults.
        let settings = SettingsRegistry::loaded(context);
        let returning = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            settings.await;
            let mut places = read.await.unwrap_or_default();
            task_context.update(|app| {
                for window in Self::windows(app) {
                    let place = places.remove(window.name);
                    window.put_back(place, app);
                }
            });
            let next = if is_for_agent { Phase::LeftAlone } else { Phase::Remembering(folder) };
            let is_there = service.update(task_context, |this, return_context| {
                this.phase = next;
                // What the user changed until now is remembered too.
                this.write_soon(return_context);
            });
            if is_there.is_err() {
                tracing::debug!("the places of windows were put back after their service was gone");
            }
        });
        self.phase = Phase::Returning { _task: returning };
    }

    /// Writes what the windows show after a while, together with what changes until then.
    fn write_soon(&mut self, context: &Context<'_, Self>) {
        if self.writing.is_some() || !matches!(self.phase, Phase::Remembering(_)) {
            return;
        }
        self.writing = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            task_context.background_executor().timer(WRITING_DELAY).await;
            let written = service.update(task_context, |this, write_context| {
                this.writing = None;
                if let Phase::Remembering(folder) = &this.phase {
                    this.memory.write(folder.clone(), Self::places(write_context), WritingOccasion::Change);
                }
            });
            if written.is_err() {
                tracing::debug!("what the windows show was to be written after its service was gone");
            }
        }));
    }

    /// Remembers what the windows show with the solution for the last time, unless what they showed was not put back yet.
    fn write_last(&mut self, app: &App) {
        self.writing = None;
        if let Phase::Remembering(folder) = mem::replace(&mut self.phase, Phase::Closed) {
            self.memory.write(folder, Self::places(app), WritingOccasion::End);
        }
    }

    /// Writes what the windows show for the last time, and returns what ends when that is done.
    fn finish(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.write_last(context);
        let finished = self.memory.finish();
        context.background_spawn(async move { finished.await.map_err(|_| "what the windows show is not remembered any more".to_owned()) })
    }
}

/// Lets what `window` shows come back with a solution. A change of it is written some seconds after `shown`, the entity behind the window, has notified its
/// observers. [`RememberedWindow`] says what a window gives and may rely on.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateRememberedWindow`] when a window with this name takes part already.
pub fn register_remembered_window<Shown: 'static, Place: RememberedPlace>(
    app: &mut App,
    shown: &Entity<Shown>,
    window: RememberedWindow<Place>,
) -> Result<(), RegistrationError> {
    let registry = app.default_global::<WindowRegistry>();
    if registry.windows.iter().any(|registered| registered.name == window.name) {
        return Err(RegistrationError::DuplicateRememberedWindow { name: window.name });
    }
    registry.windows.push(RegisteredWindow::new(window));
    let changed = |_, changed_app: &mut App| {
        if let Some(service) = RememberedWindows::main(changed_app) {
            service.update(changed_app, |this, context| this.write_soon(context));
        }
    };
    app.observe(shown, changed).detach();
    Ok(())
}
