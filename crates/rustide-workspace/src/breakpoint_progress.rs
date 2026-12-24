//! The [`BreakpointProgress`] type.

use crate::{BreakpointExpression, ExpressionKind, HitCondition};

/// What a debugging session remembers of a breakpoint of the user (BREAKPOINT-081).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct BreakpointProgress {
    /// How often it was hit.
    pub(crate) hits: u64,
    /// The expression that was evaluated last because its value must have changed, with that value.
    last_value: Option<(String, String)>,
    /// Whether it has taken effect in the session, which those wait for that wait for it (BREAKPOINT-086).
    pub(crate) has_taken_effect: bool,
    /// Whether it has taken effect and is to be switched off for that (BREAKPOINT-085).
    pub(crate) is_spent: bool,
}

impl BreakpointProgress {
    /// Returns whether `expression` holds now that the debugger has said that its value is `value`.
    ///
    /// # Errors
    ///
    /// Returns why `value` cannot decide it, when the expression has to be true and is neither true nor false.
    pub(crate) fn does_hold(&mut self, expression: &BreakpointExpression, value: &str) -> Result<bool, String> {
        match (expression.kind(), value) {
            (ExpressionKind::IsTrue, "true") => Ok(true),
            (ExpressionKind::IsTrue, "false") => Ok(false),
            (ExpressionKind::IsTrue, _) => Err(format!("It is neither true nor false, but {value}.")),
            (ExpressionKind::HasChanged, _) => {
                let evaluated = (expression.text().to_owned(), value.to_owned());
                let has_changed = self.last_value.as_ref() != Some(&evaluated);
                self.last_value = Some(evaluated);
                Ok(has_changed)
            }
        }
    }

    /// Counts a hit, and returns whether `condition` holds at it, which it does when there is none.
    pub(crate) fn count_hit(&mut self, condition: Option<HitCondition>) -> bool {
        self.hits = self.hits.saturating_add(1);
        condition.is_none_or(|condition| condition.holds_at(self.hits))
    }
}
