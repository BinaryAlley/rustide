//! The page of a session and its graph, as the commands and the state have them (MEMPROF-017 to MEMPROF-029, MEMPROF-141).

use gpui::Context;
use rustide_process_diagnostics::ProcessDiagnosticsEvent;
use rustide_user_interface::{SessionTime, StatePart, TimeSpan, nearest_whole};
use rustide_workspace::{MemorySession, MemorySnapshot};
use serde_json::{Map, Value, json};

use crate::{
    condition_form::ConditionForm,
    memory_analysis::MemoryAnalysis,
    memory_area::AreaSizes,
    memory_graph::MemoryGraph,
    profiled_session::{SessionMeasuring, sentence},
    snapshot_color::color_number,
    snapshot_condition::ActiveCondition,
};

/// What stands in the place of the graph of a snapshot from a file.
const NO_GRAPH: &str = "The snapshot comes from a file, so there is no program whose memory could be shown over the time.";

/// What is said when the runtime does not tell how large its heap is.
const NO_HEAP: &str = "Only the private bytes of the process are known so far, because its runtime has not told the sizes of its heap.";

/// Why a command for a session does nothing without one.
pub(crate) const NO_SESSION: &str = "There is no session.";

impl MemoryAnalysis {
    /// Returns the task and the handle that measure the program of `memory`, unless there is none that can be asked (MEMPROF-023).
    pub(crate) fn measure(memory: &MemorySession, context: &Context<'_, Self>) -> Option<SessionMeasuring> {
        let (collection, mut events) = memory.measure_memory()?;
        let task = context.spawn(async move |analysis, task_context| {
            while let Some(found) = events.next().await {
                if analysis.update(task_context, |this, found_context| this.take_measured(&found, found_context)).is_err() {
                    return;
                }
            }
            // Nothing more comes: the program has ended, or it tells nothing.
            let is_open = analysis.update(task_context, |this, end_context| {
                if let Some(session) = &mut this.session {
                    session.condition = None;
                    if let Some(graph) = &mut session.graph {
                        graph.stop();
                    }
                    end_context.notify();
                }
            });
            if is_open.is_err() {
                tracing::debug!("the document was closed while the memory of its program was measured");
            }
        });
        Some(SessionMeasuring { _collection: collection, _task: task })
    }

    /// Takes in what was measured.
    fn take_measured(&mut self, events: &[ProcessDiagnosticsEvent], context: &mut Context<'_, Self>) {
        if let Some(graph) = self.session.as_mut().and_then(|session| session.graph.as_mut()) {
            graph.take(events);
            self.follow_condition(context);
            context.notify();
        }
    }

    /// Returns the graph of the session.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) fn graph(&self) -> Result<&MemoryGraph, String> {
        self.session.as_ref().ok_or(NO_SESSION)?.graph.as_ref().ok_or_else(|| NO_GRAPH.to_owned())
    }

    /// Changes the graph of the session with `change`.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) fn change_graph(&mut self, change: impl FnOnce(&mut MemoryGraph), context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session.as_mut().ok_or(NO_SESSION)?;
        change(session.graph.as_mut().ok_or(NO_GRAPH)?);
        context.notify();
        Ok(())
    }

    /// Takes note that the graph is drawn `width` pixels wide.
    pub(crate) fn set_graph_width(&mut self, width: f64, context: &mut Context<'_, Self>) {
        if self.session.as_mut().and_then(|session| session.graph.as_mut()).is_some_and(|graph| graph.set_width(width)) {
            context.notify();
        }
    }

    /// Returns what the page says of the graph in words: why there is none, or what is missing in it.
    pub(crate) fn graph_message(&self) -> Option<String> {
        match self.graph() {
            Err(missing) => Some(missing),
            Ok(graph) => {
                let problem = graph.timeline().problem().map(str::to_owned);
                problem.or_else(|| (graph.timeline().has_numbers() && !graph.timeline().has_heap()).then(|| NO_HEAP.to_owned()))
            }
        }
    }

    /// Returns why the collection that was asked for, or the end of the program, has failed.
    pub(crate) fn request_problem(&self) -> Option<String> {
        self.session.as_ref()?.memory.request_problem().map(|text| sentence(&text))
    }

    /// Returns whether the page of the session is shown (MEMPROF-017), and not the views of the allocations in its place.
    pub(crate) fn is_page_shown(&self) -> bool {
        self.session.is_some() && self.trail.present_id().is_none() && !self.are_allocations_shown()
    }

    /// Checks that there is a session whose page can be shown.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn check_session(&self) -> Result<(), String> {
        self.session.as_ref().map(drop).ok_or_else(|| NO_SESSION.to_owned())
    }

    /// Shows the page of the session (MEMPROF-017). The question about its allocations ends when the views show it (MEMPROF-090).
    ///
    /// # Errors
    ///
    /// Returns that there is no session.
    pub(crate) fn show_session(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_session()?;
        if self.allocations().is_some_and(|shown| shown.is_open) {
            self.release_allocations(context);
        }
        self.trail.show_page();
        self.follow_trail(context);
        Ok(())
    }

    /// Checks that the program can be asked to collect its garbage (MEMPROF-024).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_collect(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NO_SESSION)?.memory.check_can_collect().map_err(|error| sentence(&error))
    }

    /// Lets the program collect its garbage (MEMPROF-024).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn collect_garbage(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session.as_mut().ok_or(NO_SESSION)?.memory.collect_garbage().map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Checks that the program can be ended (MEMPROF-020).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_end(&self) -> Result<(), String> {
        self.session.as_ref().ok_or(NO_SESSION)?.memory.check_can_end().map_err(|error| sentence(&error))
    }

    /// Ends the program that Rustide has attached to (MEMPROF-020).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible.
    pub(crate) fn stop_program(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session.as_mut().ok_or(NO_SESSION)?.memory.stop_program().map_err(|error| sentence(&error))?;
        context.notify();
        Ok(())
    }

    /// Returns the graph as state, with `part` of its points (MEMPROF-141).
    pub(crate) fn graph_state(&self, part: StatePart) -> Value {
        if self.session.is_none() {
            return Value::Null;
        }
        let mut state = Map::from_iter([
            ("message".to_owned(), json!(self.graph_message())),
            ("problem".to_owned(), json!(self.request_problem())),
            ("collectGarbage".to_owned(), refusal_state(self.check_can_collect())),
            ("endProgram".to_owned(), refusal_state(self.check_can_end())),
            ("condition".to_owned(), self.condition().map_or(Value::Null, ActiveCondition::state)),
            ("conditionDialog".to_owned(), self.condition_form.as_ref().map_or(Value::Null, ConditionForm::state)),
        ]);
        if let (Ok(graph), Value::Object(fields)) = (self.graph(), self.graph().map_or(Value::Null, |graph| measured_state(graph, part))) {
            state.extend(fields);
            let is_in_view = |time: &SessionTime| (graph.view().start()..=graph.view().end()).contains(time);
            let marked = self.snapshots().iter().filter_map(|snapshot| Some((snapshot, graph_time(snapshot).filter(is_in_view)?)));
            let marks = marked
                .map(|(snapshot, time)| json!({ "snapshot": snapshot.id().get(), "time": time.whole_milliseconds(), "color": color_number(snapshot.id()) }));
            state.insert("snapshots".to_owned(), marks.collect());
        }
        Value::Object(state)
    }
}

