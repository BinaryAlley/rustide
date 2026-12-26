//! The measurements of huge answers in the Immediate window (IMMEDIATE-005).

use std::{
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow, bail};
use gpui::Keystroke;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_immediate_window::register_immediate_window;
use rustide_user_interface::{DebugService, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{DEBUGGER_PATIENCE, EditorShell, begin_session, wait_for_debugger};

/// The state of the window.
const SHEET: &str = "debug.immediate";

/// The keys that move and select in the line that the caret is in.
const KEYS: [&str; 6] = ["end", "left", "home", "right", "shift-end", "ctrl-left"];

/// How often each of [`KEYS`] is pressed.
const KEY_ROUNDS: usize = 20;

/// What was measured, in the times of the UI thread.
pub(crate) struct ImmediateFigures {
    /// The longest piece of work while the answers came.
    pub(crate) longest_work: Duration,
    /// The times from a key to the painted frame, with the caret in a line of an answer that is shown in part.
    pub(crate) keys: Vec<Duration>,
}

/// Runs three inputs with answers of 11 to 15 MB, and then moves the caret in the line of the last one.
pub(crate) fn measure_huge_answers() -> anyhow::Result<ImmediateFigures> {
    let shell = EditorShell::new(None, false)?;
    shell.context.update(|app| register_immediate_window(app, &shell.docking)).map_err(|error| anyhow!("registering the Immediate window: {error}"))?;
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames(vec![json!({"id": 1, "name": "Main", "line": 5, "column": 1, "source": {"name": "Shop.cs", "path": "Shop.cs"}})]);
    let answers =
        [("manyLines", "9999\n".repeat(2_300_000)), ("longLines", format!("{}\n", "9".repeat(1_500)).repeat(9_990)), ("oneLine", "9".repeat(15_000_000))];
    for (name, answer) in &answers {
        fake_adapter.set_values(name, &[answer]);
    }
    begin_session(&shell, &fake_adapter)?;
    let program = fake_adapter.next_program().ok_or_else(|| anyhow!("the debugger was not started"))?;
    program.pause("breakpoint");
    let debugger = shell.context.update(DebugService::global);
    wait_for_debugger(&shell, "pausing the program", |app| debugger.read(app).current_frame().is_some())?;
    shell.run_command("view.immediate", &[])?;
    shell.settle();
    let mut longest_work = Duration::ZERO;
    for (name, _) in &answers {
        longest_work = longest_work.max(run_input(&shell, name)?);
    }
    Ok(ImmediateFigures { longest_work, keys: press_keys(&shell)? })
}

/// Runs the input `name`, and returns the longest piece of work on the UI thread until its answer is in the window.
fn run_input(shell: &EditorShell, name: &str) -> anyhow::Result<Duration> {
    shell.run_command("immediate.set-last-line", &[("text", name)])?;
    shell.run_command("immediate.run-last-line", &[])?;
    let deadline = Instant::now() + DEBUGGER_PATIENCE;
    let mut longest = Duration::ZERO;
    loop {
        // The work in the background comes first and apart, so that the next piece is one of the UI thread.
        while shell.context.dispatcher.tick(true) {}
        let started = Instant::now();
        if shell.context.dispatcher.tick(false) {
            longest = longest.max(started.elapsed());
        } else if sheet(shell).get("isEvaluating") == Some(&Value::Bool(false)) {
            return Ok(longest);
        } else if Instant::now() > deadline {
            bail!("the answer to `{name}` takes too long");
        } else {
            thread::park_timeout(Duration::from_millis(1));
        }
    }
}

/// Moves the caret into the long line above the last one and presses each of [`KEYS`] there, and returns one sample for each time.
fn press_keys(shell: &EditorShell) -> anyhow::Result<Vec<Duration>> {
    // Above the last line are the remark that the line is shown in part, and that line.
    for key in ["shift-up", "shift-up"] {
        press(shell, key)?;
    }
    let mut samples = Vec::with_capacity(KEYS.len().saturating_mul(KEY_ROUNDS));
    for key in KEYS.iter().cycle().take(samples.capacity()) {
        samples.push(press(shell, key)?);
    }
    if sheet(shell).get("lastLine").and_then(Value::as_str) != Some("") {
        bail!("the keys changed the last line instead of moving the caret");
    }
    Ok(samples)
}

/// Presses `key` and returns how long it took until the frame was painted.
fn press(shell: &EditorShell, key: &'static str) -> anyhow::Result<Duration> {
    let keystroke = Keystroke::parse(key).with_context(|| format!("parsing the keystroke {key}"))?;
    let mut context = shell.context.clone();
    let started = Instant::now();
    context.dispatch_keystroke(shell.window_handle, keystroke);
    Ok(started.elapsed())
}

/// Returns the state of the window without its lines.
fn sheet(shell: &EditorShell) -> Value {
    shell.context.read(|app| StateRegistry::read_part(app, SHEET, StatePart::new(Some(0), Some(0)))).unwrap_or_default()
}
