//! [`HeldRepeat`]: doing something again and again while a mouse button is held.

use std::time::Duration;

use gpui::{Context, Task};

/// How long a button is held before what the press did is done again (EDITOR-138).
const PAUSE: Duration = Duration::from_millis(400);

/// How long it takes from one repetition to the next (EDITOR-138).
const INTERVAL: Duration = Duration::from_millis(50);

/// The timer that repeats what a press did while the button is held, such as the step of the arrow of a scroll bar. A view keeps one and starts it with the
/// press.
#[derive(Debug, Default)]
pub struct HeldRepeat {
    /// The timer, from the last press on.
    task: Option<Task<()>>,
}

impl HeldRepeat {
    /// Calls `repeat` with the view after a pause and then again and again, until it returns `false`, which it does when the button is not held any more. What
    /// was started before ends.
    pub fn start<V: 'static>(&mut self, repeat: impl Fn(&mut V, &mut Context<'_, V>) -> bool + 'static, context: &mut Context<'_, V>) {
        let executor = context.background_executor().clone();
        self.task = Some(context.spawn(async move |view, task_context| {
            executor.timer(PAUSE).await;
            while view.update(task_context, &repeat).unwrap_or(false) {
                executor.timer(INTERVAL).await;
            }
        }));
    }
}

#[cfg(test)]
#[path = "../tests/unit/held_repeat.rs"]
mod tests;
