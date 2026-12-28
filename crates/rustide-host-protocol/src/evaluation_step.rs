//! The [`EvaluationStep`] type.

use crate::{ProtocolError, written_option::deserialize_written_option};

/// One step of the plan by which the debugger evaluates an expression, with the steps it needs inside of it (EXPREAD-013).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum EvaluationStep {
    /// The debugger evaluates a text.
    Ask {
        /// What the text is made of, in order.
        parts: Vec<EvaluationPart>,
        /// Whether the value can rightly be an exception. When it cannot and one comes, it was thrown.
        may_be_exception: bool,
    },
    /// The value is known, and nothing is asked.
    Constant {
        /// The value, a literal as C# writes it.
        value: String,
        /// The type as C# writes it in short, or `None` for `null`. A message writes that as `null`.
        #[serde(rename = "type", deserialize_with = "deserialize_written_option")]
        type_name: Option<String>,
    },
    /// Whether the result of a step is `null`, as a truth value.
    IsNull {
        /// The step.
        step: Box<Self>,
    },
    /// The number of elements of an array.
    Length {
        /// The step whose result is the array.
        step: Box<Self>,
    },
    /// One of two steps, of which only the chosen one runs.
    Choose {
        /// The step whose truth value chooses.
        condition: Box<Self>,
        /// The step that runs when the condition is true.
        when_true: Box<Self>,
        /// The step that runs when the condition is false.
        when_false: Box<Self>,
    },
    /// Something gets a new value. It stands only at the root of a plan.
    Set {
        /// The text of what is set.
        target: String,
        /// The new value. The text of an [`EvaluationStep::Ask`] is not asked first, but goes to the debugger as the value.
        value: Box<Self>,
    },
}

impl EvaluationStep {
    /// The most steps that a plan has.
    pub const MAXIMUM_COUNT: usize = 500;
    /// The most steps that lie inside each other in a plan, the root included.
    pub const MAXIMUM_DEPTH: usize = 100;

    /// Checks that the plan with this step as its root keeps the rules of the protocol.
    pub(crate) fn check(&self) -> Result<(), ProtocolError> {
        let mut count: usize = 0;
        let mut waiting = vec![(self, 1_usize)];
        while let Some((step, depth)) = waiting.pop() {
            count = count.saturating_add(1);
            if depth > Self::MAXIMUM_DEPTH {
                return Err(invalid_plan(&format!("more than {} steps inside each other", Self::MAXIMUM_DEPTH)));
            }
            if count > Self::MAXIMUM_COUNT {
                return Err(invalid_plan(&format!("more than {} steps", Self::MAXIMUM_COUNT)));
            }
            if depth > 1 && matches!(step, Self::Set { .. }) {
                return Err(invalid_plan("a step that sets something is not at the root"));
            }
            if let Self::Choose { condition, .. } = step
                && !condition.can_be_truth_value()
            {
                return Err(invalid_plan("a condition is no truth value"));
            }
            let below = depth.saturating_add(1);
            match step {
                Self::Ask { parts, .. } => waiting.extend(parts.iter().filter_map(EvaluationPart::step).map(|part| (part, below))),
                Self::Constant { .. } => {}
                Self::IsNull { step: inner } | Self::Length { step: inner } | Self::Set { value: inner, .. } => waiting.push((inner, below)),
                Self::Choose { condition, when_true, when_false } => waiting.extend([(&**condition, below), (&**when_true, below), (&**when_false, below)]),
            }
        }
        Ok(())
    }

    /// Returns whether the result of this step can be a truth value, as far as the plan tells: what the debugger answers is not known.
    fn can_be_truth_value(&self) -> bool {
        let mut results = vec![self];
        while let Some(step) = results.pop() {
            match step {
                Self::Ask { .. } | Self::IsNull { .. } => {}
                Self::Constant { value, .. } if value == "true" || value == "false" => {}
                Self::Choose { when_true, when_false, .. } => results.extend([&**when_true, &**when_false]),
                Self::Constant { .. } | Self::Length { .. } | Self::Set { .. } => return false,
            }
        }
        true
    }
}

/// A piece of the text that an [`EvaluationStep::Ask`] has the debugger evaluate.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EvaluationPart {
    /// Text that stands there as it is.
    Text(String),
    /// A step that runs first, and whose result stands there as a literal.
    Step(EvaluationStep),
}

impl EvaluationPart {
    /// Returns the step whose result is the piece, or `None` for plain text.
    const fn step(&self) -> Option<&EvaluationStep> {
        match self {
            Self::Text(_) => None,
            Self::Step(step) => Some(step),
        }
    }
}

/// Returns the error for a plan that breaks the rule that `reason` names.
fn invalid_plan(reason: &str) -> ProtocolError {
    ProtocolError::InvalidMessage { reason: format!("the plan of an expression is not valid: {reason}") }
}
