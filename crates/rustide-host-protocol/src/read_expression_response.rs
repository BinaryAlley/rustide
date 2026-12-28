//! The [`ReadExpressionResponse`] type.

use crate::{EvaluationStep, ProtocolError, RequestId, Utf16Offset, written_option::deserialize_written_option};

/// Answers a [`crate::ReadExpressionRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadExpressionResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ReadExpressionOutcome,
}

/// How a [`crate::ReadExpressionRequest`] ended (EXPREAD-011).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ReadExpressionOutcome {
    /// The debugger can evaluate the expression, or set it, by a plan.
    Readable {
        /// What the outermost operation of the expression is.
        symbol: ExpressionSymbol,
        /// The type as C# writes it in short, or `None` for an expression without one. A message writes that as `null`.
        #[serde(rename = "type", deserialize_with = "deserialize_written_option")]
        type_name: Option<String>,
        /// Whether evaluating the expression can change something (EXPREAD-012).
        has_effects: bool,
        /// Whether a value can be assigned to the expression.
        can_be_set: bool,
        /// What to ask the debugger. It has to pass [`ReadExpressionOutcome::check_plan`] before it is used.
        plan: EvaluationStep,
    },
    /// The expression is right, but the debugger cannot evaluate it.
    NotEvaluable {
        /// What the outermost operation of the expression is.
        symbol: ExpressionSymbol,
        /// The type as C# writes it in short, or `None` for an expression without one. A message writes that as `null`.
        #[serde(rename = "type", deserialize_with = "deserialize_written_option")]
        type_name: Option<String>,
        /// Whether evaluating the expression could change something (EXPREAD-012).
        has_effects: bool,
        /// Whether a value can be assigned to the expression.
        can_be_set: bool,
        /// The first thing in the expression that cannot be done.
        construct: ExpressionConstruct,
    },
    /// The compiler refuses the expression or the value.
    Wrong {
        /// The first error of the compiler, in its words.
        message: String,
        /// The code of the error, such as `CS0103`.
        code: String,
        /// Where the error starts in the text it is in.
        start: Utf16Offset,
        /// Where the error ends there.
        end: Utf16Offset,
        /// Whether the text is the value of the request, not its expression.
        is_in_value: bool,
    },
    /// The host does not know the file, or the line is outside of it.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    UnknownPlace {},
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "without the brackets serde would take fields that the protocol does not define")]
    Cancelled {},
    /// The expression could not be read.
    Failed {
        /// Why, for people.
        message: String,
    },
}

impl ReadExpressionOutcome {
    /// Checks that the plan, if there is one, keeps the rules of the protocol (EXPREAD-013). An answer that does not is refused as a whole.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidMessage`] when the plan is more than [`EvaluationStep::MAXIMUM_DEPTH`] steps deep, has more than
    /// [`EvaluationStep::MAXIMUM_COUNT`] steps, sets something below its root, or has a condition that is no truth value.
    pub fn check_plan(&self) -> Result<(), ProtocolError> {
        match self {
            Self::Readable { plan, .. } => plan.check(),
            Self::NotEvaluable { .. } | Self::Wrong { .. } | Self::UnknownPlace {} | Self::Cancelled {} | Self::Failed { .. } => Ok(()),
        }
    }
}

/// What an expression is, by its outermost operation (EXPREAD-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExpressionSymbol {
    /// A variable, `this`, or an element of an array.
    Variable,
    /// A property, or an element of anything but an array.
    Property,
    /// A field or a constant of a type.
    Field,
    /// A call.
    Method,
    /// The name of a type.
    Type,
    /// Anything else.
    Calculation,
}

/// What the debugger cannot do (EXPREAD-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExpressionConstruct {
    /// A lambda expression or an anonymous method.
    Lambda,
    /// A query expression.
    Query,
    /// The creation of an object.
    Creation,
    /// Waiting for a task.
    Await,
    /// A pattern.
    Pattern,
    /// A test for a type, with `is` or `as`.
    TypeTest,
    /// A conversion to another type.
    Conversion,
    /// An argument whose type the debugger does not take.
    Argument,
    /// Several arguments for one parameter with `params`.
    ParameterArray,
    /// A comparison of two objects by reference.
    ReferenceComparison,
    /// A member that a derived type hides, or that implements an interface explicitly.
    HiddenMember,
    /// A range of elements.
    Range,
    /// An assignment in the middle of an expression.
    Assignment,
    /// The declaration of a variable.
    Declaration,
    /// Anything else.
    Other,
}
