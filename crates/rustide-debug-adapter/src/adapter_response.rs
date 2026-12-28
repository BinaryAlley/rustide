//! The [`AdapterResponse`] type.

use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

use crate::{BreakpointStatus, CallFrame, DebugAdapterError, DebuggedThread, DebuggedVariable, EvaluatedValue, ThrownException, VariableScope, VariableSetId};

/// What the debugger answered to a request that it did not refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterResponse {
    /// The debugger did what the request asked; its answer holds nothing that Rustide keeps.
    Done,
    /// The threads of the debugged program, as the debugger lists them.
    Threads(Vec<DebuggedThread>),
    /// Frames on the call stack of a paused thread, the newest first.
    Frames {
        /// The frames that were asked for.
        frames: Vec<CallFrame>,
        /// How many frames the call stack has, when the debugger tells it.
        total_count: Option<u64>,
    },
    /// What the debugger says about each breakpoint of a source file that it was told, in the order in which it was told them.
    Breakpoints(Vec<BreakpointStatus>),
    /// The scopes of a frame.
    Scopes(Vec<VariableScope>),
    /// Variables of a set, in the debugger's order.
    Variables(Vec<DebuggedVariable>),
    /// The value of an expression.
    Value(EvaluatedValue),
    /// The exception that a thread is paused at.
    Exception(Box<ThrownException>),
}

/// The body of the answer to the scopes of a frame.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopesBody {
    /// The scopes.
    scopes: Vec<ScopeFields>,
}

/// A scope as the protocol writes it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScopeFields {
    /// The scope's name.
    name: String,
    /// The debugger's number of the set that holds the scope's variables; zero when it has none.
    variables_reference: u32,
    /// How many variables the set holds.
    named_variables: Option<u64>,
    /// Whether the variables take long to fetch; not used.
    #[serde(rename = "expensive")]
    _is_expensive: IgnoredAny,
}

/// The body of the answer to the variables of a set.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct VariablesBody {
    /// The variables.
    variables: Vec<VariableFields>,
}

/// A variable as the protocol writes it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VariableFields {
    /// The name.
    name: String,
    /// The value, as text.
    value: String,
    /// The name of the value's type.
    #[serde(rename = "type")]
    type_name: String,
    /// The expression that names the variable from its frame.
    evaluate_name: String,
    /// The debugger's number of the set that holds the value's members; zero when it has none.
    variables_reference: u32,
    /// How many members the set holds.
    named_variables: Option<u64>,
}

/// The body of the answer to an expression.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EvaluateBody {
    /// The value, as text.
    result: String,
    /// The name of the value's type.
    #[serde(rename = "type")]
    type_name: Option<String>,
    /// The debugger's number of the set that holds the value's members; zero when it has none.
    variables_reference: u32,
    /// How many members the set holds.
    named_variables: Option<u64>,
}

/// The body of the answer to the breakpoints of a source file.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BreakpointsBody {
    /// What the debugger says about each breakpoint.
    breakpoints: Vec<BreakpointStatus>,
}

/// The body of the answer to a request for the threads.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadsBody {
    /// The threads of the debugged program.
    threads: Vec<DebuggedThread>,
}

/// The body of the answer to a request for frames.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StackTraceBody {
    /// The frames that were asked for.
    stack_frames: Vec<CallFrame>,
    /// How many frames the call stack has.
    #[serde(default)]
    total_frames: Option<u64>,
}

impl AdapterResponse {
    /// Reads the answer to a request with the command `command` from the `body` of the debugger's response.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the body is not what the protocol gives for the command.
    pub fn decode(command: &str, body: Option<Value>) -> Result<Self, DebugAdapterError> {
        match command {
            "threads" => {
                let listed: ThreadsBody = read_body(command, body)?;
                Ok(Self::Threads(listed.threads))
            }
            "stackTrace" => {
                let listed: StackTraceBody = read_body(command, body)?;
                Ok(Self::Frames { frames: listed.stack_frames, total_count: listed.total_frames })
            }
            "setBreakpoints" => {
                let listed: BreakpointsBody = read_body(command, body)?;
                Ok(Self::Breakpoints(listed.breakpoints))
            }
            "evaluate" => {
                let evaluated: EvaluateBody = read_body(command, body)?;
                let members = VariableSetId::from_reference(evaluated.variables_reference);
                let value = EvaluatedValue { text: evaluated.result, type_name: evaluated.type_name, members, named_count: evaluated.named_variables };
                Ok(Self::Value(value))
            }
            "exceptionInfo" => Ok(Self::Exception(Box::new(read_body(command, body)?))),
            "scopes" => {
                let listed: ScopesBody = read_body(command, body)?;
                let scopes = listed.scopes.into_iter().map(|scope| VariableScope {
                    name: scope.name,
                    variables: VariableSetId::from_reference(scope.variables_reference),
                    named_count: scope.named_variables,
                });
                Ok(Self::Scopes(scopes.collect()))
            }
            "variables" => {
                let listed: VariablesBody = read_body(command, body)?;
                let variables = listed.variables.into_iter().map(|variable| DebuggedVariable {
                    name: variable.name,
                    value: variable.value,
                    type_name: variable.type_name,
                    evaluate_name: variable.evaluate_name,
                    members: VariableSetId::from_reference(variable.variables_reference),
                    named_count: variable.named_variables,
                });
                Ok(Self::Variables(variables.collect()))
            }
            // What comes for `setExpression` can be the old value, or say that something was set that was not, so it is not kept (EXPREAD-013).
            _ => Ok(Self::Done),
        }
    }
}

/// Reads `body`, the body of the answer to a request with the command `command`, as a `T`.
///
/// # Errors
///
/// Returns [`DebugAdapterError::MalformedMessage`] when there is no body, or when it is not what the protocol gives for the command.
fn read_body<T: DeserializeOwned>(command: &str, body: Option<Value>) -> Result<T, DebugAdapterError> {
    let body = body.ok_or_else(|| DebugAdapterError::MalformedMessage { reason: format!("the answer to {command} has no body") })?;
    serde_json::from_value(body).map_err(|error| DebugAdapterError::MalformedMessage { reason: format!("the answer to {command}: {error}") })
}

#[cfg(test)]
#[path = "../tests/unit/adapter_response.rs"]
mod tests;
