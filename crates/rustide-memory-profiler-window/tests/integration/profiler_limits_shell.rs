//! What the tests of what an agent may do with the Memory Profiler share: programs that hold words which only they know, and an agent beside the person in the
//! shell of [`ProfilerShell`].

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_process_diagnostics::{
    ObjectAddress, RuntimeTypeId, ToldObject, ToldStaticField, ToldType,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, StatePart, StateRegistry};
use rustide_workspace::fixtures::FakeMemoryProfiler;
use serde_json::Value;

use crate::profiler_shell::ProfilerShell;

/// An agent that was given no folders of its own: it may use the solution's folder.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// How everything begins that an agent is told about a command that was refused to it (MCPOPTIONS-043).
pub(crate) const REFUSED: &str = "This did not run.";

/// The state of the document.
pub(crate) const PROFILER: &str = "debug.memory-profiler";

/// The state with the rows of the present table.
pub(crate) const ROWS: &str = "memory-profiler.rows";

/// The state with the graph of the memory over the time.
pub(crate) const GRAPH: &str = "memory-profiler.graph";

/// The state with the allocations of the session.
pub(crate) const ALLOCATIONS: &str = "memory-profiler.allocations";

/// The number of the process of the program with secrets, as an argument and as the states would tell it.
pub(crate) const SECRET_PROCESS: &str = "47113";

/// What only the program of [`secret_program`] and its snapshots hold: words of the names of the program, its types and its static field, the name that the
/// person gives a snapshot and what the person filters by, the number of the process, the size of the largest object with and without marks between the
/// digits, and its address. Nothing else in the tests has them.
const SECRETS: [&str; 9] = ["wombat", "numbat", "quoll", "echidna", "dunnart", SECRET_PROCESS, "7654321", "7,654,321", "0xbeef00"];

/// The names and the values of a command's arguments.
pub(crate) type Arguments<'text> = &'text [(&'text str, &'text str)];

