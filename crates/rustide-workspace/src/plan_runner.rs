//! The [`PlanRunner`] and [`PlanProgress`] types.

use std::{mem, time::Duration, vec};

use rustide_debug_adapter::{AdapterRequest, AdapterResponse, CallFrameId, DebugAdapterError, DebuggedVariable, EvaluatedValue};
use rustide_host_protocol::{EvaluationPart, EvaluationStep};

use crate::{
    ExpressionFailure, PlanAnswer,
    csharp_literal::{array_length, literal_of, shown_constant, signed, text_of},
    open_expression::reason_of,
};

/// The longest text, in bytes, that is put together for the debugger, which is given no text of more than 65,536 characters.
const LONGEST_TEXT: usize = 4 * 65_536;

/// How many members a value has at least that can be an exception. The pinned debugger lists 26 of the simplest one.
const FEWEST_EXCEPTION_MEMBERS: u64 = 20;

/// How many members at the end of an exception are asked for. The debugger lists those of the base type last, so its message and what tells it from every other
/// value are among them, and no property that the program adds is run.
const LAST_EXCEPTION_MEMBERS: u32 = 10;

/// Carries out the plan of an expression (EXPREAD-013). It knows no debugger: it says what to ask next, and takes the answers.
///
/// The steps that wait for the result of another one are kept in a list, not in calls inside each other, so a deep plan costs no stack.
#[derive(Debug)]
pub(crate) struct PlanRunner {
    /// The plan, until it is started.
    plan: Option<EvaluationStep>,
    /// The frame in which everything is asked.
    frame_id: CallFrameId,
    /// The steps that wait for the result of the one that runs, the innermost last.
    waiting: Vec<WaitingStep>,
    /// What the debugger was asked for.
    awaited: Awaited,
}

/// How far a plan is.
#[derive(Debug)]
pub(crate) enum PlanProgress {
    /// The debugger has to be asked this, and its answer be given to [`PlanRunner::take`].
    Asks(AdapterRequest),
    /// The plan is over.
    Done(PlanAnswer),
}

/// A step that waits for the result of a step inside of it.
#[derive(Debug)]
enum WaitingStep {
    /// A text, in which the result is to stand.
    Text(OpenText),
    /// Whether the result is `null`.
    IsNull,
    /// The number of elements of the result.
    Length,
    /// The step that the result chooses.
    Choice {
        /// The step for `true`.
        when_true: EvaluationStep,
        /// The step for `false`.
        when_false: EvaluationStep,
    },
    /// What gets the result as its new value.
    Setting {
        /// Its text.
        target: String,
    },
}

/// A text for the debugger that is being put together.
#[derive(Debug)]
struct OpenText {
    /// The text so far.
    text: String,
    /// The parts that come behind it.
    rest: vec::IntoIter<EvaluationPart>,
    /// What gets the text as its new value; `None` when the text is evaluated.
    target: Option<String>,
    /// Whether the value can rightly be an exception.
    may_be_exception: bool,
}

/// What the debugger was asked for.
#[derive(Debug)]
enum Awaited {
    /// Nothing.
    Nothing,
    /// The value of a text.
    Value {
        /// Whether it can rightly be an exception.
        may_be_exception: bool,
    },
    /// The last members of `value`, to see whether it is an exception that was thrown.
    Members {
        /// The value.
        value: EvaluatedValue,
    },
    /// That `target` was set.
    Setting {
        /// The text of what was set.
        target: String,
    },
}

/// The result of a step.
#[derive(Debug)]
enum StepResult {
    /// The debugger told it.
    Told(EvaluatedValue),
    /// It is known, as a literal of the type, which `null` has none of.
    Known(String, Option<String>),
}

/// Where a plan goes on.
enum Next {
    /// Into a step.
    Into(EvaluationStep),
    /// With the result of a step, to the one that waits for it.
    Out(StepResult),
    /// To the debugger.
    Asks(AdapterRequest),
}

