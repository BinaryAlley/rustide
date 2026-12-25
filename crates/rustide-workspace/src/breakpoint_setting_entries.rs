//! How a file holds the settings of breakpoints, for [`crate::breakpoint_entries`].
//!
//! The identifier of a breakpoint does not outlive Rustide, so a file names the one that a breakpoint waits for by its place in the list, counted from one.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::{
    Breakpoint, BreakpointAction, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointSettings, ExpressionKind, HitComparison, HitCondition,
};

/// The field of a breakpoint with the expression that has to hold.
const EXPRESSION: &str = "expression";
/// The field of a breakpoint with what has to be so of its expression.
const WHEN: &str = "when";
/// The field of a breakpoint with how its hits compare with the count.
const HITS: &str = "hits";
/// The field of a breakpoint with the number that its hits are compared with.
const COUNT: &str = "count";
/// The field of a breakpoint with its message.
const MESSAGE: &str = "message";
/// The field of a breakpoint with whether the program goes on after the message.
const CONTINUE: &str = "continue";
/// The field of a breakpoint with whether it is switched off once hit.
const ONCE_HIT: &str = "isDisabledOnceHit";
/// The field of a breakpoint with the place in the list, counted from one, of the breakpoint that it waits for.
const WAITS_FOR: &str = "waitsFor";

/// Which place each breakpoint of one list has in another, both counted from one.
pub(crate) type OtherPlaces = BTreeMap<BreakpointId, BreakpointId>;

/// Writes the parts of `settings` that there are to `fields`. What the breakpoint waits for is named by the place that `places` has for it, and left out
/// without one.
pub(crate) fn write_settings(settings: &BreakpointSettings, places: &OtherPlaces, fields: &mut Map<String, Value>) {
    if let Some(expression) = &settings.expression {
        fields.insert(EXPRESSION.to_owned(), json!(expression.text()));
        fields.insert(WHEN.to_owned(), json!(expression.kind().name()));
    }
    if let Some(condition) = settings.hit_condition {
        fields.insert(HITS.to_owned(), json!(condition.comparison().name()));
        fields.insert(COUNT.to_owned(), json!(condition.count()));
    }
    if let Some(action) = &settings.action {
        fields.insert(MESSAGE.to_owned(), json!(action.message.text()));
        fields.insert(CONTINUE.to_owned(), json!(action.should_go_on));
    }
    if settings.is_disabled_once_hit {
        fields.insert(ONCE_HIT.to_owned(), json!(true));
    }
    let awaited = settings.waits_for.and_then(|place| places.get(&place));
    fields.extend(awaited.map(|place| (WAITS_FOR.to_owned(), json!(place.get()))));
}

/// Returns whether `value` has a field for what runs code of the program, whether or not that makes sense.
pub(crate) fn has_code(value: &Value) -> bool {
    value.get(EXPRESSION).is_some() || value.get(MESSAGE).is_some()
}

/// Returns the settings that `value` holds, without those that make no sense. What the breakpoint waits for is named by its place in the file.
pub(crate) fn settings_of(value: &Value) -> BreakpointSettings {
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    let kind = text(WHEN).and_then(ExpressionKind::named);
    let comparison = text(HITS).and_then(HitComparison::named);
    let message = text(MESSAGE).and_then(|message| BreakpointMessage::new(message.to_owned()).ok());
    let should_go_on = value.get(CONTINUE).and_then(Value::as_bool).unwrap_or(true);
    BreakpointSettings {
        expression: kind.zip(text(EXPRESSION)).and_then(|(kind, expression)| BreakpointExpression::new(kind, expression.to_owned()).ok()),
        hit_condition: comparison.zip(value.get(COUNT).and_then(Value::as_u64)).and_then(|(comparison, count)| HitCondition::new(comparison, count).ok()),
        action: message.map(|message| BreakpointAction { message, should_go_on }),
        is_disabled_once_hit: value.get(ONCE_HIT).and_then(Value::as_bool).unwrap_or(false),
        waits_for: value.get(WAITS_FOR).and_then(Value::as_u64).map(BreakpointId::new),
    }
}

/// Names what each of `breakpoints` waits for by the place that `places` has for it, which is its place in `breakpoints`. One that waits for a breakpoint that
/// is not there waits for none, and where some wait in a circle, the first of them does (BREAKPOINT-086).
pub(crate) fn settle_waits(breakpoints: &mut [Breakpoint], places: &OtherPlaces) {
    let mut waits = OtherPlaces::new();
    for (place, breakpoint) in (1_u64..).map(BreakpointId::new).zip(&*breakpoints) {
        waits.extend(breakpoint.settings.waits_for.and_then(|written| places.get(&written)).map(|awaited| (place, *awaited)));
    }
    cut_circles(&mut waits);
    for (place, breakpoint) in (1_u64..).map(BreakpointId::new).zip(breakpoints) {
        breakpoint.settings.waits_for = waits.get(&place).copied();
    }
}

/// Takes the first breakpoint out of each circle in `waits`, which says what each breakpoint waits for. A file can hold thousands that wait for each other, so
/// each is looked at once only.
fn cut_circles(waits: &mut OtherPlaces) {
    let mut seen = BTreeSet::new();
    let starts: Vec<BreakpointId> = waits.keys().copied().collect();
    for start in starts {
        let mut way = Vec::new();
        let mut next = Some(start);
        while let Some(current) = next.filter(|current| seen.insert(*current)) {
            way.push(current);
            next = waits.get(&current).copied();
        }
        // The way has come back to a place of its own, not to one of an earlier way.
        let circle = next.and_then(|met| way.iter().position(|place| *place == met)).and_then(|from| way.get(from..));
        if let Some(first) = circle.and_then(|circle| circle.iter().min()) {
            waits.remove(first);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_setting_entries.rs"]
mod tests;
