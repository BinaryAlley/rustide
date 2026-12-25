//! Tests for the files behind an exception that code without a source threw, when an agent let the program run or reads what came of it
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-081, DEBUGRUN-117, DEBUGRUN-126 and DEBUGRUN-127; MCPOPTIONS-054; MCPOPTIONS-059), written from the
//! specification by a session that knows no implementation.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    READ_PROGRAM_OUTPUT, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{CallStackLimitsShell, FRAMES, WINDOW, frames_in, tells_of_a_hidden_frame},
    debug_limits_shell::{AGENT, OUTSIDE, OUTSIDE_LINE},
    exception_limits_shell::{EXCEPTION, beginning_of, restart_as_an_agent, stop_and_allow_agents, throw, thrown},
};

/// The word in the text of the file in a folder that is closed to agents, which nothing else in the tests has.
const CLOSED_WORD: &str = "thylacine";

/// The name of the file in a folder that is closed to agents.
const CLOSED_FILE: &str = "Vault.cs";

/// The places of the files that an agent may not use, each with the name of its file: outside its folders by its path, through a link and by a way out of the
/// solution's folder, and in the two folders of the solution that are closed to agents.
const PLACES: [(&str, &str); 5] = [
    ("elsewhere/Zebra.cs", OUTSIDE),
    ("work/link/Zebra.cs", OUTSIDE),
    ("work/../elsewhere/Zebra.cs", OUTSIDE),
    ("work/.rt/Vault.cs", CLOSED_FILE),
    ("work/.git/Vault.cs", CLOSED_FILE),
];