impl PlanRunner {
    /// Creates the runner of `plan`, which has everything asked in the frame `frame_id`.
    pub(crate) const fn new(plan: EvaluationStep, frame_id: CallFrameId) -> Self {
        Self { plan: Some(plan), frame_id, waiting: Vec::new(), awaited: Awaited::Nothing }
    }

    /// Begins with the plan, and returns how far it comes.
    pub(crate) fn start(&mut self) -> PlanProgress {
        let first = self.plan.take().map(Next::Into).ok_or(ExpressionFailure::NotEvaluable);
        self.go_on(first)
    }

    /// Takes `result`, what the debugger answered after `elapsed` to what the last progress asked, and returns how far the plan comes with it.
    pub(crate) fn take(&mut self, result: Result<AdapterResponse, DebugAdapterError>, elapsed: Duration) -> PlanProgress {
        let next = match mem::replace(&mut self.awaited, Awaited::Nothing) {
            Awaited::Nothing => Err(ExpressionFailure::NotEvaluable),
            Awaited::Value { may_be_exception } => self.take_value(result, may_be_exception, elapsed),
            Awaited::Members { value } => take_members(value, result, elapsed),
            Awaited::Setting { target } => match result {
                Ok(_) => {
                    // What is read is a variable, a field or an element, which throws nothing.
                    self.awaited = Awaited::Value { may_be_exception: true };
                    Ok(Next::Asks(AdapterRequest::evaluate(target, self.frame_id)))
                }
                Err(error) => {
                    let failure = failure_of(&error, elapsed);
                    Err(if failure == ExpressionFailure::NotEvaluable { ExpressionFailure::NotSet } else { failure })
                }
            },
        };
        self.go_on(next)
    }

    /// Goes on from `next` until the debugger is needed or the plan is over.
    fn go_on(&mut self, mut next: Result<Next, ExpressionFailure>) -> PlanProgress {
        loop {
            next = match next {
                Ok(Next::Asks(request)) => return PlanProgress::Asks(request),
                Ok(Next::Into(step)) => self.enter(step),
                Ok(Next::Out(result)) => match self.waiting.pop() {
                    Some(step) => self.leave(step, &result),
                    None => return PlanProgress::Done(result.into_answer()),
                },
                Err(failure) => {
                    self.waiting.clear();
                    return PlanProgress::Done(PlanAnswer::Failed(failure));
                }
            };
        }
    }

    /// Begins with `step`.
    fn enter(&mut self, step: EvaluationStep) -> Result<Next, ExpressionFailure> {
        let (waiting, inner) = match step {
            EvaluationStep::Ask { parts, may_be_exception } => return self.write(OpenText::new(parts, may_be_exception, None)),
            EvaluationStep::Constant { value, type_name } => return Ok(Next::Out(StepResult::Known(value, type_name))),
            EvaluationStep::IsNull { step: inner } => (WaitingStep::IsNull, inner),
            EvaluationStep::Length { step: inner } => (WaitingStep::Length, inner),
            EvaluationStep::Choose { condition, when_true, when_false } => (WaitingStep::Choice { when_true: *when_true, when_false: *when_false }, condition),
            EvaluationStep::Set { target, value } if self.waiting.is_empty() => match *value {
                EvaluationStep::Ask { parts, may_be_exception } => return self.write(OpenText::new(parts, may_be_exception, Some(target))),
                other @ (EvaluationStep::Constant { .. }
                | EvaluationStep::IsNull { .. }
                | EvaluationStep::Length { .. }
                | EvaluationStep::Choose { .. }
                | EvaluationStep::Set { .. }) => (WaitingStep::Setting { target }, Box::new(other)),
            },
            EvaluationStep::Set { .. } => return Err(ExpressionFailure::NotEvaluable),
        };
        self.waiting.push(waiting);
        Ok(Next::Into(*inner))
    }

