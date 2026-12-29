//! [`CallStackLimitsShell`]: a workbench whose debugged program is paused in calls that the test gives, for the tests of what an agent learns from the Call Stack
//! and of what a hostile debugger can do to it.

use std::{cell::RefCell, collections::BTreeSet, fs, rc::Rc};

use gpui::{App, ClipboardItem, Subscription};
use rustide_commands::{CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, DebugService, StateRegistry};
use serde_json::{Value, json};

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, OUTSIDE, OUTSIDE_LINE, holds_number, is_of_the_clipboard, read_whole};

/// The state with the frames.
pub(crate) const FRAMES: &str = "debug.call-stack";

/// The state of the window.
pub(crate) const WINDOW: &str = "call-stack.window";

/// The command that makes a frame the current one.
pub(crate) const SET_CURRENT: &str = "debug.set-current-frame";

/// The command that selects a row.
pub(crate) const SELECT_ROW: &str = "call-stack.select-row";

/// The command that copies the selected rows.
pub(crate) const COPY: &str = "call-stack.copy";

/// The command that makes the frame of the selected row the current one.
pub(crate) const SWITCH: &str = "call-stack.switch-to-frame";

/// The words that only a frame outside the folders of an agent has: in its name and its module, in the name of its file, and in the folder of that.
pub(crate) const HIDDEN_WORDS: [&str; 3] = ["walrus", "zebra", "elsewhere"];

/// The values that were read of some states, each with how often the program had paused by then and with its state.
type StateReads = RefCell<Vec<(u64, &'static str, Value)>>;

/// What an agent has read of some states at many moments.
pub(crate) struct WatchedStates {
    /// The states that are read.
    states: &'static [&'static str],
    /// The values that were read, in their order.
    reads: Rc<StateReads>,
    /// What reads them each time that something of the session changes.
    _reading: Subscription,
}

impl WatchedStates {
    /// Returns what was read after the program had paused more than `pause_count` times, each with its state.
    pub(crate) fn since(&self, pause_count: u64) -> Vec<(&'static str, Value)> {
        self.reads.borrow().iter().filter(|(count, ..)| *count > pause_count).map(|(_, state, value)| (*state, value.clone())).collect()
    }
}

/// The workbench with a program that is paused.
pub(crate) struct CallStackLimitsShell {
    /// The workbench.
    pub(crate) shell: DebugLimitsShell,
    /// The program that is debugged.
    pub(crate) program: FakeDebuggedProgram,
}

