//! Freeing large values off the UI thread.

use std::fmt;

use gpui::{App, AppContext as _, BackgroundExecutor};

/// Drops `value` off the UI thread, because freeing something as large as a solution's tree takes long. It waits until the
/// observers that are notified in the current update have let go of what they share with it.
///
/// `rustide-workspace` has one of its own for what a session lets go of, because it knows neither updates nor executors.
pub fn drop_in_background<T: Send + 'static>(value: T, app: &mut App) {
    app.defer(move |deferred_app| deferred_app.background_spawn(async move { drop(value) }).detach());
}

/// A large value on its way from a background task to the UI thread, which is dropped off the UI thread if nobody takes it. A task that is stopped on the UI
/// thread drops what it has not read yet there.
pub struct BackgroundDrop<T: Send + 'static> {
    /// The value, until it is taken.
    value: Option<T>,
    /// What drops it.
    executor: BackgroundExecutor,
}

impl<T: Send + 'static> BackgroundDrop<T> {
    /// Creates the holder of `value`, which `executor` drops.
    pub const fn new(value: T, executor: BackgroundExecutor) -> Self {
        Self { value: Some(value), executor }
    }

    /// Takes the value out, or returns `None` when it was taken before.
    pub const fn take(&mut self) -> Option<T> {
        self.value.take()
    }
}

impl<T: Send + 'static> fmt::Debug for BackgroundDrop<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BackgroundDrop").field("is_taken", &self.value.is_none()).finish_non_exhaustive()
    }
}

impl<T: Send + 'static> Drop for BackgroundDrop<T> {
    fn drop(&mut self) {
        if let Some(value) = self.take() {
            self.executor.spawn(async move { drop(value) }).detach();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/background_drop.rs"]
mod tests;
