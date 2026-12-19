//! The [`SearchStep`] type.

use std::ops::Range;

use rustide_commands::CommandOrigin;
use rustide_text::{ByteOffset, TextVersion};
use rustide_text_search::{TextPattern, TextQuery};

/// Something that waits for the matches of a text, to go to one of them.
#[derive(Debug, Clone)]
pub(crate) struct SearchStep {
    /// What it does with the match.
    pub(crate) goal: StepGoal,
    /// What to look for.
    pub(crate) query: TextQuery,
    /// The same, checked.
    pub(crate) pattern: TextPattern,
    /// Where it begins.
    pub(crate) start: StepStart,
}

/// What a step does with the match it finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepGoal {
    /// It shows the match, as after a letter that was typed in the box, and leaves the caret (QUICKFIND-010).
    Show,
    /// It selects the match (QUICKFIND-011).
    Select {
        /// The number of the operation.
        operation: u64,
        /// Which way it goes.
        direction: StepDirection,
        /// On whose behalf.
        origin: CommandOrigin,
    },
}

/// Which way a step goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepDirection {
    /// To the next match.
    Next,
    /// To the previous match.
    Previous,
}

/// Where a step begins. It is looked up when the matches are there, so that the step goes by the text as it is then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepStart {
    /// The place where the search of the box began.
    Box,
    /// The caret.
    Caret,
    /// Beside this place in the text at this version, which is itself not gone to.
    Beside(Range<ByteOffset>, TextVersion),
}

impl SearchStep {
    /// Returns whether the step belongs to what the user does in the document, and not to an agent.
    pub(crate) const fn is_of_the_user(&self) -> bool {
        match self.goal {
            StepGoal::Show => true,
            StepGoal::Select { origin, .. } => !matches!(origin, CommandOrigin::Agent(_)),
        }
    }

    /// Returns the number of the operation, if it is one.
    pub(crate) const fn operation(&self) -> Option<u64> {
        match self.goal {
            StepGoal::Show => None,
            StepGoal::Select { operation, .. } => Some(operation),
        }
    }

    /// Returns which way the step goes.
    pub(crate) const fn direction(&self) -> StepDirection {
        match self.goal {
            StepGoal::Show => StepDirection::Next,
            StepGoal::Select { direction, .. } => direction,
        }
    }
}
