//! The one way out of Rustide (specs/shell/exiting.md).

use std::{future, time::Duration};

use gpui::{App, FutureExt as _, Global, Subscription, Task};

use crate::{ExitProgress, ExitWork, QuestionService, RegistrationError};

/// The longest time that a feature may take to finish (EXITING-011).
const LONGEST_LIMIT: Duration = Duration::from_secs(10);

/// What every command says once Rustide is exiting (EXITING-003).
pub(crate) const EXITING_MESSAGE: &str = "Rustide is exiting.";

/// What has to be finished before Rustide ends, and how far that is.
#[derive(Debug, Default)]
struct Exiting {
    /// What features have registered, in that order.
    works: Vec<ExitWork>,
    /// How far Rustide is.
    progress: ExitProgress,
    /// Whether nobody was asked about unsaved changes, because there was nobody to ask (EXITING-014, EXITING-021).
    is_unasked: bool,
    /// Lets features finish when the operating system ends Rustide.
    system_subscription: Option<Subscription>,
}

impl Global for Exiting {}

/// A feature that has begun to finish.
struct BegunWork {
    /// Its name.
    name: &'static str,
    /// The longest time it may take.
    limit: Duration,
    /// Ends when it has finished.
    finishing: Task<Result<(), String>>,
}

/// Registers `work`, which [`exit_rustide`] then waits for; [`ExitWork`] says what that means for the feature. What is registered while Rustide is exiting
/// already is not asked any more.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateExitWork`] when something with this name is registered, and [`RegistrationError::ExitLimitTooLong`] when it wants more
/// than ten seconds.
pub fn register_exit_work(app: &mut App, work: ExitWork) -> Result<(), RegistrationError> {
    let ExitWork { name, limit, .. } = work;
    if limit > LONGEST_LIMIT {
        return Err(RegistrationError::ExitLimitTooLong { name, limit });
    }
    watch_system_exit(app);
    let works = &mut app.default_global::<Exiting>().works;
    if works.iter().any(|registered| registered.name == name) {
        return Err(RegistrationError::DuplicateExitWork { name });
    }
    works.push(work);
    Ok(())
}

/// Returns the name and the limit of everything that features have registered, in that order.
pub fn exit_works(app: &App) -> Vec<(&'static str, Duration)> {
    app.try_global::<Exiting>().map_or_default(|exiting| exiting.works.iter().map(|work| (work.name, work.limit)).collect())
}

/// Returns how far Rustide is on its way out.
pub fn exit_progress(app: &App) -> ExitProgress {
    app.try_global::<Exiting>().map_or_default(|exiting| exiting.progress)
}

/// Returns whether Rustide ends without anybody having been asked about unsaved changes: the operating system ends it, or a session without a window is over.
/// The copies of what is unsaved stay then (RECOVER-006).
pub(crate) fn is_unasked(app: &App) -> bool {
    app.try_global::<Exiting>().is_some_and(|exiting| exiting.is_unasked)
}

/// Exits Rustide as [`exit_rustide`] does, but says that nobody could be asked about what is unsaved, as when a session without a window is over
/// (EXITING-021). When Rustide is exiting already, this changes nothing.
pub fn exit_rustide_unasked(app: &mut App) {
    if exit_progress(app) == ExitProgress::Running {
        app.default_global::<Exiting>().is_unasked = true;
        exit_rustide(app);
    }
}

/// Exits Rustide, whatever is unsaved. This is the one way out: File > Exit, closing the main window, the answers to the question about unsaved changes, the
/// end of a session without a window and a start that failed all end here (EXITING-001). Nothing else may quit gpui.
///
/// It returns at once. After it, the open question gets its way out, all features begin to finish what they have registered with [`register_exit_work`], every
/// window closes, and the process ends when the last feature is done or over its limit. From now on commands do nothing. Exiting again changes nothing
/// (EXITING-003).
pub fn exit_rustide(app: &mut App) {
    if exit_progress(app) != ExitProgress::Running {
        return;
    }
    start_exiting(app);
    // Whoever exits may be changing an entity that a feature needs. This comes before the windows close, because some services live only as long as these.
    app.defer(|later_app| {
        let begun = begin_works(later_app);
        end_after(begun, later_app);
    });
    // The window that the user closed is still handling that, and gpui closes it itself.
    app.spawn(async |task_app| task_app.update(close_windows)).detach();
}

/// Makes sure that features finish, as far as there is time, when the operating system ends Rustide (EXITING-014). gpui says so just before it ends, also after
/// [`exit_rustide`], and then runs no more tasks on this thread.
pub(crate) fn watch_system_exit(app: &mut App) {
    if app.default_global::<Exiting>().system_subscription.is_some() {
        return;
    }
    let subscription = app.on_app_quit(|quit_app| {
        let progress = exit_progress(quit_app);
        let begun = if progress == ExitProgress::Running {
            quit_app.default_global::<Exiting>().is_unasked = true;
            start_exiting(quit_app);
            begin_works(quit_app)
        } else {
            Vec::new()
        };
        async move {
            for work in begun {
                if let Err(reason) = work.finishing.await {
                    log_failure(work.name, &reason);
                }
            }
            if progress == ExitProgress::Finishing {
                // The end of what has begun would be noticed on this thread. What goes on elsewhere gets all the time that gpui gives.
                future::pending::<()>().await;
            }
        }
    });
    app.default_global::<Exiting>().system_subscription = Some(subscription);
}

/// Lets nothing new begin, and gives the open question its way out.
fn start_exiting(app: &mut App) {
    app.default_global::<Exiting>().progress = ExitProgress::Finishing;
    QuestionService::withdraw_open(app);
}

/// Asks every feature to finish.
fn begin_works(app: &mut App) -> Vec<BegunWork> {
    let works = app.default_global::<Exiting>().works.clone();
    works.into_iter().map(|work| BegunWork { name: work.name, limit: work.limit, finishing: (work.finish)(app) }).collect()
}

/// Ends the process once everything in `begun` is done or over its limit.
fn end_after(begun: Vec<BegunWork>, app: &App) {
    let waits: Vec<Task<()>> = begun.into_iter().map(|work| wait_for(work, app)).collect();
    app.spawn(async move |task_app| {
        for wait in waits {
            wait.await;
        }
        task_app.update(|ended_app| {
            ended_app.default_global::<Exiting>().progress = ExitProgress::Ended;
            ended_app.quit();
        });
    })
    .detach();
}

/// Waits until `work` is done or over its limit, and logs what did not go well. What is over its limit goes on.
fn wait_for(work: BegunWork, app: &App) -> Task<()> {
    let BegunWork { name, limit, mut finishing } = work;
    let executor = app.background_executor().clone();
    app.spawn(async move |_| match (&mut finishing).with_timeout(limit, &executor).await {
        Ok(Ok(())) => {}
        Ok(Err(reason)) => log_failure(name, &reason),
        Err(_) => {
            finishing.detach();
            tracing::warn!(feature = name, ?limit, "Rustide ends before a feature has finished");
        }
    })
}

/// Logs that the feature `name` could not finish because of `reason`.
fn log_failure(name: &str, reason: &str) {
    tracing::warn!(feature = name, reason, "a feature could not finish before Rustide ends");
}

/// Closes every window.
fn close_windows(app: &mut App) {
    for window in app.windows() {
        if window.update(app, |_, closing_window, _| closing_window.remove_window()).is_err() {
            tracing::debug!("a window was closed already");
        }
    }
}
