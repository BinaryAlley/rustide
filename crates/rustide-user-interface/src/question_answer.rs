//! The [`QuestionAnswer`] type.

use rustide_commands::AgentPermission;

/// An answer that a kind of question can have (QUESTION-050). What its button says is up to each question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestionAnswer {
    /// The identifier, which no other answer of the kind has, such as `dont-save`. The feature gets it when the answer is given.
    pub id: &'static str,
    /// What an agent needs to give it: the permission of everything dangerous that follows from it (QUESTION-062).
    pub permissions: &'static [&'static AgentPermission],
    /// Whether it is the default, which has the focus when the dialog opens. It never loses anything (QUESTION-020).
    pub is_default: bool,
    /// Whether it is the way out, which Esc and the dialog's close button give. It changes nothing and loses nothing (QUESTION-021).
    pub is_way_out: bool,
}
