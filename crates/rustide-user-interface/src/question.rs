//! The [`Question`] type.

use gpui::SharedString;
use rustide_commands::CommandOrigin;

use crate::QuestionItem;

/// A question that a feature asks the user (QUESTION-051), of a kind it has registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The identifier of the kind.
    pub kind: &'static str,
    /// Who caused it: what [`crate::CommandDispatcher::origin`] returned when the feature's command started.
    pub origin: CommandOrigin,
    /// The title, which names the action without a question mark, such as "Delete Files" (QUESTION-011).
    pub title: SharedString,
    /// The question: one to three sentences that say what will happen, how many things are affected and whether it can be undone (QUESTION-012). Line breaks
    /// stay.
    pub text: SharedString,
    /// Everything that is affected, however much it is (QUESTION-013); empty when the text says it all, which leaves the list out.
    pub items: Vec<QuestionItem>,
    /// One or two sentences below the list, such as what happens to open documents. Line breaks stay.
    pub note: Option<SharedString>,
    /// What the button of each answer says, by the answer's identifier, in any order. It names the action, such as "Delete Branch and 3 Commits"
    /// (QUESTION-014). An answer without a label is left out; the default and the way out never are, and there are at most four.
    pub labels: Vec<(&'static str, SharedString)>,
}
