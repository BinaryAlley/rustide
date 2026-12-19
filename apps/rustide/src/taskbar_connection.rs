//! The way from what features show on the taskbar button to the operating system.

use std::{io, rc::Rc};

use async_channel::{Receiver, Sender};
use gpui::{AnyWindowHandle, App, AppContext as _, Task};
use rustide_platform::NativeWindow;
use rustide_user_interface::{TaskbarButton, TaskbarProgress};

/// Shows on the button of `main_window` in the taskbar what features ask for ([`TaskbarButton`]), and again whenever the system has made the button anew
/// (MAINWIN-049). Where the system has no such button, nothing is shown.
pub(crate) fn connect_taskbar_button(main_window: AnyWindowHandle, app: &mut App) {
    let Ok(Some(native)) = main_window.update(app, |_, window, _| NativeWindow::of(window)) else { return };
    connect(app, move |progress| native.show_taskbar_progress(progress), move |created| native.on_taskbar_button_created(created));
}

/// Lets `show` show what features ask for, and again each time the system calls what `listen` hands it. `listen` returns what keeps the system calling.
fn connect<T: 'static>(
    app: &mut App,
    show: impl Fn(Option<TaskbarProgress>) -> io::Result<()> + Send + 'static,
    listen: impl FnOnce(Box<dyn Fn()>) -> io::Result<T>,
) {
    show_in_background(app, show);
    let (created, signals) = async_channel::bounded(1);
    let watch = listen(Box::new(move || {
        if created.try_send(()).is_err() {
            tracing::trace!("a signal that waits already stands for this one too");
        }
    }));
    match watch {
        Ok(kept) => show_again_after(app, signals, kept),
        Err(error) => tracing::debug!(%error, "a taskbar that starts anew does not show the progress again"),
    }
}

/// Lets `show` show what features ask for, away from the thread of the user interface: another program draws the taskbar, and nothing that the user waits for
/// may wait for that. What was asked for while `show` was busy is left out, except for the last.
fn show_in_background(app: &mut App, show: impl Fn(Option<TaskbarProgress>) -> io::Result<()> + Send + 'static) {
    let (wanted, to_show) = async_channel::unbounded();
    let showing = app.background_spawn(async move {
        while let Ok(mut progress) = to_show.recv().await {
            while let Ok(newer) = to_show.try_recv() {
                progress = newer;
            }
            if let Err(error) = show(progress) {
                tracing::debug!(%error, "the taskbar does not show the progress");
            }
        }
    });
    let display = BackgroundDisplay { _showing: showing, wanted };
    TaskbarButton::connect(app, Rc::new(move |progress| display.ask(progress)));
}

/// What shows progress in the background.
///
/// The order of the fields matters when the application ends: the task has to go first. A sender that goes while the task waits for it wakes the task, and
/// gpui, which may have no thread to run it on any more, drops it there and then, while the channel is locked. That would wait for itself for ever.
struct BackgroundDisplay {
    /// Shows what is wanted, until it is dropped.
    _showing: Task<()>,
    /// Takes what is wanted.
    wanted: Sender<Option<TaskbarProgress>>,
}

impl BackgroundDisplay {
    /// Asks for `progress` to be shown, without waiting for it.
    ///
    /// # Errors
    ///
    /// Returns an error when nothing shows it any more.
    fn ask(&self, progress: Option<TaskbarProgress>) -> io::Result<()> {
        self.wanted.try_send(progress).map_err(io::Error::other)
    }
}

/// Shows again what the button shows after each of `signals`, and keeps `watch`, which sends them, until there can be no more.
fn show_again_after<T: 'static>(app: &App, signals: Receiver<()>, watch: T) {
    let showing = app.spawn(async move |task_app| {
        let _kept = watch;
        while signals.recv().await.is_ok() {
            task_app.update(TaskbarButton::show_again);
        }
    });
    showing.detach();
}

#[cfg(test)]
#[path = "../tests/unit/taskbar_connection.rs"]
mod tests;
