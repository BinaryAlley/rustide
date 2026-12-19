//! The [`ExitWork`] type: the extension point for what must not be cut off when Rustide ends (specs/shell/exiting.md).

use std::{fmt, rc::Rc, time::Duration};

use gpui::{App, Task};

/// Begins to finish what a feature has under way. The task ends when that is done, or with the reason why it could not be.
pub type ExitFinisher = Rc<dyn Fn(&mut App) -> Task<Result<(), String>>>;

/// What a feature has to finish before Rustide ends, such as changing a Git repository, ending a program or writing a file. The feature registers it once with
/// [`crate::register_exit_work`], in its registration function.
///
/// # What a feature gives
///
/// - Its name, for the log.
/// - The longest time it may take: ten seconds at most, so that Rustide always ends (EXITING-011).
/// - What it does to finish, as a function that returns at once. The task that it returns ends when everything is finished, or with the reason why that could
///   not be. When there is nothing to finish, it returns a task that is ready, and Rustide ends without a pause (EXITING-004).
///
/// # What a feature may rely on
///
/// - It is asked at most once, however Rustide is exited. Every feature is asked at the same moment, and one that takes long takes no time from another.
/// - When it is asked, nothing that the user or an agent wants is started any more: every command fails. The open question has got its way out, or gets it
///   right after when the operating system ends Rustide. The windows are still there, but close next, so the task has to hold every entity that it needs. What
///   the function itself holds stays until the end.
/// - Work that the task starts and waits for belongs to it. Work that it only starts does not.
/// - What is over its limit is not stopped. It goes on until the process ends, which may be at once.
///
/// # What a feature must do
///
/// - Not expect a window, and not ask anything: nobody is left to answer.
/// - Tell its own programs to end, and end by force within its limit what does not.
/// - Do what matters most in the function itself or on the background executor. When the operating system ends Rustide, because the user signs out or shuts
///   down, the user interface thread runs no tasks any more, and there is only a fraction of a second (EXITING-014). A feature that has started programs also
///   ends them in gpui's `on_app_quit`, because nothing may stay behind.
///
/// A failure or a feature over its limit is logged and keeps neither the others from finishing nor Rustide from ending (EXITING-012).
///
/// # Examples
///
/// ```
/// use std::{rc::Rc, time::Duration};
///
/// use gpui::{App, AppContext as _};
/// use rustide_user_interface::{
///     ExitProgress, ExitWork, RegistrationError, exit_progress, exit_rustide, register_exit_work,
/// };
///
/// /// Registers the notes feature.
/// pub fn register_notes(app: &mut App) -> Result<(), RegistrationError> {
///     let finish = Rc::new(|finish_app: &mut App| {
///         // Here the notes would be written to their file.
///         finish_app.background_spawn(async { Ok(()) })
///     });
///     register_exit_work(app, ExitWork { name: "Notes", limit: Duration::from_secs(2), finish })
/// }
///
/// let context = gpui::TestAppContext::single();
/// assert_eq!(context.update(register_notes), Ok(()));
/// context.update(exit_rustide);
/// context.run_until_parked();
/// assert_eq!(context.read(exit_progress), ExitProgress::Ended);
/// ```
#[derive(Clone)]
pub struct ExitWork {
    /// The name of the feature, which no other one has.
    pub name: &'static str,
    /// The longest time that Rustide waits for it.
    pub limit: Duration,
    /// Begins to finish.
    pub finish: ExitFinisher,
}

impl fmt::Debug for ExitWork {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ExitWork").field("name", &self.name).field("limit", &self.limit).finish_non_exhaustive()
    }
}
