//! The [`TaskbarButton`] type.

use std::{fmt, io, rc::Rc};

use gpui::{App, Global};
use rustide_platform::TaskbarProgress;
use serde_json::{Value, json};

use crate::StateRegistry;

/// What shows progress on the main window's button, and returns the error of the system when that refuses.
type ShowProgress = Rc<dyn Fn(Option<TaskbarProgress>) -> io::Result<()>>;

/// The main window's button in the taskbar, where features show how far something is that takes a while, so that it is seen while the user works in another
/// program (MAINWIN-049).
///
/// When several things run, the button shows the one that began first. What it shows can be read as the state `shell.taskbar-button`, also where there is no
/// taskbar. A system that refuses is not reported to the user, so what matters has to show in the status bar too.
#[derive(Default)]
pub struct TaskbarButton {
    /// How far each thing is, with its identifier, in the order in which they began.
    running: Vec<(&'static str, TaskbarProgress)>,
    /// What the system was asked for last.
    asked: Option<TaskbarProgress>,
    /// The way to the system, once the main window is open.
    system: Option<ShowProgress>,
}

impl fmt::Debug for TaskbarButton {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TaskbarButton").field("running", &self.running).field("asked", &self.asked).finish_non_exhaustive()
    }
}

impl Global for TaskbarButton {}

impl TaskbarButton {
    /// Shows `progress` for the thing `id`, such as `"build"`, or nothing of it any more. Asking again for what shows already costs nothing.
    pub fn show(app: &mut App, id: &'static str, progress: Option<TaskbarProgress>) {
        let button = app.default_global::<Self>();
        let place = button.running.iter().position(|(running, _)| *running == id);
        match (place.and_then(|index| button.running.get_mut(index)), progress) {
            (Some((_, shown)), Some(changed)) => *shown = changed,
            (None, Some(begun)) => button.running.push((id, begun)),
            (_, None) => button.running.retain(|(running, _)| *running != id),
        }
        if button.shown() != button.asked {
            button.ask();
        }
    }

    /// Lets `system` show what the button shows from now on. The application calls this when the main window is open.
    pub fn connect(app: &mut App, system: ShowProgress) {
        app.default_global::<Self>().system = Some(system);
        Self::show_again(app);
    }

    /// Asks the system again for what the button shows, because the system has made the button anew. An empty one needs no words.
    pub fn show_again(app: &mut App) {
        let button = app.default_global::<Self>();
        if button.shown().is_some() {
            button.ask();
        }
    }

    /// Registers the state.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        StateRegistry::register(
            app,
            "shell.taskbar-button",
            "What the main window's button in the taskbar shows of something that runs: nothing, withoutShare while it is not known how far that is, or share with how much of a total is completed and whether something has failed. It says what was asked for, also where the system has no taskbar.",
            Rc::new(|reader_app| progress_state(reader_app.try_global::<Self>().and_then(Self::shown))),
        )
    }

    /// Returns what the button shows: the progress of what began first.
    fn shown(&self) -> Option<TaskbarProgress> {
        self.running.first().map(|(_, progress)| *progress)
    }

    /// Asks the system for what the button shows.
    fn ask(&mut self) {
        self.asked = self.shown();
        if let Some(system) = &self.system
            && let Err(error) = system(self.asked)
        {
            tracing::debug!(%error, "the taskbar button does not show the progress");
        }
    }
}

/// Returns `progress` as state.
fn progress_state(progress: Option<TaskbarProgress>) -> Value {
    match progress {
        None => json!({ "shows": "nothing" }),
        Some(TaskbarProgress::WithoutShare) => json!({ "shows": "withoutShare" }),
        Some(TaskbarProgress::Share { completed, total, has_failed }) => {
            json!({ "shows": "share", "completed": completed, "total": total, "hasFailed": has_failed })
        }
    }
}