/// Creates the link and the files that [`PLACES`] names.
///
/// # Errors
///
/// Returns why one of them could not be created.
fn create_places(paused: &CallStackLimitsShell) -> Result<(), String> {
    paused.turn_link("elsewhere")?;
    for folder in ["work/.rt", "work/.git"] {
        let path = paused.shell.path(folder);
        let text = format!("class Vault\n{{\n    void Open()\n    {{\n        {CLOSED_WORD}();\n    }}\n}}\n");
        fs::create_dir_all(&path).and_then(|()| fs::write(path.join(CLOSED_FILE), text)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Returns the frames of a program in which code without a source threw: that code, the code in the file at `place` that called it, and code in the solution's
/// folder.
fn frames_behind(paused: &CallStackLimitsShell, place: &str) -> Vec<Value> {
    let line = if place.ends_with(OUTSIDE) { OUTSIDE_LINE } else { 5 };
    let external = json!({"id": 10, "name": "System.Number.Throw()", "line": 0, "column": 0});
    vec![external, paused.frame("Walrus.Dive()", place, line), paused.frame("Harbor.Main()", "work/Quay.cs", 1)]
}

/// Lets the program of `paused` pause at an exception that code without a source threw, called from the file at `place`, with a stack trace that names no file.
///
/// # Errors
///
/// Returns that the person is not told of the exception.
fn throw_behind(paused: &CallStackLimitsShell, place: &str) -> Result<(), String> {
    paused.shell.fake_adapter.set_frames(frames_behind(paused, place));
    throw(paused, thrown("unhandled", "no number", "   at System.Number.Throw()"))
}

/// Returns the states that tell an agent for whom exactly `permissions` are on something of the text of the closed file, or, when `is_outside`, of the frame
/// whose file is outside its folders.
fn what_tells(paused: &CallStackLimitsShell, permissions: &[&'static str], is_outside: bool) -> Vec<String> {
    let is_telling = |state: &Value| state.to_string().to_lowercase().contains(CLOSED_WORD) || (is_outside && tells_of_a_hidden_frame(state));
    let states = paused.states_for_an_agent(permissions).into_iter().filter(|(_, state)| is_telling(state));
    states.map(|(id, state)| format!("{id} with {} permissions: {}", permissions.len(), beginning_of(&state.to_string()))).collect()
}

/// Covers DEBUGRUN-126 and DEBUGRUN-081 with DEBUGRUN-117, MCPOPTIONS-054 and MCPOPTIONS-059: an agent started the program, and code without a source throws.
/// The code that called it lies in a file that the agent may not use. The file is not opened, neither at the pause nor when the agent then shows the window
/// and works with it, and no state names a place outside its folders or tells the text of a closed file. The pause itself is as every other one.
#[test]
fn pause_when_an_agent_started_the_program_should_open_and_name_no_file_that_is_closed_to_the_agent() {
    let mut wrong = Vec::new();
    for (place, file) in PLACES {
        // Arrange
        let paused = CallStackLimitsShell::new().and_then(restart_as_an_agent).expect("the agent starts the program");
        create_places(&paused).expect("the files can be created");
        let every_permission = paused.shell.every_permission();
        let is_outside = file == OUTSIDE;
        let mut look = |step: &str| {
            if paused.shell.open_files().iter().any(|open| open == file) {
                wrong.push(format!("{place}, {step}: the file is open"));
            }
            for permissions in [&[][..], &every_permission] {
                wrong.extend(what_tells(&paused, permissions, is_outside).into_iter().map(|told| format!("{place}, {step}: {told}")));
            }
        };

        // Act
        throw_behind(&paused, place).expect("the program pauses");
        look("at the pause");
        for id in ["exception-window.close", "exception-window.show", "exception-window.toggle-settings", "debug.show-next-statement"] {
            let outcome = paused.shell.run_as_an_agent(&every_permission, id, &[]);
            look(id);
            assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{place}, {id}: {outcome:?}");
        }

        // Assert
        let session = paused.shell.state("debug.session");
        assert_eq!((session.get("state"), session.get("pauseReason")), (Some(&json!("paused")), Some(&json!("exception"))), "{place}");
        assert_eq!(paused.read_as(AGENT, &[READ_PROGRAM_OUTPUT.name], EXCEPTION).get("type"), Some(&json!("Burrow.NumbatException")), "{place}");
    }
    assert!(wrong.is_empty(), "files that an agent may not use:\n{}", wrong.join("\n"));
}

/// Covers MCPOPTIONS-066 with MCPOPTIONS-041 and MCPOPTIONS-043: an agent runs Start while it may run programs, and the user switches that off, or MCP itself,
/// before the program starts. No debugger starts, there is no session, and the status bar, which the agent reads, says why.
#[test]
fn start_when_running_programs_is_switched_off_before_the_program_starts_should_start_nothing_and_tell_the_agent() {
    for (is_mcp, reason) in [(false, RUN_PROGRAMS.name), (true, "MCP was switched off meanwhile")] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        stop_and_allow_agents(&paused).expect("the session ends");
        let starts = paused.shell.fake_adapter.start_count();

        // Act
        let outcome = paused.shell.start_for(AGENT, &[RUN_PROGRAMS.name], "debug.start", &[]);
        paused.shell.context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]) });
        let is_told = paused.wait_until(|waiting| waiting.status_for_an_agent().contains("This did not run."));
        paused.shell.settle();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{reason}: {outcome:?}");
        assert_eq!(paused.shell.fake_adapter.start_count(), starts, "{reason}: a debugger was started");
        assert_eq!(paused.shell.state("debug.session").get("state"), Some(&json!("stopped")), "{reason}");
        assert!(is_told && paused.status_for_an_agent().contains(reason), "{reason}: {}", paused.status_for_an_agent());
    }
}

/// Covers DEBUGRUN-126 and DEBUGRUN-081 with MCPOPTIONS-055: in the session that an agent started, the agent itself lets the program run on to the exception,
/// after a pause in a file that it may use. The file that it may not use is not opened.
#[test]
fn pause_when_an_agent_let_its_program_go_on_should_not_open_a_file_that_is_closed_to_the_agent() {
    let mut opened = Vec::new();
    for (place, file) in PLACES {
        // Arrange
        let paused = CallStackLimitsShell::new().and_then(restart_as_an_agent).expect("the agent starts the program");
        create_places(&paused).expect("the files can be created");
        paused.pause_in(vec![paused.frame("Harbor.Main()", "work/Pier.cs", 6)]).expect("the program pauses");

        // Act
        let going_on = paused.shell.run_as_an_agent(&[RUN_PROGRAMS.name], "debug.continue", &[]);
        let runs = paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("running")));
        throw_behind(&paused, place).expect("the program pauses");

        // Assert
        assert_eq!((going_on, runs), (CommandOutcome::Completed, true), "{place}");
        opened.extend(paused.shell.open_files().into_iter().filter(|open| open == file).map(|_| place));
    }
    assert!(opened.is_empty(), "closed files that were opened for the agent: {opened:?}");
}

