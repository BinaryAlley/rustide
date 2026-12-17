//! [`CaretBlink`]: the blinking of a text caret, shared by every view that shows one.

use gpui::{Context, Task};
use rustide_platform::caret_blink_interval;

/// Whether a view's caret is in its shown phase, and the timer that switches it at the operating system's blink rate
/// (EDITOR-093). A view keeps one, calls [`Self::restart`] whenever the caret moves or the text changes, so the caret
/// shows at once, and [`Self::follow_focus`] each time it renders, so the caret blinks only while the view has the
/// focus.
#[derive(Debug, Default)]
pub struct CaretBlink {
    /// Whether the caret is in its shown phase.
    is_hidden: bool,
    /// The timer that switches the phase, while the caret blinks.
    task: Option<Task<()>>,
}

impl CaretBlink {
    /// Returns whether the caret is in its shown phase.
    pub const fn is_visible(&self) -> bool {
        !self.is_hidden
    }

    /// Shows the caret and blinks it from now on, unless the user turned blinking off. `blink_of` finds this blink in
    /// the view.
    pub fn restart<V: 'static>(&mut self, blink_of: fn(&mut V) -> &mut Self, context: &mut Context<'_, V>) {
        self.is_hidden = false;
        let Some(interval) = caret_blink_interval() else {
            self.task = None;
            return;
        };
        let executor = context.background_executor().clone();
        self.task = Some(context.spawn(async move |view, task_context| {
            loop {
                executor.timer(interval).await;
                let switched = view.update(task_context, |this, update_context| {
                    let blink = blink_of(this);
                    blink.is_hidden = !blink.is_hidden;
                    update_context.notify();
                });
                if switched.is_err() {
                    break;
                }
            }
        }));
    }

    /// Blinks the caret while `is_focused` holds and stops the blinking, showing the caret, when it does not.
    pub fn follow_focus<V: 'static>(&mut self, is_focused: bool, blink_of: fn(&mut V) -> &mut Self, context: &mut Context<'_, V>) {
        match (is_focused, self.task.is_some()) {
            (true, false) => self.restart(blink_of, context),
            (false, true) => {
                self.task = None;
                self.is_hidden = false;
            }
            (true, true) | (false, false) => {}
        }
    }
}