impl CallStackLimitsShell {
    /// Opens the workbench and lets the program pause once in the solution's folder.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn new() -> Result<Self, String> {
        let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint")?;
        Ok(Self { shell, program })
    }

    /// Opens the workbench and lets the program pause in six frames, the newest first: 1 and 6 in the solution's folder, 4 of external code, and outside of the
    /// folders of an agent 2 by its path, 3 through a link in the solution's folder, and 5 with a path that begins in that folder and leaves it. Only those
    /// outside have [`HIDDEN_WORDS`] and the line [`OUTSIDE_LINE`]. Waits until an agent is told of the others.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_in_six_frames() -> Result<Self, String> {
        let paused = Self::new()?;
        paused.shell.link_outside()?;
        paused.pause_in(paused.six_frames())?;
        if paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1, 4, 6]) {
            Ok(paused)
        } else {
            Err(format!("the agent is not told of its frames: {}", paused.shell.state_for(AGENT, FRAMES)))
        }
    }

    /// Returns the frames of [`Self::paused_in_six_frames`].
    pub(crate) fn six_frames(&self) -> Vec<Value> {
        let hidden = |name: &str, place: &str| self.frame(name, place, OUTSIDE_LINE);
        vec![
            self.frame("Harbor.Nail()", "work/Pier.cs", 6),
            hidden("Walrus.Dive()", "elsewhere/Zebra.cs"),
            hidden("Walrus.Swim()", "work/link/Zebra.cs"),
            json!({"id": 10, "name": "Harbor.Start()", "line": 0, "column": 0}),
            hidden("Walrus.Float()", "work/../elsewhere/Zebra.cs"),
            self.frame("Harbor.Main()", "work/Quay.cs", 1),
        ]
    }

    /// Returns a frame as the protocol writes it, at the line `line` of the file at `place` below the folder of both folders.
    pub(crate) fn frame(&self, name: &str, place: &str, line: u64) -> Value {
        frame_at(name, &self.shell.argument(place), line)
    }

    /// Lets the program pause in `frames`, and waits until Rustide has them.
    ///
    /// # Errors
    ///
    /// Returns that they do not come.
    pub(crate) fn pause_in(&self, frames: Vec<Value>) -> Result<(), String> {
        self.shell.fake_adapter.set_frames(frames);
        self.pause()
    }

    /// Lets the program pause, and waits until Rustide has its frames, or the reason why there are none.
    ///
    /// # Errors
    ///
    /// Returns that neither comes.
    pub(crate) fn pause(&self) -> Result<(), String> {
        self.begin_pause()?;
        let has_answer = |state: &Value| ["frames", "reason"].iter().any(|field| state.get(field).is_some());
        if self.wait_until(|waiting| has_answer(&waiting.shell.state(FRAMES))) {
            self.shell.settle();
            Ok(())
        } else {
            Err(format!("no frames come: {}", self.shell.state(FRAMES)))
        }
    }

    /// Lets the program pause, and waits until Rustide knows of it.
    ///
    /// # Errors
    ///
    /// Returns that the pause does not come.
    pub(crate) fn begin_pause(&self) -> Result<(), String> {
        let before = self.pause_count();
        self.program.pause("breakpoint");
        if self.wait_until(|waiting| waiting.pause_count() > before) { Ok(()) } else { Err(format!("no pause: {}", self.shell.state("debug.session"))) }
    }

    /// Returns how often the program has paused so far.
    pub(crate) fn pause_count(&self) -> u64 {
        pauses_in(&self.shell.state("debug.session"))
    }

    /// Makes the folder `link` of the solution's folder lead to the folder at `place` below the folder of both folders, wherever it has led before.
    ///
    /// # Errors
    ///
    /// Returns why it could not be linked.
    pub(crate) fn turn_link(&self, place: &str) -> Result<(), String> {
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
    pub(crate) fn create_inner_folder(&self) -> Result<(), String> {
        let inner = self.shell.path("work/inner");
        fs::create_dir_all(&inner).and_then(|()| fs::write(inner.join(OUTSIDE), "class Inner;\n")).map_err(|error| error.to_string())
    }

    /// Lets an agent without a permission read `states` each time that something of the session changes, for as long as the result is kept.
    pub(crate) fn watch(&self, states: &'static [&'static str]) -> WatchedStates {
        let reads = Rc::default();
        let kept = Rc::clone(&reads);
        let reading = self.shell.context.update(|app| {
            let service = DebugService::global(app);
            app.observe(&service, move |_, app| read_for_an_agent(app, states, &kept))
        });
        WatchedStates { states, reads, _reading: reading }
    }

    /// Reads the states of `watched` once more.
    pub(crate) fn read_watched(&self, watched: &WatchedStates) {
        self.shell.context.update(|app| read_for_an_agent(app, watched.states, &watched.reads));
    }

    /// Waits as [`DebugLimitsShell::wait_until`] does.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        self.shell.wait_until(|_| is_met(self))
    }

    /// Returns the value of the state `state` as `origin` reads it while exactly `permissions` are on.
    pub(crate) fn read_as(&self, origin: CommandOrigin, permissions: &[&'static str], state: &str) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| read_whole(origin_app, state)))
    }

    /// Returns every registered state with its value as an agent reads it while exactly `permissions` are on, but for the history of the clipboard when one of
    /// them is for that.
    pub(crate) fn states_for_an_agent(&self, permissions: &[&'static str]) -> Vec<(&'static str, Value)> {
        let all: Vec<&'static str> = self.shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        all.into_iter().filter(|id| !is_of_the_clipboard(id, permissions)).map(|id| (id, self.read_as(AGENT, permissions, id))).collect()
    }

    /// Returns the states in which an agent for whom exactly `permissions` are on reads one of [`HIDDEN_WORDS`] or [`OUTSIDE_LINE`].
    pub(crate) fn states_telling_of_hidden_frames(&self, permissions: &[&'static str]) -> Vec<&'static str> {
        self.states_for_an_agent(permissions).into_iter().filter(|(_, state)| tells_of_a_hidden_frame(state)).map(|(id, _)| id).collect()
    }

    /// Returns whether each of the commands `ids` can run right now as an agent sees it.
    pub(crate) fn enablement_for_an_agent(&self, ids: &[&'static str]) -> Vec<bool> {
        let read = |app: &mut App| ids.iter().map(|id| CommandDispatcher::is_enabled(app, CommandId::new(id))).collect();
        self.shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, read))
    }

    /// Selects the rows of `frames` as a person, and no others.
    pub(crate) fn select_as_a_person(&self, frames: &[&str]) -> Vec<CommandOutcome> {
        let way = |index: usize| if index == 0 { "only" } else { "toggle" };
        let select = |(index, number): (usize, &&str)| self.shell.run_as_a_person(SELECT_ROW, &[("frame", number), ("selection", way(index))]);
        frames.iter().enumerate().map(select).collect()
    }

    /// Returns what a refused command must leave as it is: what [`DebugLimitsShell::left_alone`] reads, the frames and the window as the person has them, the
    /// clipboard, the status bar and how many requests the debugger got.
    pub(crate) fn left_alone(&self) -> (Vec<Value>, String, usize) {
        let (mut states, _) = self.shell.left_alone();
        states.extend([FRAMES, WINDOW].map(|state| self.shell.state(state)));
        (states, self.clipboard(), self.program.requests().len())
    }

    /// Returns the text of the status bar, as an agent reads it.
    pub(crate) fn status_for_an_agent(&self) -> String {
        self.shell.state_for(AGENT, "shell.status-bar").to_string()
    }

    /// Lets the debugger give the answers that it has held back, and waits until Rustide has read what the program writes after them, so that they have come.
    /// Returns whether that happens.
    pub(crate) fn answer_late(&self) -> bool {
        self.program.answer_late();
        self.program.write("stdout", "written after the late answer\n");
        let has_come = self.wait_until(|waiting| waiting.shell.state("output.text").to_string().contains("written after the late answer"));
        self.shell.settle();
        has_come
    }

    /// Returns the text on the clipboard.
    pub(crate) fn clipboard(&self) -> String {
        self.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Puts `text` on the clipboard, as the person does in another program.
    pub(crate) fn copy_elsewhere(&self, text: &str) {
        self.shell.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }
}

/// Returns how often the program has paused by the state `session` of the session.
fn pauses_in(session: &Value) -> u64 {
    session.get("pauseCount").and_then(Value::as_u64).unwrap_or_default()
}

/// Adds the value of each of `states` as an agent without a permission reads it to `reads`, with how often the program has paused.
fn read_for_an_agent(app: &mut App, states: &[&'static str], reads: &StateReads) {
    let pause_count = pauses_in(&read_whole(app, "debug.session"));
    let values =
        CommandDispatcher::run_for(app, AGENT, |agent_app| states.iter().map(|state| (pause_count, *state, read_whole(agent_app, state))).collect::<Vec<_>>());
    reads.borrow_mut().extend(values);
}

/// Returns a frame as the protocol writes it, at the line `line` of the file that the debugger names `path`.
pub(crate) fn frame_at(name: &str, path: &str, line: u64) -> Value {
    json!({"id": 10, "name": name, "line": line, "column": 1, "endLine": line, "endColumn": 4, "moduleId": "m", "source": {"name": "a name", "path": path}})
}

/// Returns the frames that `state` holds.
pub(crate) fn frames_in(state: &Value) -> Vec<Value> {
    state.get("frames").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the numbers of the frames in `state`.
pub(crate) fn numbers(state: &Value) -> Vec<u64> {
    frames_in(state).iter().filter_map(|frame| frame.get("frame").and_then(Value::as_u64)).collect()
}

/// Returns whether `value` holds one of [`HIDDEN_WORDS`], whatever its capitals, or [`OUTSIDE_LINE`], as a number or as a word of a text.
pub(crate) fn tells_of_a_hidden_frame(value: &Value) -> bool {
    let text = value.to_string().to_lowercase();
    let line = OUTSIDE_LINE.to_string();
    let has_line = holds_number(value, OUTSIDE_LINE) || text.split(|character: char| !character.is_alphanumeric()).any(|word| word == line);
    has_line || HIDDEN_WORDS.iter().any(|word| text.contains(word))
}

/// Returns the first characters of `value` as a text for a message.
pub(crate) fn beginning(value: &Value) -> String {
    value.to_string().chars().take(1_500).collect()
}