/// Covers DEBUGRUN-126 and DEBUGRUN-081: in the session that an agent started, a person lets the program run on to the exception. The file of the code that
/// called what threw is opened for the person, wherever it lies.
#[test]
fn pause_when_a_person_let_the_program_of_an_agent_go_on_should_open_the_file_for_the_person() {
    for (place, file) in [("elsewhere/Zebra.cs", OUTSIDE), ("work/.rt/Vault.cs", CLOSED_FILE)] {
        // Arrange
        let paused = CallStackLimitsShell::new().and_then(restart_as_an_agent).expect("the agent starts the program");
        create_places(&paused).expect("the files can be created");
        paused.pause_in(vec![paused.frame("Harbor.Main()", "work/Pier.cs", 6)]).expect("the program pauses");

        // Act
        paused.shell.run_as_a_person("debug.continue", &[]);
        let runs = paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("running")));
        throw_behind(&paused, place).expect("the program pauses");
        let is_open = paused.wait_until(|waiting| waiting.shell.active_file() == file);

        // Assert
        assert_eq!((runs, is_open), (true, true), "{place}: {:?}", paused.shell.open_files());
    }
}

/// Covers DEBUGRUN-117 with DEBUGRUN-126 and MCPOPTIONS-054: in the session of a person the file is opened for the person, and its frame becomes the current
/// one. From the pause on, an agent is not told of a frame outside its folders, and once that is the current one, no other is said to be it. Of a closed file
/// it is told no text, whatever its permissions.
#[test]
fn states_when_a_person_let_the_program_run_should_tell_an_agent_nothing_of_the_place() {
    const STATES: &[&str] = &[EXCEPTION, FRAMES, WINDOW, "debug.next-statement", "debug.session", "shell.status-bar"];
    for (place, file) in PLACES {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        create_places(&paused).expect("the files can be created");
        let watched = paused.watch(STATES);
        let before = paused.pause_count();
        let every_permission = paused.shell.every_permission();
        let is_outside = file == OUTSIDE;

        // Act
        throw_behind(&paused, place).expect("the program pauses");
        let is_open = paused.wait_until(|waiting| waiting.shell.active_file() == file);
        paused.read_watched(&watched);
        let of_permitted = STATES.iter().map(|state| (*state, paused.read_as(AGENT, &every_permission, state)));
        let closed_text = what_tells(&paused, &every_permission, false);

        // Assert
        let mut telling = closed_text;
        for (state, read) in watched.since(before).into_iter().chain(of_permitted) {
            if is_outside && tells_of_a_hidden_frame(&read) {
                telling.push(format!("{state}: {}", beginning_of(&read.to_string())));
            }
        }
        let current: Vec<Value> =
            frames_in(&paused.shell.state_for(AGENT, FRAMES)).into_iter().filter(|frame| frame.get("isCurrent") == Some(&json!(true))).collect();
        assert!(!is_outside || current.is_empty(), "{place}: {current:?}");
        assert!(is_open, "{place}: the person does not see the file: {:?}", paused.shell.open_files());
        assert!(telling.is_empty(), "{place}, what tells an agent something:\n{}", telling.join("\n"));
    }
}

/// Covers DEBUGRUN-127 with DEBUGRUN-117: the stack trace of an exception names a file outside the folders of an agent. It is part of what the program says:
/// Copy Details puts it on the clipboard for an agent with Read Program Output alone. Without the permission nothing is copied and no state names the file.
#[test]
fn copy_details_when_the_stack_trace_names_a_file_outside_should_copy_it_only_with_the_permission_to_read() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let trace = format!("   at Burrow.Quoll.Dig() in {}:line {OUTSIDE_LINE}", paused.shell.outside());
    throw(&paused, thrown("unhandled", "no number", &trace)).expect("the program pauses");
    paused.copy_elsewhere("copied before");

    // Act
    let refused = paused.shell.run_as_an_agent(&[], "exception-window.copy-details", &[]);
    let (after_refusal, telling) = (paused.clipboard(), paused.states_telling_of_hidden_frames(&[]));
    let allowed = paused.shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "exception-window.copy-details", &[]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT.name)), "{refused:?}");
    assert_eq!((after_refusal.as_str(), telling), ("copied before", Vec::new()));
    assert_eq!(allowed, CommandOutcome::Completed);
    assert!(paused.clipboard().contains(&trace), "{}", paused.clipboard());
}