    /// Goes on with `step`, for which `result` is there now.
    fn leave(&mut self, step: WaitingStep, result: &StepResult) -> Result<Next, ExpressionFailure> {
        match step {
            WaitingStep::Text(mut open) => {
                open.text.push_str(&result.literal()?);
                self.write(open)
            }
            WaitingStep::IsNull => Ok(Next::Out(StepResult::Known(result.is_null()?.to_string(), Some("bool".to_owned())))),
            WaitingStep::Length => result.length().map(Next::Out),
            WaitingStep::Choice { when_true, when_false } => Ok(Next::Into(if result.truth()? { when_true } else { when_false })),
            WaitingStep::Setting { target } => {
                let value = result.literal()?;
                Ok(self.set(target, value))
            }
        }
    }

    /// Goes on with putting `open` together, and has the debugger evaluate it, or set something to it, when it is whole.
    fn write(&mut self, mut open: OpenText) -> Result<Next, ExpressionFailure> {
        loop {
            if open.text.len() > LONGEST_TEXT {
                return Err(ExpressionFailure::NotEvaluable);
            }
            match open.rest.next() {
                Some(EvaluationPart::Text(text)) => open.text.push_str(&text),
                Some(EvaluationPart::Step(step)) => {
                    self.waiting.push(WaitingStep::Text(open));
                    return Ok(Next::Into(step));
                }
                None => break,
            }
        }
        if let Some(target) = open.target {
            return Ok(self.set(target, open.text));
        }
        self.awaited = Awaited::Value { may_be_exception: open.may_be_exception };
        Ok(Next::Asks(AdapterRequest::evaluate(open.text, self.frame_id)))
    }

    /// Has the debugger set `target` to `value`.
    fn set(&mut self, target: String, value: String) -> Next {
        self.awaited = Awaited::Setting { target: target.clone() };
        Next::Asks(AdapterRequest::SetExpression { expression: target, value, frame_id: self.frame_id })
    }

    /// Takes `result`, the answer to a text. When the value can be an exception that was thrown, its last members are needed to tell.
    fn take_value(&mut self, result: Result<AdapterResponse, DebugAdapterError>, may_be_exception: bool, elapsed: Duration) -> Result<Next, ExpressionFailure> {
        let value = match result {
            Ok(AdapterResponse::Value(value)) => value,
            Ok(_) => return Err(ExpressionFailure::NotEvaluable),
            Err(error) => return Err(failure_of(&error, elapsed)),
        };
        let member_count = value.named_count.filter(|count| *count >= FEWEST_EXCEPTION_MEMBERS && !may_be_exception && array_length(&value.text).is_none());
        let (Some(set), Some(member_count)) = (value.members, member_count) else { return Ok(Next::Out(StepResult::Told(value))) };
        let first = u32::try_from(member_count.saturating_sub(u64::from(LAST_EXCEPTION_MEMBERS))).map_err(|_| ExpressionFailure::NotEvaluable)?;
        self.awaited = Awaited::Members { value };
        Ok(Next::Asks(AdapterRequest::Variables { set, first, count: LAST_EXCEPTION_MEMBERS }))
    }
}

impl OpenText {
    /// Creates the text that `parts` make, which becomes the new value of `target` when there is one.
    fn new(parts: Vec<EvaluationPart>, may_be_exception: bool, target: Option<String>) -> Self {
        Self { text: String::new(), rest: parts.into_iter(), target, may_be_exception }
    }
}

impl StepResult {
    /// Returns the result as what came of the whole plan.
    fn into_answer(self) -> PlanAnswer {
        match self {
            Self::Told(value) if is_nothing(&value) => PlanAnswer::NoValue,
            Self::Told(value) => PlanAnswer::Value(value),
            Self::Known(literal, type_name) => {
                PlanAnswer::Value(EvaluatedValue { text: shown_constant(&literal, type_name.as_deref()), type_name, members: None, named_count: None })
            }
        }
    }