/// The commands that need Read Program Output (MEMPROF-147), each with arguments that name something which there can be.
pub(crate) const READING: [(&str, Arguments<'static>); 65] = [
    ("memory-profiler.begin-rename", &[("snapshot", "1")]),
    ("memory-profiler.cancel-rename", &[]),
    ("memory-profiler.choose-snapshot", &[("snapshot", "1")]),
    ("memory-profiler.clear-comparison", &[]),
    ("memory-profiler.compare", &[]),
    ("memory-profiler.filter", &[("text", "a")]),
    ("memory-profiler.go-to-source", &[("row", "type-2")]),
    ("memory-profiler.open-object", &[("row", "object-2")]),
    ("memory-profiler.open-snapshot", &[("snapshot", "1")]),
    ("memory-profiler.open-type", &[("row", "type-2")]),
    ("memory-profiler.rename-snapshot", &[("snapshot", "1"), ("name", "renamed")]),
    ("memory-profiler.select-row", &[("row", "type-2")]),
    ("memory-profiler.show-comparison", &[]),
    ("memory-profiler.show-left-out", &[("stretch", "shared")]),
    ("memory-profiler.show-objects", &[]),
    ("memory-profiler.show-types", &[]),
    ("memory-profiler.show-what-holds-it", &[]),
    ("memory-profiler.sort", &[("column", "bytes"), ("direction", "up")]),
    ("memory-profiler.back", &[]),
    ("memory-profiler.forward", &[]),
    ("memory-profiler.open-block", &[("block", "2")]),
    ("memory-profiler.show-overview", &[]),
    ("memory-profiler.show-generations", &[]),
    ("memory-profiler.show-refers-to", &[]),
    ("memory-profiler.show-referred-to-by", &[]),
    ("memory-profiler.show-paths", &[]),
    ("memory-profiler.show-merged-paths", &[]),
    ("memory-profiler.open-retained", &[("row", "type-2")]),
    ("memory-profiler.open-generation", &[("row", "generation-2")]),
    ("memory-profiler.open-waiting-for-finalizer", &[]),
    ("memory-profiler.open-pinned-objects", &[]),
    ("memory-profiler.toggle-row", &[("row", "group-0")]),
    ("memory-profiler.next-path", &[]),
    ("memory-profiler.previous-path", &[]),
    ("memory-profiler.group-types", &[("grouping", "namespace")]),
    ("memory-profiler.filter-kind", &[("kind", "arrays"), ("mode", "only")]),
    ("memory-profiler.use-regular-expressions", &[]),
    ("memory-profiler.open-grouping-menu", &[]),
    ("memory-profiler.open-kinds-menu", &[]),
    ("memory-profiler.open-taking-menu", &[]),
    ("memory-profiler.open-not-held", &[]),
    ("memory-profiler.close-menu", &[]),
    ("memory-profiler.show-session", &[]),
    ("memory-profiler.zoom-in-graph", &[("time", "10")]),
    ("memory-profiler.zoom-out-graph", &[("time", "10")]),
    ("memory-profiler.show-stretch", &[("start", "0"), ("end", "10")]),
    ("memory-profiler.follow-graph", &[]),
    ("memory-profiler.show-whole-time", &[]),
    ("memory-profiler.point-in-graph", &[("time", "10")]),
    ("memory-profiler.toggle-unmanaged-memory", &[]),
    ("memory-profiler.show-allocations", &[("start", "0"), ("end", "10")]),
    ("memory-profiler.show-allocations-by", &[("view", "types")]),
    ("memory-profiler.toggle-allocation-part", &[("row", "part-type-0")]),
    ("memory-profiler.select-stretch", &[("start", "0"), ("end", "10")]),
    ("memory-profiler.select-allocation-row", &[("number", "0")]),
    ("memory-profiler.toggle-allocation-row", &[("number", "0"), ("list", "beside")]),
    ("memory-profiler.toggle-allocation-bars", &[]),
    ("memory-profiler.set-allocation-middle", &[("number", "0")]),
    ("memory-profiler.close-allocations", &[]),
    // The same commands with arguments that name nothing which there is.
    ("memory-profiler.open-block", &[("block", "424242")]),
    ("memory-profiler.open-retained", &[("row", "object-424242")]),
    ("memory-profiler.open-generation", &[("row", "generation-424242")]),
    ("memory-profiler.toggle-row", &[("row", "node-424242")]),
    ("memory-profiler.open-snapshot", &[("snapshot", "424242")]),
    ("memory-profiler.select-row", &[("row", "type-424242")]),
];

/// The commands that need Run Programs (MEMPROF-147), each with arguments that name something which there can be.
pub(crate) const RUNNING: [(&str, Arguments<'static>); 14] = [
    ("memory-profiler.attach", &[("process", SECRET_PROCESS)]),
    ("memory-profiler.cancel-condition", &[]),
    ("memory-profiler.cancel-snapshot", &[("snapshot", "1")]),
    ("memory-profiler.collect-garbage", &[]),
    ("memory-profiler.detach", &[]),
    ("memory-profiler.end-program", &[]),
    ("memory-profiler.record-allocations", &[]),
    ("memory-profiler.set-condition", &[("condition", "minutes"), ("text", "5")]),
    ("memory-profiler.snapshot-on-condition", &[]),
    ("memory-profiler.start-condition", &[("minutes", "5")]),
    ("memory-profiler.stop-condition", &[]),
    ("memory-profiler.stop-recording-allocations", &[]),
    ("memory-profiler.take-snapshot", &[]),
    ("memory-profiler.take-snapshot-with-contents", &[]),
];

/// Returns the small heap with the types and the static field called `types` and `field`, and with one object more of the type of the array, which has `size`
/// bytes and which that field holds.
pub(crate) fn heap_named(types: [&str; 4], field: &str, address: u64, size: u64) -> Vec<FakeHeapStep> {
    let (object, type_id) = (ObjectAddress::new(address), RuntimeTypeId::new(0x12));
    let renamed = FakeHeapStep::small_heap().into_iter().map(|step| {
        if let FakeHeapStep::Types(told) = step {
            let named = told.into_iter().zip(types).map(|(one, name)| ToldType { name: name.to_owned(), ..one });
            return FakeHeapStep::Types(named.collect());
        }
        if matches!(step, FakeHeapStep::StaticFields(_)) {
            return FakeHeapStep::StaticFields(vec![ToldStaticField { object, type_id, name: field.to_owned(), is_of_thread: false }]);
        }
        step
    });
    let mut steps: Vec<FakeHeapStep> = renamed.collect();
    let end = steps.iter().position(FakeHeapStep::is_collection_end).unwrap_or(steps.len());
    steps.insert(end, FakeHeapStep::Objects(2, vec![ToldObject { address: object, size, type_id, reference_count: 0 }]));
    steps
}

/// Returns a computer on which the program with [`SECRETS`] runs.
pub(crate) fn secret_program() -> FakeMemoryProfiler {
    let types = ["System.Collections.Generic.List`1[Burrow.Quoll]", "Burrow.QuollAction", "Burrow.Numbat[]", "Burrow.OpenEchidna"];
    computer_with(47_113, "Wombat.Payroll", &heap_named(types, "s_echidna", 0xBE_EF00, 7_654_321))
}

/// Returns a computer on which only the program `name` with the number `process` runs, whose runtime tells `steps`.
pub(crate) fn computer_with(process: u32, name: &str, steps: &[FakeHeapStep]) -> FakeMemoryProfiler {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(process, name, FakeHeapRuntime::telling(steps));
    computer
}

/// Returns whether `text` holds one of [`SECRETS`], whatever its capitals.
pub(crate) fn tells_a_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    SECRETS.iter().any(|secret| lower.contains(secret))
}

/// Returns the message with which `outcome` says that the command failed, or an empty text for every other outcome.
pub(crate) fn failure(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// Returns the first characters of `text` for a message.
pub(crate) fn beginning_of(text: &str) -> String {
    text.chars().take(300).collect()
}

/// Returns what `one` and `other` hold where they begin to differ, for a message.
pub(crate) fn difference(one: &Value, other: &Value) -> String {
    let [first, second] = [one, other].map(|value| value.to_string().chars().collect::<Vec<char>>());
    let start = first.iter().zip(&second).take_while(|(left, right)| left == right).count().saturating_sub(40);
    let part = |text: &[char]| text.iter().skip(start).take(120).collect::<String>();
    format!("...{}...\n  and: ...{}...", part(&first), part(&second))
}

/// Returns whether `value` is what an agent without Read Program Output reads in place of a state: the one field `withheld`, which names the permission.
pub(crate) fn is_withheld(value: &Value) -> bool {
    let words = value.get("withheld").and_then(Value::as_str);
    value.as_object().is_some_and(|fields| fields.len() == 1) && words.is_some_and(|text| text.contains(READ_PROGRAM_OUTPUT.name))
}

impl ProfilerShell {
    /// Opens the document as a person, attaches to the one program `process` and takes a snapshot of it, which is opened.
    pub(crate) fn look_at(&self, process: &str) {
        self.open_with_programs(1);
        self.run("memory-profiler.attach", &[("process", process)]);
        self.run("memory-profiler.take-snapshot", &[]);
        self.settle();
        self.open_snapshot(0);
    }

    /// Runs the command `id` with the arguments `pairs` as an agent for whom exactly `permissions` are on, and lets everything it started on this thread come
    /// to its end.
    pub(crate) fn run_as_an_agent(&self, permissions: &[&'static str], id: &'static str, pairs: Arguments<'_>) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let outcome = self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
        });
        self.context.run_until_parked();
        outcome
    }

    /// Returns the state `state` as a person has it.
    pub(crate) fn whole_state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state `state` as an agent reads it for whom exactly `permissions` are on.
    pub(crate) fn state_for_an_agent(&self, permissions: &[&'static str], state: &str) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let read = |app: &mut _| CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| StateRegistry::read(agent_app, state));
        self.context.update(read).unwrap_or_default()
    }

    /// Returns `count` rows of the present table from the one at `start` on, as an agent reads them for whom exactly `permissions` are on.
    pub(crate) fn rows_for_an_agent(&self, permissions: &[&'static str], start: usize, count: usize) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let part = StatePart::new(Some(start), Some(count));
        let read = |app: &mut _| CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| StateRegistry::read_part(agent_app, ROWS, part));
        self.context.update(read).unwrap_or_default()
    }

    /// Returns every registered state with its value as an agent reads it for whom exactly `permissions` are on.
    pub(crate) fn states_for_an_agent(&self, permissions: &[&'static str]) -> Vec<(&'static str, Value)> {
        let all: Vec<&'static str> = self.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        all.into_iter().map(|id| (id, self.state_for_an_agent(permissions, id))).collect()
    }

    /// Returns whether each of the commands `ids` can run right now, as an agent sees it.
    pub(crate) fn enablement_for_an_agent(&self, ids: &[&'static str]) -> Vec<bool> {
        let read = |app: &mut _| ids.iter().map(|id| CommandDispatcher::is_enabled(app, CommandId::new(id))).collect();
        self.context.update(|app| CommandDispatcher::run_for(app, AGENT, read))
    }

    /// Returns the name of every permission there is but those in `missing`.
    pub(crate) fn all_but(&self, missing: &[&str]) -> Vec<&'static str> {
        let all: Vec<&'static str> = self.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect());
        all.into_iter().filter(|name| !missing.contains(name)).collect()
    }

    /// Returns what tells an agent for whom exactly `permissions` are on, without Read Program Output, something of a program or a snapshot: a state with one
    /// of [`SECRETS`], and each of the four states of the feature that is not withheld as a whole.
    pub(crate) fn what_tells(&self, permissions: &[&'static str]) -> Vec<String> {
        let is_telling =
            |id: &str, state: &Value| tells_a_secret(&state.to_string()) || ([PROFILER, ROWS, GRAPH, ALLOCATIONS].contains(&id) && !is_withheld(state));
        let states = self.states_for_an_agent(permissions).into_iter().filter(|(id, state)| is_telling(id, state));
        states.map(|(id, _)| format!("{id} with {} permissions", permissions.len())).collect()
    }

    /// Returns what a refused command must leave as it is, as the person has it: both states of the feature, the open question, the documents and the status
    /// bar.
    pub(crate) fn left_alone(&self) -> Vec<Value> {
        let mut states: Vec<Value> = [PROFILER, "shell.question", "shell.documents", "shell.status-bar"].iter().map(|state| self.whole_state(state)).collect();
        states.push(self.rows(0, 100));
        states
    }

    /// Returns the number and the answers of the open question, as the command that answers it takes them.
    pub(crate) fn question_number(&self) -> String {
        self.whole_state("shell.question").get("id").map_or_default(Value::to_string)
    }
}
