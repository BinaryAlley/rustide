//! The [`AwaitedAnswer`] type.

use std::convert::Infallible;

use async_channel::{Receiver, Sender};
use gpui::App;
use rustide_commands::CommandOrigin;

use crate::{CommandDispatcher, Question, QuestionError, QuestionService};

/// The answer to a question of [`QuestionService`] that a task waits for. When the task no longer does, because it is dropped or takes another way, the
/// question is withdrawn, so that nobody answers for nothing.
#[derive(Debug)]
pub struct AwaitedAnswer {
    /// Gets the answer, with whoever counts as giving it.
    answers: Receiver<(&'static str, CommandOrigin)>,
    /// Closes when nobody waits any more.
    _waiting: Sender<Infallible>,
}

impl AwaitedAnswer {
    /// Asks `question` on behalf of whoever it says has caused it, as [`QuestionService::ask_with_check`] does with `check`.
    ///
    /// # Errors
    ///
    /// Returns why the question is not asked.
    pub fn ask(app: &mut App, question: Question, check: impl Fn(&'static str, &mut App) -> Result<(), String> + 'static) -> Result<Self, QuestionError> {
        let (sender, answers) = async_channel::bounded(1);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if sender.try_send((answer, CommandDispatcher::origin(answer_app))).is_err() {
                tracing::debug!("a question was answered after nobody waited for it any more");
            }
        };
        let origin = question.origin;
        let id = CommandDispatcher::run_for(app, origin, |origin_app| QuestionService::ask_with_check(origin_app, question, check, answered))?;
        let (waiting, gone) = async_channel::bounded::<Infallible>(1);
        app.spawn(async move |task_app| {
            if gone.recv().await.is_err() {
                task_app.update(|withdraw_app| QuestionService::withdraw(withdraw_app, id));
            }
        })
        .detach();
        Ok(Self { answers, _waiting: waiting })
    }

    /// Waits until the question is closed, and returns the answer with whoever counts as giving it, on whose behalf things go on. The way out is what a
    /// question that was withdrawn has. `None` means that nobody will answer any more.
    pub async fn given(self) -> Option<(&'static str, CommandOrigin)> {
        self.answers.recv().await.ok()
    }
}

#[cfg(test)]
#[path = "../tests/unit/awaited_answer.rs"]
mod tests;