/// Returns when `snapshot` was taken, if that was in this session (MEMPROF-025).
pub(crate) fn graph_time(snapshot: &MemorySnapshot) -> Option<SessionTime> {
    snapshot.session_time().map(SessionTime::from)
}

/// Returns whether something can be done as state, with the reason why not.
pub(crate) fn refusal_state(check: Result<(), String>) -> Value {
    json!({ "isEnabled": check.is_ok(), "reason": check.err() })
}

/// Returns `sizes` as state.
fn sizes_state(sizes: AreaSizes) -> Value {
    let mut fields: Map<String, Value> = sizes.each().map(|(area, bytes)| (area.name().to_owned(), bytes.into())).collect();
    fields.insert("total".to_owned(), sizes.total().into());
    Value::Object(fields)
}

/// Returns `span` as state.
fn span_state(span: TimeSpan) -> Value {
    json!({ "start": span.start().whole_milliseconds(), "end": span.end().whole_milliseconds() })
}

/// Returns what `graph` shows as state, with `part` of its points.
fn measured_state(graph: &MemoryGraph, part: StatePart) -> Value {
    let (timeline, view) = (graph.timeline(), graph.view());
    let times = graph.drawn_times();
    let rows = times.iter().skip(part.start()).take(part.count()).filter_map(|time| {
        let mut row = sizes_state(timeline.sizes_at(*time)?);
        if let Value::Object(fields) = &mut row {
            fields.insert("time".to_owned(), time.whole_milliseconds().into());
        }
        Some(row)
    });
    let findings = timeline
        .findings()
        .found()
        .iter()
        .map(|finding| json!({ "kind": finding.kind.name(), "text": finding.kind.text(), "stretch": span_state(finding.span) }));
    let collections = timeline.collections();
    json!({
        "stretch": span_state(TimeSpan::new(view.start(), view.end())),
        "now": graph.now().whole_milliseconds(),
        "isRunning": graph.is_running(),
        "isFollowing": view.is_following(),
        "isWhole": view.is_whole(),
        "showsUnmanaged": graph.shows_unmanaged(),
        "hasHeap": timeline.has_heap(),
        "sizes": timeline.has_numbers().then(|| sizes_state(timeline.present())),
        "pointer": graph.pointer().map(|time| json!({ "time": time.whole_milliseconds(), "sizes": timeline.sizes_at(time).map(sizes_state) })),
        "collectionCount": collections.count(),
        "collections": collections.drawn(view).iter().map(|mark| {
            json!({ "time": mark.time.whole_milliseconds(), "generation": mark.generation, "took": nearest_whole(mark.took) })
        }).collect::<Value>(),
        "findings": findings.collect::<Value>(),
        "rows": part.read_items(rows),
        "firstRow": part.start(),
        "rowCount": times.len(),
    })
}
