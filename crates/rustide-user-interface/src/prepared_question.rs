//! The [`PreparedQuestion`] type.

use std::{fmt, rc::Rc};

use gpui::App;
use rustide_commands::ReadingNeeds;

use crate::{
    Question, QuestionLook, TextByReader, VersionComparison,
    question_service::{AnswerCheck, Answered},
};

/// A question that Rustide asks by itself, as a feature hands it over when it is about to open ([`crate::QuestionService::ask_when_quiet`]).
pub struct PreparedQuestion {
    /// The question.
    pub(crate) question: Question,
    /// What the feature does with the answer.
    pub(crate) answered: Answered,
    /// What the feature says about an answer before the question closes, if it checks answers.
    pub(crate) check: Option<AnswerCheck>,
    /// The two versions of a file that it is about.
    pub(crate) comparison: Option<VersionComparison>,
    /// What an agent needs to read the text of the question.
    pub(crate) text_needs: ReadingNeeds,
    /// The text of the question as each reader is told it, when that is not the same for everybody.
    pub(crate) text_by_reader: Option<TextByReader>,
    /// How its dialog looks, when it is not one of the usual ones.
    pub(crate) look: Option<QuestionLook>,
}

impl PreparedQuestion {
    /// Creates one that asks `question`; `answered` gets the identifier of the answer, as with [`crate::QuestionService::ask`].
    pub fn new(question: Question, answered: impl FnOnce(&'static str, &mut App) + 'static) -> Self {
        Self { question, answered: Box::new(answered), check: None, comparison: None, text_needs: ReadingNeeds::default(), text_by_reader: None, look: None }
    }

    /// Returns the text of the question, as a person reads it.
    pub fn text(&self) -> &str {
        &self.question.text
    }

    /// Returns it with `check` as what the feature says about an answer before the question closes, as with [`crate::QuestionService::ask_with_check`].
    #[must_use]
    pub fn with_check(self, check: impl Fn(&'static str, &mut App) -> Result<(), String> + 'static) -> Self {
        Self { check: Some(Rc::new(check)), ..self }
    }

    /// Returns it with `needs` as what an agent needs to read the text of the question, for a text that repeats something which is kept from agents. An agent
    /// without them reads that instead, and all the rest of the question.
    #[must_use]
    pub fn with_text_needs(self, needs: ReadingNeeds) -> Self {
        Self { text_needs: needs, ..self }
    }

    /// Returns it with `text`, which holds the text of the question for a person, as what the state tells each reader in its place, for a text that names
    /// files. Whoever reads another text than a person gets no note either, since that can name them too.
    #[must_use]
    pub fn with_text_by_reader(self, text: TextByReader) -> Self {
        Self { text_by_reader: Some(text), ..self }
    }

    /// Returns it with `comparison` in place of the list of items, for a question about two versions of one file (QUESTION-010).
    #[must_use]
    pub fn with_comparison(self, comparison: VersionComparison) -> Self {
        Self { comparison: Some(comparison), ..self }
    }

    /// Returns it with `look` in place of the usual one, for a dialog with a size of its own, a check box or a button that copies the list (QUESTION-072).
    #[must_use]
    pub fn with_look(self, look: QuestionLook) -> Self {
        Self { look: Some(look), ..self }
    }
}

impl fmt::Debug for PreparedQuestion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PreparedQuestion").field("question", &self.question).field("comparison", &self.comparison).finish_non_exhaustive()
    }
}
