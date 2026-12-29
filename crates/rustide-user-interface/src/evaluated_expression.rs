//! The [`EvaluatedExpression`] type and what it is made of.

use std::ops::Range;

use rustide_debug_adapter::EvaluatedValue;
use rustide_host_protocol::{ExpressionConstruct, ExpressionSymbol};
use rustide_text::ByteOffset;
use rustide_workspace::ExpressionFailure;

/// What came of an expression that [`crate::ExpressionService::evaluate`] has taken. The service emits it exactly once for each.
///
/// It is what a program holds, so nothing tells it to an agent that may not read what a program writes (VARIABLES-121).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedExpression {
    /// The number that [`crate::ExpressionService::evaluate`] returned.
    pub number: u64,
    /// What the language service says of the expression; `None` when it said nothing, or when the expression is wrong.
    pub facts: Option<ExpressionFacts>,
    /// How it ended.
    pub end: ExpressionEnd,
}

/// What an expression is, whatever its value (EXPREAD-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionFacts {
    /// What the outermost operation is.
    pub symbol: ExpressionSymbol,
    /// The type as the language writes it in short, or `None` for an expression without one.
    pub type_name: Option<String>,
    /// Whether evaluating it can change something (VARIABLES-115).
    pub has_effects: bool,
    /// Whether a value can be assigned to it.
    pub can_be_set: bool,
}

/// How an expression ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionEnd {
    /// It has this value, or was set to it. Its members can be listed while the pause lasts.
    Value(EvaluatedValue),
    /// It has run and has no result: a call of a method without one, or a property or an element that was set, which is read again to see its value
    /// (EXPREAD-022).
    NoValue,
    /// The expression, or the value that was to be set, is wrong, and nothing was asked.
    Wrong {
        /// What is wrong, in the words of the compiler.
        message: String,
        /// The code of the error.
        code: String,
        /// Where it is in the text.
        range: Range<ByteOffset>,
        /// Whether that text is the value, not the expression.
        is_in_value: bool,
    },
    /// The expression is right, but the debugger cannot do this in it (EXPREAD-014). Nothing was asked.
    NotEvaluable(ExpressionConstruct),
    /// The language service is needed for it and does not answer (EXPREAD-004). Nothing was asked. [`crate::ReadingsOutdated`] tells when to try again.
    NeedsLanguageService,
    /// It has effects, and [`crate::EffectsRule::Skip`] was asked for. Nothing was asked.
    SkippedForEffects,
    /// It was only read, because [`crate::EffectsRule::OnlyRead`] was asked for: the facts say all that is wanted. Nothing was asked.
    OnlyRead,
    /// It was evaluated without a value: it has thrown, took too long, broke the session, or the debugger refused.
    Failed(ExpressionFailure),
    /// An agent asked for it, and may not run programs any more now that its turn has come (MCPOPTIONS-041). Nothing was asked.
    Forbidden {
        /// What the agent is told.
        reason: String,
    },
    /// It was withdrawn before anything of it had run.
    Withdrawn,
    /// The program was let run on before the answer was there.
    RanOn,
    /// The session ended before the answer was there.
    SessionEnded,
}

impl ExpressionEnd {
    /// Returns why there is no value, as a sentence for the user; `None` when there is one, and when the pause was over or nobody wanted it any more.
    pub fn sentence(&self) -> Option<String> {
        let sentence = match self {
            Self::Value(_) | Self::OnlyRead | Self::Withdrawn | Self::RanOn | Self::SessionEnded => return None,
            Self::Wrong { message, .. } => message,
            Self::Forbidden { reason } => reason,
            Self::Failed(failure) => return Some(failure.sentence()),
            Self::NoValue => "This has run and has no value.",
            Self::NeedsLanguageService => "The language service is needed for this and does not answer yet.",
            Self::SkippedForEffects => "This can change the program, so it is evaluated only when you ask for it.",
            Self::NotEvaluable(construct) => sentence_of(*construct),
        };
        Some(sentence.to_owned())
    }

    /// Returns whether the debugger has carried out something of it, which can have changed the program.
    pub const fn has_run(&self) -> bool {
        matches!(self, Self::Value(_) | Self::NoValue | Self::Failed(_))
    }
}

/// Returns what the debugger cannot do, as a sentence for the user (EXPREAD-014).
const fn sentence_of(construct: ExpressionConstruct) -> &'static str {
    match construct {
        ExpressionConstruct::Lambda => "The debugger cannot run a function that is written in the expression.",
        ExpressionConstruct::Query => "The debugger cannot run a query.",
        ExpressionConstruct::Creation => "The debugger cannot create an object here.",
        ExpressionConstruct::Await => "The debugger cannot wait for a task.",
        ExpressionConstruct::Pattern => "The debugger cannot compare a value with a pattern.",
        ExpressionConstruct::TypeTest => "The debugger cannot test what type an object has.",
        ExpressionConstruct::Conversion => "The debugger cannot make this conversion to another type.",
        ExpressionConstruct::Argument => "The debugger cannot hand over an argument of this type.",
        ExpressionConstruct::ParameterArray => "The debugger cannot hand over a varying number of arguments.",
        ExpressionConstruct::ReferenceComparison => "The debugger cannot tell whether two objects are the same one.",
        ExpressionConstruct::HiddenMember => "The debugger would read another member of the same name here.",
        ExpressionConstruct::Range => "The debugger cannot take a range of elements.",
        ExpressionConstruct::Assignment => "The debugger cannot make this assignment.",
        ExpressionConstruct::Declaration => "The debugger cannot declare a variable.",
        ExpressionConstruct::Other => "The debugger cannot evaluate this expression.",
    }
}

#[cfg(test)]
#[path = "../tests/unit/evaluated_expression.rs"]
mod tests;
