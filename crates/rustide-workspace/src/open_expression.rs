//! The [`OpenExpression`] and [`ExpressionProgress`] types.

use rustide_debug_adapter::{AdapterResponse, DebugAdapterError, EvaluatedValue, VariableSetId};

use crate::{EVALUATED_MEMBER_LIMIT, ExpressionAnswer, debugger_words::in_one_line};

/// An expression of the user that a session has the debugger evaluate: first its value, then the members of the value.
#[derive(Debug)]
pub(crate) struct OpenExpression {
    /// The number that whoever asked gave the evaluation.
    pub(crate) number: u64,
    /// Which evaluation of the session it is.
    pub(crate) evaluation: u64,
    /// The number of the request that waits for its answer.
    pub(crate) sequence: u64,
    /// The value, while its members are asked for.
    pub(crate) value: Option<EvaluatedValue>,
}

/// How far an evaluation is after an answer of the debugger.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExpressionProgress {
    /// It is over.
    Done(ExpressionAnswer),
    /// The members of the value, which are in this set, have to be asked for.
    NeedsMembers(VariableSetId),
}

impl OpenExpression {
    /// Takes `result`, the debugger's answer to the request that waits, and returns how far the evaluation is.
    pub(crate) fn take(&mut self, result: Result<AdapterResponse, DebugAdapterError>) -> ExpressionProgress {
        if let Some(value) = self.value.take() {
            return ExpressionProgress::Done(with_members(value, result));
        }
        match result {
            Ok(AdapterResponse::Value(value)) => match value.members {
                Some(set) => {
                    self.value = Some(value);
                    ExpressionProgress::NeedsMembers(set)
                }
                None => ExpressionProgress::Done(ExpressionAnswer::Value { text: value.text, members: Ok(Vec::new()), other_count: 0 }),
            },
            Ok(_) => ExpressionProgress::Done(ExpressionAnswer::Unreadable { reason: "The debugger gave no value.".to_owned() }),
            Err(DebugAdapterError::RequestRefused { message, .. }) => ExpressionProgress::Done(ExpressionAnswer::Refused { words: message }),
            Err(error) => ExpressionProgress::Done(ExpressionAnswer::Unreadable { reason: reason_of(&error) }),
        }
    }
}

/// Returns whether `result` speaks of what was asked alone, so that the session goes on whatever it is (DEBUGRUN-026).
pub(crate) const fn is_of_the_request_alone(result: &Result<AdapterResponse, DebugAdapterError>) -> bool {
    matches!(
        result,
        Ok(_) | Err(DebugAdapterError::RequestRefused { .. } | DebugAdapterError::MessageTooLarge { .. } | DebugAdapterError::MessageNestedTooDeeply { .. })
    )
}

/// Returns the answer with `value` and the members in `result`, or why there are none.
fn with_members(value: EvaluatedValue, result: Result<AdapterResponse, DebugAdapterError>) -> ExpressionAnswer {
    let EvaluatedValue { text, named_count, .. } = value;
    let without_members = |reason| ExpressionAnswer::Value { text: text.clone(), members: Err(reason), other_count: 0 };
    let mut listed = match result {
        Ok(AdapterResponse::Variables(listed)) => listed,
        Ok(_) => return without_members("The debugger did not list the members.".to_owned()),
        Err(error) => return without_members(reason_of(&error)),
    };
    let told_count = u64::try_from(listed.len()).unwrap_or(u64::MAX);
    if named_count.is_none() && told_count == u64::from(EVALUATED_MEMBER_LIMIT) {
        return ExpressionAnswer::ValueWithMore { text, members: listed };
    }
    listed.truncate(usize::try_from(EVALUATED_MEMBER_LIMIT).unwrap_or(usize::MAX));
    let shown_count = u64::try_from(listed.len()).unwrap_or(u64::MAX);
    let other_count = named_count.unwrap_or_default().max(told_count).saturating_sub(shown_count);
    ExpressionAnswer::Value { text, members: Ok(listed), other_count }
}

/// Returns, as a sentence, why `error` left nothing to show.
pub(crate) fn reason_of(error: &DebugAdapterError) -> String {
    match error {
        DebugAdapterError::MessageTooLarge { .. } => "The answer of the debugger is too long to show.".to_owned(),
        DebugAdapterError::MessageNestedTooDeeply { .. } => "The answer of the debugger is nested too deeply to show.".to_owned(),
        DebugAdapterError::RequestRefused { message, .. } => format!("The debugger could not list the members: {}", in_one_line(message)),
        DebugAdapterError::RequestCancelled
        | DebugAdapterError::AdapterStopped { .. }
        | DebugAdapterError::StartFailed { .. }
        | DebugAdapterError::ProgramMissing { .. }
        | DebugAdapterError::MalformedHeader { .. }
        | DebugAdapterError::MalformedMessage { .. }
        | DebugAdapterError::ConnectionFailed { .. } => format!("The debugger gave no answer: {}", in_one_line(&error.to_string())),
    }
}

#[cfg(test)]
#[path = "../tests/unit/open_expression.rs"]
mod tests;
