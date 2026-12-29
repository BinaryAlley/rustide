//! Turning what the host says about a call into the editor's form.

use rustide_host_protocol::{DescribedCall, DescribedOverload, DescribedParameter};
use rustide_language::{CallInformation, CallOverload, CallParameter};
use rustide_text::TextSnapshot;

use crate::csharp_language_service::{exact_range, parts_of};

/// Returns the call that the host's `call` describes in `snapshot`, or `None` when its place does not fit the text or it has no overloads (PARAMINFO-014).
pub(crate) fn call_information(snapshot: &TextSnapshot, call: DescribedCall) -> Option<CallInformation> {
    let place = exact_range(snapshot, call.start, call.open)?;
    snapshot.chars_after(place.end).next()?;
    let called = call.called.and_then(|index| usize::try_from(index).ok()).filter(|index| *index < call.overloads.len());
    let overloads: Vec<CallOverload> = call.overloads.into_iter().map(overload_of).collect();
    (!overloads.is_empty()).then_some(CallInformation { start: place.start, open: place.end, is_attribute: call.is_attribute, called, overloads })
}

/// Returns the overload that the host's `overload` describes.
fn overload_of(overload: DescribedOverload) -> CallOverload {
    CallOverload {
        before_parameters: parts_of(overload.before_parameters),
        parameters: overload.parameters.into_iter().map(parameter_of).collect(),
        after_parameters: parts_of(overload.after_parameters),
        documentation: parts_of(overload.documentation),
    }
}

/// Returns the parameter that the host's `parameter` describes.
fn parameter_of(parameter: DescribedParameter) -> CallParameter {
    CallParameter { name: parameter.name, parts: parts_of(parameter.parts), takes_rest: parameter.takes_rest, documentation: parts_of(parameter.documentation) }
}

#[cfg(test)]
#[path = "../tests/unit/call_answer.rs"]
mod tests;
