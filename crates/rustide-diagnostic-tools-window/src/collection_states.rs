//! The states of what was collected (DIAGTOOLS-121, DIAGTOOLS-122).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_user_interface::{AgentPermissions, FileAccess, ListRows as _, READ_PROGRAM_OUTPUT, RegistrationError, StatePart, StateRegistry, nearest_whole};
use serde_json::{Map, Value, json};

use crate::{
    diagnostic_tools::{CollectionStatus, DiagnosticTools, Measurement},
    event_column::EventColumn,
    graph_kind::GraphKind,
    session_event::{EventKind, SessionEvent},
};

/// Registers the states with what `tools` have collected.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when one of them is already registered.
pub(crate) fn register_collection_states(app: &mut App, tools: &Entity<DiagnosticTools>) -> Result<(), RegistrationError> {
    let read = tools.clone();
    StateRegistry::register(
        app,
        "debug.diagnostic-tools",
        "What Diagnostic Tools has collected in the last debugging session: whether it collects (notStarted, running, paused, ended, or skipped for a program that is debugged while the setting debug.diagnostic-tools was off) with a message while there is nothing to look at, what is missing because the .NET runtime of the program does not tell it, the time that the program ran, the part of it in view and whether that follows the program, the selected stretch, all in milliseconds; the newest value of the memory in megabytes and of the processor in percent of all processors, with the largest value of their scales, how many values there are, whether the session measures them and why not if it cannot; and the number of garbage collections. The values are in debug.diagnostic-memory and debug.diagnostic-processor, the events in debug.diagnostic-events.",
        Rc::new(move |reader_app| collection_state(read.read(reader_app))),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let graphs = [
        (
            GraphKind::Memory,
            "debug.diagnostic-memory",
            "The memory of the debugged program in megabytes, those of the selected stretch or all of them. Each value has its time in milliseconds of session time; old values are joined, so each has a lowest and a highest one.",
        ),
        (
            GraphKind::Processor,
            "debug.diagnostic-processor",
            "The share of all processors that the debugged program used, in percent, those of the selected stretch or all of them. Each value has its time in milliseconds of session time; old values are joined, so each has a lowest and a highest one.",
        ),
    ];
    for (graph, id, description) in graphs {
        let measured = tools.clone();
        StateRegistry::register_long(app, id, description, Rc::new(move |reader_app, part| values_state(measured.read(reader_app), graph, part)))
            .map_err(|duplicate| RegistrationError::DuplicateState { id: duplicate })?;
    }
    AgentPermissions::need_for_reading(app, &READ_PROGRAM_OUTPUT);
    let logged = tools.clone();
    StateRegistry::register_long(
        app,
        "debug.diagnostic-events",
        "The events of the debugging session that the tab Events lists, so those of the selected stretch, of the kinds that are not filtered out and with the text that is searched for: each with its id, its kind, what it says in each column, whether the program stands at it, whether it is selected and whether diagnostic-tools.go-to-source can show its place; and how many old events were left out. The text of exceptions and output is what the program wrote: an agent gets it only while the user allows that, and withheld says so. A pause in a file outside the folders that an agent may use is told to it without its place.",
        Rc::new(move |reader_app, part| events_state(logged.read(reader_app), part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns how far the session has come and what of it is looked at.
fn collection_state(tools: &DiagnosticTools) -> Value {
    let view = tools.view();
    let selection = tools
        .selection()
        .map(|selected| json!({ "startMilliseconds": selected.start().whole_milliseconds(), "endMilliseconds": selected.end().whole_milliseconds() }));
    let collection = match tools.status() {
        CollectionStatus::NotStarted => "notStarted",
        CollectionStatus::Skipped => "skipped",
        CollectionStatus::Running => "running",
        CollectionStatus::Paused => "paused",
        CollectionStatus::Ended => "ended",
    };
    json!({
        "collection": collection,
        "message": tools.message(),
        "runtimeProblem": tools.runtime_problem(),
        "sessionMilliseconds": tools.now().whole_milliseconds(),
        "view": {
            "startMilliseconds": view.start().whole_milliseconds(),
            "endMilliseconds": view.end().whole_milliseconds(),
            "isFollowing": view.is_following(),
        },
        "selection": selection,
        "memory": measurement_state(tools, GraphKind::Memory, "newestMegabytes"),
        "processor": measurement_state(tools, GraphKind::Processor, "newestPercent"),
        "collectionCount": tools.collections().count(),
    })
}

/// Returns what was measured for `graph`, with its newest value under the name `newest`.
fn measurement_state(tools: &DiagnosticTools, graph: GraphKind, newest: &str) -> Value {
    tools.measurement(graph).map_or(Value::Null, |measurement| {
        json!({
            "isCollected": measurement.is_collected,
            "problem": measurement.problem,
            newest: measurement.values.latest(),
            "scale": nearest_whole(tools.scale(graph)),
            "valueCount": measurement.values.length(),
        })
    })
}

/// Returns `part` of the values of `graph` that are selected, or of all of them.
fn values_state(tools: &DiagnosticTools, graph: GraphKind, part: StatePart) -> Value {
    let Some(Measurement { values, .. }) = tools.measurement(graph) else { return Value::Null };
    let range = values.range(tools.selection());
    let count = range.len();
    let shown = range.skip(part.start()).take(part.count()).filter_map(|index| values.item(index));
    let items: Vec<Value> =
        shown.map(|item| json!({ "milliseconds": item.time.whole_milliseconds(), "lowest": item.lowest, "highest": item.highest })).collect();
    json!({ "values": items, "firstValue": part.start(), "valueCount": count })
}

/// Returns `part` of the listed events, as far as whoever reads the state right now may read them (DIAGTOOLS-139).
fn events_state(tools: &DiagnosticTools, part: StatePart, app: &App) -> Value {
    let withheld = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT).err();
    let left_out = tools.events().left_out();
    if withheld.is_some() && !tools.search().is_empty() {
        // How many events have the text tells what the text is.
        return json!({ "events": [], "firstEvent": part.start(), "eventCount": null, "leftOut": left_out, "withheld": withheld });
    }
    let access = FileAccess::now(app);
    let rows = tools.told_rows(&access);
    let positions = (0..rows.row_count()).skip(part.start()).take(part.count());
    let shown = positions.filter_map(|position| rows.event(position));
    let events: Vec<Value> = shown.map(|event| event_state(tools, &tools.told_event(event, &access), withheld.is_some())).collect();
    json!({ "events": events, "firstEvent": part.start(), "eventCount": rows.row_count(), "leftOut": left_out, "withheld": withheld })
}

/// Returns `event`, without the text that the program wrote if `is_withheld`.
fn event_state(tools: &DiagnosticTools, event: &SessionEvent, is_withheld: bool) -> Value {
    let mut state = Map::new();
    for column in EventColumn::ALL.into_iter().filter(|column| *column != EventColumn::Mark) {
        state.insert(column.id().to_owned(), json!(event.text(column)));
    }
    if is_withheld && !matches!(event.kind(), EventKind::Pause(_)) {
        state.insert(EventColumn::Event.id().to_owned(), json!(event.kind().label()));
    }
    state.insert("id".to_owned(), json!(event.number()));
    state.insert("kind".to_owned(), json!(event.kind().name()));
    state.insert("isPresent".to_owned(), json!(tools.present_event() == Some(event.number())));
    state.insert("isSelected".to_owned(), json!(tools.selected_event_number() == Some(event.number())));
    state.insert("hasSource".to_owned(), json!(event.place().is_some()));
    Value::Object(state)
}
