//! Which overload of a call fits the arguments, and which of its parameters is the current one (PARAMINFO-007, PARAMINFO-009).

use rustide_editor::{ArgumentName, ArgumentPlace, ArgumentSign};
use rustide_language::{CallInformation, CallOverload};

/// Returns the overload to show for the arguments of `place`: the one at `shown` as long as it can take them, or else the first that can. When none can, the
/// one at `shown` stays.
pub(crate) fn overload_for(call: &CallInformation, place: &ArgumentPlace, shown: usize) -> usize {
    let fits = |overload: &CallOverload| can_take(overload, call.is_attribute, place);
    if call.overloads.get(shown).is_some_and(fits) {
        return shown;
    }
    call.overloads.iter().position(fits).unwrap_or(shown)
}

/// Returns the index of the parameter of `overload` that the argument with the caret is for, or `None` when it is for none.
pub(crate) fn current_parameter(overload: &CallOverload, is_attribute: bool, place: &ArgumentPlace) -> Option<usize> {
    match place.names.get(place.index).and_then(Option::as_ref) {
        Some(ArgumentName { text, sign: ArgumentSign::Colon }) => overload.parameters.iter().position(|parameter| parameter.name == *text),
        Some(ArgumentName { sign: ArgumentSign::Equals, .. }) if is_attribute => None,
        _ => {
            let last = overload.parameters.len().checked_sub(1)?;
            let takes_rest = overload.parameters.last().is_some_and(|parameter| parameter.takes_rest);
            if place.index <= last { Some(place.index) } else { takes_rest.then_some(last) }
        }
    }
}

/// Returns whether `overload` can take as many arguments as `place` has, with their names.
fn can_take(overload: &CallOverload, is_attribute: bool, place: &ArgumentPlace) -> bool {
    let is_property = |name: &Option<ArgumentName>| is_attribute && name.as_ref().is_some_and(|name| name.sign == ArgumentSign::Equals);
    let count = place.names.iter().filter(|name| !is_property(name)).count();
    let has_room = count <= overload.parameters.len() || overload.parameters.last().is_some_and(|parameter| parameter.takes_rest);
    let mut named = place.names.iter().flatten().filter(|name| name.sign == ArgumentSign::Colon);
    has_room && named.all(|name| overload.parameters.iter().any(|parameter| parameter.name == name.text))
}

#[cfg(test)]
#[path = "../tests/unit/call_overloads.rs"]
mod tests;
