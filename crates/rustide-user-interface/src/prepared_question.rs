//! The [`PreparedQuestion`] type.

use std::fmt;

use gpui::App;

use crate::{Question, question_service::Answered};

/// A question that Rustide asks by itself, as a feature hands it over when it is about to open ([`crate::QuestionService::ask_when_quiet`]).
pub struct PreparedQuestion {
    /// The question.
    pub(crate) question: Question,
    /// What the feature does with the answer.
    pub(crate) answered: Answered,
}

impl PreparedQuestion {
    /// Creates one that asks `question`; `answered` gets the identifier of the answer, as with [`crate::QuestionService::ask`].
    pub fn new(question: Question, answered: impl FnOnce(&'static str, &mut App) + 'static) -> Self {
        Self { question, answered: Box::new(answered) }
    }
}

impl fmt::Debug for PreparedQuestion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PreparedQuestion").field("question", &self.question).finish_non_exhaustive()
    }
}
