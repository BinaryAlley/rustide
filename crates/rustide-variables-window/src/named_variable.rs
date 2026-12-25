//! Finds the variable that an expression in the text names among those that were fetched (VARIABLES-101 to VARIABLES-103).

use rustide_editor::{NamedValue, NamedValueRoot};

use crate::{node_numbers::NodeId, pause_variables::PauseVariables};

/// The name of the variable that stands for the object that the code belongs to.
const THIS: &str = "this";

/// What is known of the variable that an expression names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NamedVariable {
    /// It is this one.
    Found(NodeId),
    /// It is inside of this one, whose members were not fetched yet.
    InsideOf(NodeId),
    /// It has no value, for this reason.
    Nothing(String),
}

/// Returns what is known in `variables` of the one that `expression` names.
pub(crate) fn find_named(variables: &PauseVariables, expression: &NamedValue) -> NamedVariable {
    let mut names = expression.names.iter().map(String::as_str);
    let first = match expression.root {
        NamedValueRoot::Variable => names.next().unwrap_or_default(),
        NamedValueRoot::Member => THIS,
    };
    let mut found = match only_one(variables, None, first) {
        Ok(id) => id,
        Err(reason) => return NamedVariable::Nothing(reason),
    };
    for name in names {
        let list = variables.list(Some(found));
        if !list.is_some_and(|known| known.is_listed) {
            if let Some(reason) = list.and_then(|known| known.failure.clone()) {
                return NamedVariable::Nothing(reason);
            }
            if variables.node(found).is_some_and(|variable| variable.members.is_some()) {
                return NamedVariable::InsideOf(found);
            }
        }
        found = match only_one(variables, Some(found), name) {
            Ok(id) => id,
            Err(reason) => return NamedVariable::Nothing(reason),
        };
    }
    NamedVariable::Found(found)
}

/// Returns the only one called `name` among the members of `owner` in `variables`, or among the variables of the frame.
///
/// # Errors
///
/// Returns why it is not certain which one is meant: none has the name, or several have it.
fn only_one(variables: &PauseVariables, owner: Option<NodeId>, name: &str) -> Result<NodeId, String> {
    let of_what = owner.and_then(|id| variables.node(id)).map_or_else(|| "the current call".to_owned(), |variable| format!("\"{}\"", variable.name));
    let list = variables.list(owner);
    let is_named = |id: &&NodeId| variables.node(**id).is_some_and(|variable| variable.name == name);
    let mut called_so = list.into_iter().flat_map(|known| &known.ids).filter(is_named);
    match (called_so.next(), called_so.next()) {
        (Some(id), None) => Ok(*id),
        (Some(_), Some(_)) => Err(format!("Several values of {of_what} are called \"{name}\", and the debugger does not say which one this is.")),
        (None, _) if list.is_some_and(|known| known.has_more) => Err(format!("None of the fetched values of {of_what} is called \"{name}\". There are more.")),
        (None, _) => Err(format!("The debugger lists nothing called \"{name}\" in {of_what}.")),
    }
}
