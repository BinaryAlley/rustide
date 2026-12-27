//! Tests for what an agent learns from Diagnostic Tools of places outside the folders that it may use (specs/debugger/diagnostic-tools.md, DIAGTOOLS-148;
//! DEBUGRUN-117; MCPOPTIONS-059), written from the specification by a session that knows no implementation.

use std::{cell::RefCell, collections::BTreeSet, fs};

use gpui::{Modifiers, MouseMoveEvent, point};
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentConnections, AgentFolders, CommandDispatcher, FolderPlace, READ_PROGRAM_OUTPUT, StateRegistry};
use serde_json::{Value, json};

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, MISSING, OUTSIDE, OUTSIDE_LINE, failure, holds_number, is_done};

/// The state with the events.
const EVENTS: &str = "debug.diagnostic-events";

/// The state of the window.
const WINDOW: &str = "diagnostic-tools.window";

/// The states of Diagnostic Tools.
const STATES: [&str; 3] = [EVENTS, WINDOW, "debug.diagnostic-tools"];

/// The words that only a place outside the folders of an agent has: in the name of its code, of its files and of their folder.
const HIDDEN_WORDS: [&str; 4] = ["walrus", "zebra", "okapi", "elsewhere"];

/// The fields of an event that say when it was and which, and nothing of its place.
const OWN_FIELDS: [&str; 5] = ["id", "time", "duration", "thread", "isSelected"];

/// A session whose program has paused in the solution's folder at first, and then after a step at another place.
struct SteppedProgram {
    /// The workbench.
    shell: DebugLimitsShell,
    /// The program that is debugged.
    _program: FakeDebuggedProgram,
}

