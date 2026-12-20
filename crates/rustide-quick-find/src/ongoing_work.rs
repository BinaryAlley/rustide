//! The [`OngoingWork`] type.

use std::time::Duration;

use gpui::{Context, EventEmitter, Task};

use crate::{document_search::DocumentSearch, search_step::SearchStep};

/// How long something has to run before the box says that it does. Most searches end earlier, and a line that comes and goes at once would only flicker.
const MOMENT: Duration = Duration::from_millis(200);

/// Something that was started in the box and goes on: a search, a step or a replacement, in the document or in files (QUICKFIND-050).
#[derive(Debug)]
pub(crate) struct OngoingWork {
    /// Whether it has gone on for longer than a moment.
    takes_long: bool,
    /// Waits for that moment to pass.
    _delay: Task<()>,
}

/// The user works with the box of a text now: it got the focus, or a command was about it (QUICKFIND-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoxUsed;

impl EventEmitter<BoxUsed> for DocumentSearch {}

impl DocumentSearch {
    /// Returns whether something that was started in the open box goes on for longer than a moment.
    pub(crate) fn takes_long(&self) -> bool {
        self.open.is_some() && self.work.as_ref().is_some_and(|work| work.takes_long)
    }

    /// Takes note of whether Find in Files does something for the box.
    pub(crate) fn set_in_files(&mut self, is_in_files: bool, context: &mut Context<'_, Self>) {
        self.is_in_files = is_in_files;
        self.follow_work(context);
    }

    /// Takes note of whether something goes on, after that can have changed. What follows something else without a break counts as the same work, so that the
    /// line does not stop in between.
    pub(crate) fn follow_work(&mut self, context: &mut Context<'_, Self>) {
        if !self.is_at_work() {
            if self.work.take().is_some() {
                context.notify();
            }
        } else if self.work.is_none() {
            let delay = context.background_executor().timer(MOMENT);
            let waiting = context.spawn(async move |search, task_context| {
                delay.await;
                let marked = search.update(task_context, |this, update_context| {
                    if let Some(work) = &mut this.work {
                        work.takes_long = true;
                        update_context.notify();
                    }
                });
                if marked.is_err() {
                    tracing::debug!("a search was gone before it took long");
                }
            });
            self.work = Some(OngoingWork { takes_long: false, _delay: waiting });
        }
    }

    /// Returns whether something goes on that was started in the box. What an agent has asked for was not.
    fn is_at_work(&self) -> bool {
        self.is_in_files || self.steps.iter().any(SearchStep::is_of_the_user) || self.is_box_searched()
    }

    /// Returns whether the text is searched for what the box looks for, or will be as soon as the search before has stopped.
    fn is_box_searched(&self) -> bool {
        let Some((running, open)) = self.running.as_ref().zip(self.open.as_ref()) else { return false };
        (open.pattern.is_ok() && !open.was_searched()) || (!running.is_replacement && self.is_in_box(&running.query, running.area))
    }
}