    /// Returns the literal that has exactly this value.
    ///
    /// # Errors
    ///
    /// Returns [`ExpressionFailure::NotEvaluable`] when there is none.
    fn literal(&self) -> Result<String, ExpressionFailure> {
        match self {
            Self::Told(value) => literal_of(&value.text, value.type_name.as_deref()).ok_or(ExpressionFailure::NotEvaluable),
            Self::Known(literal, _) => Ok(signed(literal)),
        }
    }

    /// Returns whether this is `null`.
    ///
    /// # Errors
    ///
    /// Returns [`ExpressionFailure::NotEvaluable`] when there is no result at all.
    fn is_null(&self) -> Result<bool, ExpressionFailure> {
        match self {
            Self::Told(value) if is_nothing(value) => Err(ExpressionFailure::NotEvaluable),
            Self::Told(EvaluatedValue { text, .. }) | Self::Known(text, _) => Ok(text == "null"),
        }
    }

    /// Returns the truth value that this is.
    ///
    /// # Errors
    ///
    /// Returns [`ExpressionFailure::NotEvaluable`] when it is none.
    fn truth(&self) -> Result<bool, ExpressionFailure> {
        let (Self::Told(EvaluatedValue { text, .. }) | Self::Known(text, _)) = self;
        text.parse().map_err(|_| ExpressionFailure::NotEvaluable)
    }

    /// Returns how many elements this array has, as a result.
    ///
    /// # Errors
    ///
    /// Returns the exception of C# when this is `null`, and [`ExpressionFailure::NotEvaluable`] when it is no array.
    fn length(&self) -> Result<Self, ExpressionFailure> {
        if self.is_null()? {
            return Err(ExpressionFailure::Threw { type_name: "System.NullReferenceException".to_owned(), message: None });
        }
        let Self::Told(value) = self else { return Err(ExpressionFailure::NotEvaluable) };
        let length = array_length(&value.text).and_then(|length| i32::try_from(length).ok()).ok_or(ExpressionFailure::NotEvaluable)?;
        Ok(Self::Known(length.to_string(), Some("int".to_owned())))
    }
}

/// Returns whether `value` is what the debugger tells of a call without a result.
fn is_nothing(value: &EvaluatedValue) -> bool {
    value.type_name.as_deref() == Some("void")
}

/// Takes `result`, the last members of `value`, and goes on with the value unless they show that it is an exception.
fn take_members(value: EvaluatedValue, result: Result<AdapterResponse, DebugAdapterError>, elapsed: Duration) -> Result<Next, ExpressionFailure> {
    let type_name = value.type_name.clone().unwrap_or_else(|| value.text.trim_matches(['{', '}']).to_owned());
    match result {
        Ok(AdapterResponse::Variables(members)) if is_exception(&members) => {
            let message = members.iter().find(|member| member.name == "Message").and_then(|member| text_of(&member.value));
            Err(ExpressionFailure::Threw { type_name, message })
        }
        Ok(AdapterResponse::Variables(_)) => Ok(Next::Out(StepResult::Told(value))),
        // A very long message is enough for that, so the name has to do.
        Ok(_) | Err(_) if type_name.ends_with("Exception") => Err(ExpressionFailure::Threw { type_name, message: None }),
        Ok(_) => Err(ExpressionFailure::NotEvaluable),
        Err(error) => Err(failure_of(&error, elapsed)),
    }
}

/// Returns whether `members`, the last ones of a value, are those that every exception has from its base type.
fn is_exception(members: &[DebuggedVariable]) -> bool {
    let has = |name: &str| members.iter().any(|member| member.name == name);
    has("Message") && has("InnerException") && has("StackTrace") && members.iter().any(|member| member.name == "HResult" && member.type_name == "int")
}

/// Returns why there is no answer when it is `error` that came after `elapsed`.
fn failure_of(error: &DebugAdapterError, elapsed: Duration) -> ExpressionFailure {
    if let DebugAdapterError::RequestRefused { message, .. } = error {
        ExpressionFailure::of_refusal(message, elapsed)
    } else {
        ExpressionFailure::Unshowable { reason: reason_of(error) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/plan_runner.rs"]
mod tests;