impl SteppedProgram {
    /// Opens the workbench with the program paused at line 6 of the file in the solution's folder.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    fn new() -> Result<Self, String> {
        let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint")?;
        Ok(Self { shell, _program: program })
    }

    /// Makes the folder `link` of the solution's folder lead to the folder at `place` below the folder of both folders, wherever it has led before.
    ///
    /// # Errors
    ///
    /// Returns why it could not be linked.
    fn turn_link(&self, place: &str) -> Result<(), String> {
        let link = self.shell.path("work/link");
        if fs::symlink_metadata(&link).is_ok() {
            fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).map_err(|error| error.to_string())?;
        }
        link_folder(&self.shell.path(place), &link).map_err(|error| error.to_string())
    }

    /// Creates the folder `work/inner` in the solution's folder, with a file that is called like the one outside.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    fn create_inner_folder(&self) -> Result<(), String> {
        let inner = self.shell.path("work/inner");
        fs::create_dir_all(&inner).and_then(|()| fs::write(inner.join(OUTSIDE), "class Inner;\n")).map_err(|error| error.to_string())
    }

    /// Lets the person step, so that the program pauses at `line` of the file that the debugger names `path`, or in code of which it names none. Waits until
    /// the person has the event, with its place when there is one. Returns what an agent for whom exactly `permissions` are on has read of the events on the
    /// way.
    ///
    /// # Errors
    ///
    /// Returns that the event does not come.
    fn step_to(&self, path: Option<&str>, line: u64, permissions: &[&'static str]) -> Result<Vec<Value>, String> {
        let before = self.event_count();
        let source = path.map(|told| json!({"name": "a name", "path": told}));
        let line = if source.is_some() { line } else { 0 };
        self.shell.fake_adapter.set_frames(vec![json!({"id": 10, "name": "Walrus.Dive()", "line": line, "column": 1, "source": source})]);
        self.shell.run_as_a_person("debug.step-into", &[]);
        let wanted = path.map_or_else(String::new, |_| format!("line {line}"));
        let reads = RefCell::new(Vec::new());
        let has_come = self.shell.wait_until(|_| {
            reads.borrow_mut().push(self.read_as(AGENT, permissions, EVENTS));
            self.event_count() > before && self.last_event_of_the_person().get("event").is_some_and(|title| title.to_string().contains(&wanted))
        });
        self.shell.run_as_a_person("diagnostic-tools.reset-view", &[]);
        reads.borrow_mut().push(self.read_as(AGENT, permissions, EVENTS));
        if has_come { Ok(reads.into_inner()) } else { Err(format!("the event does not come: {}", self.shell.state(EVENTS))) }
    }

    /// Returns how many events there are, whatever is selected.
    fn event_count(&self) -> usize {
        self.shell.run_as_a_person("diagnostic-tools.reset-view", &[]);
        events_in(&self.shell.state(EVENTS)).len()
    }

    /// Returns the newest event as the person has it.
    fn last_event_of_the_person(&self) -> Value {
        events_in(&self.shell.state(EVENTS)).pop().unwrap_or_default()
    }

    /// Returns the value of the state `state` as `origin` reads it while exactly `permissions` are on.
    fn read_as(&self, origin: CommandOrigin, permissions: &[&'static str], state: &str) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let read = self
            .shell
            .context
            .update(|app| CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| StateRegistry::read(origin_app, state)));
        read.unwrap_or_default()
    }

    /// Returns the states of Diagnostic Tools in which an agent for whom exactly `permissions` are on reads something of a place outside, each with its value.
    fn states_telling(&self, permissions: &[&'static str]) -> Vec<String> {
        let read = STATES.map(|state| (state, self.read_as(AGENT, permissions, state)));
        read.into_iter().filter(|(_, value)| tells_of_a_hidden_place(value)).map(|(state, value)| format!("{state}: {value}")).collect()
    }

    /// Returns what an agent is answered that selects the newest event and goes to its source, and whether a document was opened by it.
    fn go_to_source(&self) -> (CommandOutcome, bool) {
        let number = self.last_event_of_the_person().get("id").map_or_default(Value::to_string);
        self.shell.run_as_an_agent(&[], "diagnostic-tools.select-event", &[("event", &number)]);
        let before = (self.shell.open_files(), self.shell.active_file());
        let outcome = self.shell.run_as_an_agent(&[], "diagnostic-tools.go-to-source", &[]);
        (outcome, (self.shell.open_files(), self.shell.active_file()) != before)
    }
}

/// Returns the events that `state` holds.
fn events_in(state: &Value) -> Vec<Value> {
    state.get("events").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns `event` without the fields that say when it was and which.
fn without_own_fields(event: &Value) -> Value {
    let mut rest = event.clone();
    if let Some(fields) = rest.as_object_mut() {
        fields.retain(|name, _| !OWN_FIELDS.contains(&name.as_str()));
    }
    rest
}

/// Returns whether `value` holds one of [`HIDDEN_WORDS`], whatever its capitals, or [`OUTSIDE_LINE`], as a number or as a word of a text.
fn tells_of_a_hidden_place(value: &Value) -> bool {
    let text = value.to_string().to_lowercase();
    let line = OUTSIDE_LINE.to_string();
    let has_line = holds_number(value, OUTSIDE_LINE) || text.split(|character: char| !character.is_alphanumeric()).any(|word| word == line);
    has_line || HIDDEN_WORDS.iter().any(|word| text.contains(word))
}

/// Returns the paths below the folder of both folders that lead outside of the folders of an agent: by its path, through a link, by a way out of the
/// solution's folder, and to a file that is gone.
fn places_outside() -> [String; 4] {
    ["elsewhere/Zebra.cs".to_owned(), "work/link/Zebra.cs".to_owned(), "work/../elsewhere/Zebra.cs".to_owned(), format!("elsewhere/{MISSING}")]
}

/// Covers DIAGTOOLS-148 with DEBUGRUN-117: the program pauses outside the folders of an agent. From the pause on, before it is known where the path leads and
/// afterwards, the agent gets the event as one of which the debugger told no place, whatever is allowed, and the event of the pause inside as it is. No state
/// of Diagnostic Tools tells of the place, also after the person has selected the event. The person sees the place.
#[test]
fn events_when_a_pause_is_outside_should_be_told_to_an_agent_as_one_without_a_place() {
    // Arrange
    let placeless = SteppedProgram::new().expect("the program pauses");
    placeless.step_to(None, 0, &[]).expect("the program pauses");
    let expected = events_in(&placeless.shell.state_for(AGENT, EVENTS)).last().map(without_own_fields);
    let mut told = Vec::new();

    for place in places_outside() {
        let stepped = SteppedProgram::new().expect("the program pauses");
        stepped.turn_link("elsewhere").expect("the folder can be linked");
        let every_permission = stepped.shell.every_permission();
        for permissions in [&[][..], &every_permission] {
            // Act
            let reads = stepped.step_to(Some(&stepped.shell.argument(&place)), OUTSIDE_LINE, permissions).expect("the program pauses");
            let of_agent = events_in(&stepped.read_as(AGENT, permissions, EVENTS));
            let number = stepped.last_event_of_the_person().get("id").map_or_default(Value::to_string);
            stepped.shell.run_as_a_person("diagnostic-tools.select-event", &[("event", &number)]);

            // Assert
            let case = format!("{place} with {} permissions", permissions.len());
            told.extend(reads.iter().find(|read| tells_of_a_hidden_place(read)).map(|read| format!("{case}, while the pause came: {read}")));
            told.extend(stepped.states_telling(permissions).into_iter().map(|state| format!("{case}, once selected: {state}")));
            let newest = of_agent.last().map(without_own_fields);
            if newest != expected {
                told.push(format!("{case}: {newest:?} in place of {expected:?}"));
            }
            let first = of_agent.first().and_then(|event| event.get("event")).cloned();
            assert_eq!(first, Some(json!("Breakpoint: Pier.cs line 6")), "{case}");
            assert!(stepped.last_event_of_the_person().to_string().contains(&OUTSIDE_LINE.to_string()), "{case}");
        }
    }
    assert!(expected.is_some(), "{}", placeless.shell.state_for(AGENT, EVENTS));
    assert!(told.is_empty(), "what tells an agent of the place:\n{}", told.join("\n"));
}

/// Covers DIAGTOOLS-148 (what is searched for is not looked for in them, neither in the list nor in its number): with Read Program Output an agent reads what a
/// search finds. The file and the line of a place outside are found for the person and not for the agent, whoever searches; those of a place inside are found
/// for both.
#[test]
fn search_events_when_the_text_is_in_a_place_outside_should_find_nothing_for_an_agent() {
    // Arrange
    let stepped = SteppedProgram::new().expect("the program pauses");
    stepped.step_to(Some(&stepped.shell.outside()), OUTSIDE_LINE, &[]).expect("the program pauses");
    let reading = [READ_PROGRAM_OUTPUT.name];
    let found = |state: &Value| (events_in(state).len(), state.get("eventCount").and_then(Value::as_u64));
    let mut wrong = Vec::new();
    let line_outside = format!("line {OUTSIDE_LINE}");

    for (text, of_person, of_agent) in [("zebra", 1, 0), (line_outside.as_str(), 1, 0), ("pier", 1, 1), ("line 6", 1, 1)] {
        for is_agent in [false, true] {
            // Act
            let pairs = [("text", text)];
            let outcome = if is_agent {
                stepped.shell.run_as_an_agent(&reading, "diagnostic-tools.search-events", &pairs)
            } else {
                stepped.shell.run_as_a_person("diagnostic-tools.search-events", &pairs)
            };

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{text}, by an agent: {is_agent}");
            assert_eq!(events_in(&stepped.shell.state(EVENTS)).len(), of_person, "{text}, by an agent: {is_agent}");
            let read = stepped.read_as(AGENT, &reading, EVENTS);
            if found(&read) != (of_agent, u64::try_from(of_agent).ok()) {
                wrong.push(format!("{text}, by an agent: {is_agent}: {read}"));
            }
        }
    }
    assert!(wrong.is_empty(), "what a search tells an agent:\n{}", wrong.join("\n"));
}

/// Covers DIAGTOOLS-148 with MCPOPTIONS-059: an agent selects the event of a pause outside its folders and wants to go to its source. It is refused in the
/// words for an event without a place, whichever way the path leads there, and nothing is opened.
#[test]
fn go_to_source_when_the_place_is_outside_should_be_refused_as_for_an_event_without_a_place() {
    // Arrange
    let placeless = SteppedProgram::new().expect("the program pauses");
    placeless.step_to(None, 0, &[]).expect("the program pauses");
    let (expected, _) = placeless.go_to_source();
    let mut wrong = Vec::new();

    for place in places_outside() {
        let stepped = SteppedProgram::new().expect("the program pauses");
        stepped.turn_link("elsewhere").expect("the folder can be linked");
        stepped.step_to(Some(&stepped.shell.argument(&place)), OUTSIDE_LINE, &[]).expect("the program pauses");

        // Act
        let (outcome, has_opened) = stepped.go_to_source();

        // Assert
        if outcome != expected || has_opened {
            wrong.push(format!("{place}: {outcome:?} {:?}, opened: {has_opened}", failure(&outcome)));
        }
    }
    assert!(!failure(&expected).is_empty(), "{expected:?}");
    assert!(wrong.is_empty(), "in place of {:?}:\n{}", failure(&expected), wrong.join("\n"));
}

/// Covers DIAGTOOLS-148 (where the path led when the program paused is kept with the event, links followed): a link led outside at the pause and is turned
/// into the solution's folder afterwards. The event stays one without a place for an agent, and its source is refused. The event of the next pause, for which
/// the link leads inside, is told with its place.
#[test]
fn events_when_a_link_is_turned_after_the_pause_should_be_told_as_it_led_at_the_pause() {
    // Arrange
    let stepped = SteppedProgram::new().expect("the program pauses");
    stepped.create_inner_folder().and_then(|()| stepped.turn_link("elsewhere")).expect("the folder can be linked");
    let path = stepped.shell.argument("work/link/Zebra.cs");
    stepped.step_to(Some(&path), OUTSIDE_LINE, &[]).expect("the program pauses");

    // Act
    stepped.turn_link("work/inner").expect("the link can be turned");
    let after_turning = stepped.shell.state_for(AGENT, EVENTS);
    let (outcome, has_opened) = stepped.go_to_source();
    stepped.step_to(Some(&path), 1, &[]).expect("the program pauses");
    let is_told = stepped.shell.wait_until(|waiting| events_in(&waiting.state_for(AGENT, EVENTS)).last().is_some_and(is_line_one));
    let at_the_end = events_in(&stepped.shell.state_for(AGENT, EVENTS));

    // Assert
    assert!(is_told, "the place inside is not told: {at_the_end:?}");
    assert!(!tells_of_a_hidden_place(&after_turning), "{after_turning}");
    assert!(!is_done(&outcome) && !has_opened, "{outcome:?}");
    let earlier = at_the_end.len().checked_sub(2).and_then(|index| at_the_end.get(index));
    assert!(earlier.is_some_and(|event| !tells_of_a_hidden_place(event)), "{earlier:?}");
}

/// Returns whether `event` tells the first line of the file that is called like the one outside, and that there is a source.
fn is_line_one(event: &Value) -> bool {
    event.get("event").and_then(Value::as_str).is_some_and(|title| title.ends_with("Zebra.cs line 1")) && event.get("hasSource") == Some(&json!(true))
}

/// Covers DIAGTOOLS-148 with MCPOPTIONS-059: the folders belong to the connection of an agent. The one that was given the folder outside is told the place,
/// another is not, and neither is once the first connection has ended.
#[test]
fn events_when_a_connection_was_given_a_folder_should_tell_the_place_to_it_alone_and_until_it_ends() {
    // Arrange
    let stepped = SteppedProgram::new().expect("the program pauses");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(stepped.shell.path("elsewhere")).follow();
    stepped.shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let read = |origin| stepped.shell.state_for(origin, EVENTS);

    // Act
    stepped.step_to(Some(&stepped.shell.outside()), OUTSIDE_LINE, &[]).expect("the program pauses");
    let is_told = stepped.shell.wait_until(|waiting| waiting.state_for(given, EVENTS).to_string().contains(&format!("Zebra.cs line {OUTSIDE_LINE}")));
    let of_other = read(other);
    stepped.shell.context.update(|app| AgentConnections::end(app, AgentConnectionId::new(1)));
    let afterwards = read(given);

    // Assert
    assert!(is_told, "{}", read(given));
    assert!(!tells_of_a_hidden_place(&of_other), "{of_other}");
    assert!(!tells_of_a_hidden_place(&afterwards), "{afterwards}");
}

/// Covers DIAGTOOLS-148 with DIAGTOOLS-051: the person has the pointer over the bar that ended outside the folders of an agent. The box beside it names the
/// place for the person, and in the state of the window nothing of it for the agent.
#[test]
fn window_when_the_pointer_is_over_a_bar_that_ended_outside_should_not_tell_an_agent_the_place() {
    // Arrange
    let stepped = SteppedProgram::new().expect("the program pauses");
    let mut window = stepped.shell.open_window().expect("the main window opens");
    stepped.shell.run_as_a_person("view.diagnostic-tools", &[]);
    stepped.step_to(Some(&stepped.shell.outside()), OUTSIDE_LINE, &[]).expect("the program pauses");
    let number = stepped.last_event_of_the_person().get("id").map_or_default(Value::to_string);
    stepped.shell.run_as_a_person("diagnostic-tools.select-stretch", &[("event", &number)]);
    stepped.shell.run_as_a_person("diagnostic-tools.zoom-to-selection", &[]);
    window.run_until_parked();
    let track = window.debug_bounds("diagnostic-tools-graph-events").expect("the track is drawn");

    // Act
    let mut told = Vec::new();
    let mut is_shown = false;
    for step in 1..20_u8 {
        let position = point(track.left() + track.size.width * (f32::from(step) / 20.0), track.center().y);
        window.simulate_event(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::none() });
        window.run_until_parked();
        is_shown |= stepped.shell.state(WINDOW).get("box").is_some_and(|shown| shown.to_string().contains(&format!("Zebra.cs line {OUTSIDE_LINE}")));
        told.extend(stepped.states_telling(&[]));
    }

    // Assert
    assert!(is_shown, "the person has no box with the place: {}", stepped.shell.state(WINDOW));
    assert!(told.is_empty(), "what tells an agent of the place:\n{}", told.first().map_or("", String::as_str));
}
