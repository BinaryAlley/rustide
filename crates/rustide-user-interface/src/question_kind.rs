//! The [`QuestionKind`] type.

use crate::{DELETE_FILES, DISCARD_UNSAVED_WORK, QuestionAnswer, QuestionError};

/// The fewest answers of a kind, and of a question.
pub(crate) const FEWEST_ANSWERS: usize = 2;

/// A kind of question that a feature asks, which it registers at start-up (QUESTION-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestionKind {
    /// The identifier, which no other kind has: the feature's name and the question's, such as `documents.save-changes`.
    pub id: &'static str,
    /// What the question decides, in a sentence.
    pub description: &'static str,
    /// The answers, in the order their buttons stand from left to right. The way out is the last one.
    pub answers: &'static [QuestionAnswer],
    /// Why only the user may answer, in a sentence that agents read; `None` when agents may answer too (QUESTION-066).
    pub user_only: Option<&'static str>,
}

impl QuestionKind {
    /// Checks that the kind can be asked safely: there is exactly one default, which loses nothing, and exactly one way out, which stands last and needs no
    /// permission.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with the answers.
    pub(crate) fn check_answers(&self) -> Result<(), QuestionError> {
        let kind = self.id;
        if self.answers.len() < FEWEST_ANSWERS {
            return Err(QuestionError::AnswerCount { kind, count: self.answers.len() });
        }
        for (index, answer) in self.answers.iter().enumerate() {
            if self.answers.iter().take(index).any(|earlier| earlier.id == answer.id) {
                return Err(QuestionError::DuplicateAnswer { kind, answer: answer.id });
            }
        }
        let default_count = self.answers.iter().filter(|answer| answer.is_default).count();
        if default_count != 1 {
            return Err(QuestionError::NotOneDefault { kind, count: default_count });
        }
        let way_out_count = self.answers.iter().filter(|answer| answer.is_way_out).count();
        if way_out_count != 1 {
            return Err(QuestionError::NotOneWayOut { kind, count: way_out_count });
        }
        if !self.answers.last().is_some_and(|answer| answer.is_way_out) {
            return Err(QuestionError::WayOutNotLast { kind });
        }
        let permissions_of = |is_wanted: fn(&QuestionAnswer) -> bool| self.answers.iter().filter(move |answer| is_wanted(answer)).flat_map(|it| it.permissions);
        if let Some(permission) = permissions_of(|answer| answer.is_default).find(|permission| [DISCARD_UNSAVED_WORK, DELETE_FILES].contains(permission)) {
            return Err(QuestionError::UnsafeDefault { kind, permission: permission.name });
        }
        if let Some(permission) = permissions_of(|answer| answer.is_way_out).next() {
            return Err(QuestionError::WayOutNeedsPermission { kind, permission: permission.name });
        }
        Ok(())
    }
}
