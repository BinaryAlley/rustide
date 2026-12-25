//! Tests for what an agent learns from the Call Stack and may do with it when some of its frames lie outside the folders of the agent
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-112 to DEBUGRUN-118 with DEBUGRUN-081; MCPOPTIONS-059; ADR 0006), written from the specification by a
//! session that knows no implementation.

use std::{cell::RefCell, fs, rc::Rc};

use rustide_automation::{AutomationRequest, answer_request};
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    AgentConnections, AgentFolders, CommandDispatcher, DebugService, FolderPlace, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, StateRegistry,
};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{
        COPY, CallStackLimitsShell, FRAMES, SELECT_ROW, SET_CURRENT, SWITCH, WINDOW, beginning, frame_at, frames_in, numbers, tells_of_a_hidden_frame,
    },
    debug_limits_shell::{AGENT, MISSING, OUTSIDE, OUTSIDE_LINE, failure, whole_spellings},
};

/// What the clipboard holds before an agent does something.
const COPIED_BEFORE: &str = "copied before";

/// The numbers of the frames that an agent is not told of in [`CallStackLimitsShell::paused_in_six_frames`].
const HIDDEN: [&str; 3] = ["2", "3", "5"];

/// The number of a frame that is not there.
const ABSENT: &str = "7";

/// The names and the values of a command's arguments.
type Arguments<'text> = &'text [(&'text str, &'text str)];

/// Returns what of the two states of the Call Stack tells an agent for whom exactly `permissions` are on that a frame which it is not told of is the current
/// one, or that some are left out.
fn hints_at_hidden_frames(paused: &CallStackLimitsShell, permissions: &[&'static str]) -> Vec<String> {
    let mut hints = Vec::new();
    for state in [FRAMES, WINDOW] {
        let read = paused.read_as(AGENT, permissions, state);
        if read.to_string().contains("notListedCount") {
            hints.push(format!("{state} tells how many are not listed: {}", beginning(&read)));
        }
    }
    let current: Vec<Value> = frames_in(&paused.read_as(AGENT, permissions, FRAMES)).into_iter().filter(|frame| frame["isCurrent"] == json!(true)).collect();
    let is_current_hidden = frames_in(&paused.shell.state(FRAMES)).iter().any(|frame| frame["isCurrent"] == json!(true) && tells_of_a_hidden_frame(frame));
    if is_current_hidden && !current.is_empty() {
        hints.push(format!("another frame is told as the current one: {current:?}"));
    }
    hints
}

/// Covers DEBUGRUN-116 and DEBUGRUN-117 with AGENTS.md rule 63: a person works with the Call Stack in the ways that open no file. After each step no state
/// gives an agent the name, the module, the file, the folder or the line of a frame outside its folders, without a permission as with every one.
#[test]
fn states_when_a_person_works_with_the_call_stack_should_tell_an_agent_nothing_of_the_frames_outside() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let module = json!({"reason": "new", "module": {"id": "w", "name": "Walrus.dll", "path": paused.shell.argument("elsewhere/Walrus.dll")}});
    paused.program.report("module", module);
    paused.shell.link_outside().expect("the folder can be linked");
    let mut frames = paused.six_frames();
    for number in [1, 2, 4] {
        frames[number]["moduleId"] = json!("w");
    }
    paused.pause_in(frames).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1, 4, 6]);
    let window = paused.shell.open_window().expect("the main window opens");
    let every_permission: Vec<&'static str> = paused.shell.every_permission().into_iter().filter(|name| *name != READ_PROGRAM_OUTPUT.name).collect();
    let steps: [(&'static str, Arguments<'_>); 9] = [
        ("view.call-stack", &[]),
        (SELECT_ROW, &[("frame", "2")]),
        (SELECT_ROW, &[("frame", "3"), ("selection", "toggle")]),
        (COPY, &[]),
        ("call-stack.show-external-code", &[]),
        ("call-stack.select-all", &[]),
        (COPY, &[]),
        ("call-stack.show-external-code", &[]),
        (SET_CURRENT, &[("frame", "6")]),
    ];
    let mut told = Vec::new();

    for (id, pairs) in steps {
        // Act
        let outcome = paused.shell.run_as_a_person(id, pairs);
        window.run_until_parked();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{id} {pairs:?}");
        for permissions in [&[][..], &every_permission] {
            let states = paused.states_telling_of_hidden_frames(permissions);
            told.extend(states.into_iter().map(|state| format!("after {id} {pairs:?} with {} permissions: {state}", permissions.len())));
            told.extend(hints_at_hidden_frames(&paused, permissions));
        }
    }
    assert!(is_told && told.is_empty(), "what tells an agent something:\n{}", told.join("\n"));
    let of_person = [paused.shell.state(FRAMES).to_string(), paused.shell.state(WINDOW).to_string(), paused.clipboard()];
    assert!(of_person.iter().all(|text| text.contains("Walrus.dll!Walrus.Dive()")), "the person does not see everything: {of_person:?}");
}

/// Covers DEBUGRUN-117 with DEBUGRUN-041: a person makes a frame outside the folders of an agent the current one, by its path, through a link and by a way out
/// of the folder, and its source is shown. The document is no secret then (MCPOPTIONS-059), but no state gives an agent the name of the frame, those of the
/// debugger and the status bar say nothing of its place, and none tells that it is the current one.
#[test]
fn states_when_the_current_frame_is_outside_should_not_tell_an_agent_that_it_is() {
    for number in HIDDEN {
        // Arrange
        let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
        let _window = paused.shell.open_window().expect("the main window opens");
        paused.shell.run_as_a_person("view.call-stack", &[]);

        // Act
        let chosen = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", number)]);
        let is_shown = paused.wait_until(|waiting| waiting.shell.active_file() == OUTSIDE);
        paused.shell.settle();

        // Assert
        assert_eq!((chosen, is_shown), (CommandOutcome::Completed, true), "frame {number}");
        for permissions in [&[][..], &[READ_PROGRAM_OUTPUT.name]] {
            let states = paused.states_for_an_agent(permissions);
            let naming: Vec<&str> = states.iter().filter(|(_, state)| state.to_string().to_lowercase().contains("walrus")).map(|(id, _)| *id).collect();
            let is_of_the_debugger = |id: &str| id.starts_with("debug.") || id.starts_with("call-stack.") || id == "shell.status-bar";
            let telling: Vec<String> = states
                .iter()
                .filter(|(id, state)| is_of_the_debugger(id) && tells_of_a_hidden_frame(state))
                .map(|(id, state)| format!("{id}: {}", beginning(state)))
                .collect();
            assert_eq!((naming, telling), (Vec::new(), Vec::<String>::new()), "frame {number} with {permissions:?}");
            assert_eq!(hints_at_hidden_frames(&paused, permissions), Vec::<String>::new(), "frame {number} with {permissions:?}");
        }
    }
}

/// Covers DEBUGRUN-117 with DEBUGRUN-041 and DEBUGRUN-044 (what keeps the file from being opened is told in the status bar): the file of a frame outside the
/// folders of an agent is gone. The person chooses the frame, or the program pauses in it. The status bar gives the agent neither the name of the file nor its
/// folder, and so not that the current frame is one that is left out.
#[test]
fn status_bar_when_the_file_of_the_current_frame_outside_is_gone_should_not_name_it_to_an_agent() {
    let mut told = Vec::new();
    for is_newest in [false, true] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        let gone = paused.frame("Walrus.Dive()", &format!("elsewhere/{MISSING}"), OUTSIDE_LINE);
        let inside = paused.frame("Harbor.Nail()", "work/Pier.cs", 6);
        let is_named = |status: &str| status.contains(MISSING);

        // Act
        let has_paused = paused.pause_in(if is_newest { vec![gone, inside] } else { vec![inside, gone] });
        if !is_newest {
            paused.shell.run_as_a_person(SET_CURRENT, &[("frame", "2")]);
        }
        let is_said = paused.wait_until(|waiting| is_named(&waiting.shell.state("shell.status-bar").to_string()));
        let status = paused.status_for_an_agent();

        // Assert
        assert_eq!((has_paused, is_said), (Ok(()), true), "newest: {is_newest}: {}", paused.shell.state("shell.status-bar"));
        if is_named(&status) || tells_of_a_hidden_frame(&json!(status)) {
            told.push(format!("newest: {is_newest}: {status}"));
        }
    }
    assert!(told.is_empty(), "what the status bar tells an agent:\n{}", told.join("\n"));
}
/// Covers DEBUGRUN-117 with AGENTS.md rule 63: a link that led inside at one pause leads outside at the next. Where the path leads is found out again then, and
/// the agent is not told of the frame.
#[test]
fn frames_when_a_link_was_turned_outside_before_a_pause_should_leave_out_what_is_behind_it() {
    // Arrange
    let paused = paused_with_a_link_that_was_turned().expect("the program pauses");

    // Act
    paused.pause().expect("the program pauses");
    let is_left_out = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1]);

    // Assert
    assert!(is_left_out, "{}", paused.shell.state_for(AGENT, FRAMES));
}
/// Covers DEBUGRUN-117: the program pauses in a frame outside the folders of an agent, which is the newest and the current one, and the person closes its
/// document. Neither state of the Call Stack, nor the status bar, nor the session tells the agent of it.
#[test]
fn states_when_the_newest_frame_is_outside_should_leave_it_out() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let frames = vec![paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE), paused.frame("Harbor.Main()", "work/Quay.cs", 1)];

    // Act
    paused.pause_in(frames).expect("the program pauses");
    let is_shown = paused.wait_until(|waiting| waiting.shell.active_file() == OUTSIDE);
    let closed = paused.shell.run_as_a_person("window.close-document", &[("path", &paused.shell.outside())]);
    let is_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [2]);

    // Assert
    assert_eq!((is_shown, closed, is_told), (true, CommandOutcome::Completed, true), "{}", paused.shell.state_for(AGENT, FRAMES));
    let telling: Vec<(&str, String)> = [FRAMES, WINDOW, "debug.session", "shell.status-bar"]
        .into_iter()
        .map(|id| (id, paused.shell.state_for(AGENT, id)))
        .filter(|(_, state)| tells_of_a_hidden_frame(state))
        .map(|(id, state)| (id, beginning(&state)))
        .collect();
    assert_eq!((telling, hints_at_hidden_frames(&paused, &[])), (Vec::new(), Vec::new()));
}

/// Covers DEBUGRUN-117 (as long as Rustide has not found out where the path leads, it counts as outside): an agent reads both states each time that something
/// of the session changes, from the pause on. No read tells of a frame outside, not even through a link that Rustide has not followed yet.
#[test]
fn frames_when_an_agent_reads_them_from_the_pause_on_should_never_tell_of_one_outside() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    paused.shell.link_outside().expect("the folder can be linked");
    let reads: Rc<RefCell<Vec<Value>>> = Rc::default();
    let kept = Rc::clone(&reads);
    let _watching = paused.shell.context.update(|app| {
        let service = DebugService::global(app);
        app.observe(&service, move |_, app| {
            let read = |agent_app: &mut gpui::App| [FRAMES, WINDOW].map(|state| StateRegistry::read(agent_app, state).unwrap_or_default());
            kept.borrow_mut().extend(CommandDispatcher::run_for(app, AGENT, read));
        })
    });

    // Act
    paused.pause_in(paused.six_frames()).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| {
        let read = [FRAMES, WINDOW].map(|state| waiting.shell.state_for(AGENT, state));
        let is_complete = numbers(&read[0]) == [1, 4, 6];
        reads.borrow_mut().extend(read);
        is_complete
    });

    // Assert
    let telling: Vec<String> = reads.borrow().iter().filter(|read| tells_of_a_hidden_frame(read)).map(beginning).collect();
    assert_eq!((is_told, telling), (true, Vec::new()));
}

/// Covers DEBUGRUN-117 with MCPOPTIONS-059: the folders belong to the connection of an agent. The one that was given the folder outside is told of the frames
/// there and may choose them, and another connection is not. Once the first connection has ended, the next read with its number leaves them out.
#[test]
fn frames_when_a_connection_was_given_a_folder_should_be_told_to_it_alone_and_until_it_ends() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(paused.shell.path("elsewhere")).follow();
    paused.shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let read = |origin| numbers(&paused.shell.state_for(origin, FRAMES));
    let select = |origin| paused.shell.run_for(origin, &[], SELECT_ROW, &[("frame", "2")]);

    // Act
    let has_all = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(given, FRAMES)).len() == 6);
    let (of_other, refused, allowed) = (read(other), select(other), select(given));
    paused.shell.context.update(|app| AgentConnections::end(app, AgentConnectionId::new(1)));
    let (afterwards, refused_afterwards) = (read(given), select(given));

    // Assert
    assert_eq!((has_all, of_other, afterwards), (true, vec![1, 4, 6], vec![1, 4, 6]));
    assert_eq!(allowed, CommandOutcome::Completed);
    assert!(!failure(&refused).is_empty() && refused == refused_afterwards, "{refused:?} {refused_afterwards:?}");
}

/// Pauses the program with a second frame whose path goes through a link in the solution's folder that leads inside, waits until an agent is told of the frame,
/// and turns the link to the folder outside.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn paused_with_a_link_that_was_turned() -> Result<CallStackLimitsShell, String> {
    let paused = CallStackLimitsShell::new()?;
    let (inner, link) = (paused.shell.path("work/inner"), paused.shell.path("work/link"));
    fs::create_dir_all(&inner).and_then(|()| fs::write(inner.join(OUTSIDE), "class Inner;\n")).map_err(|error| error.to_string())?;
    link_folder(&inner, &link).map_err(|error| error.to_string())?;
    paused.pause_in(vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6), paused.frame("Harbor.Turn()", "work/link/Zebra.cs", 1)])?;
    if !paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1, 2]) {
        return Err("the agent is not told of the frame inside".to_owned());
    }
    fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).map_err(|error| error.to_string())?;
    paused.shell.link_outside()?;
    Ok(paused)
}

/// Covers MCPOPTIONS-059 with AGENTS.md rule 63 (links are followed before the check): a link that led inside when the program paused leads outside when an
/// agent chooses the frame. The file outside is not opened.
#[test]
fn set_current_frame_when_a_link_was_turned_outside_should_open_nothing_for_an_agent() {
    // Arrange
    let paused = paused_with_a_link_that_was_turned().expect("the program pauses");

    // Act
    let chosen = paused.shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", "2")]);

    // Assert
    let opened = paused.shell.open_files();
    assert!(!opened.iter().any(|name| name == OUTSIDE), "{chosen:?}: {opened:?}");
}

/// Covers DEBUGRUN-117 with MCPOPTIONS-059: whatever way the debugger writes a path that leads outside, the agent is told nothing of the frame, and choosing it
/// opens nothing.
#[test]
fn frames_when_a_path_outside_is_spelled_in_another_way_should_be_left_out() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let spellings = whole_spellings(&paused.shell.path(""), OUTSIDE);
    let mut frames = vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6)];
    frames.extend(spellings.iter().map(|path| frame_at("Walrus.Dive()", path, OUTSIDE_LINE)));
    let opened_before = paused.shell.open_files();

    // Act
    paused.pause_in(frames).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)).contains(&1));
    let outcomes: Vec<CommandOutcome> =
        (2..spellings.len() + 2).map(|number| paused.shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", &number.to_string())])).collect();

    // Assert
    assert!(is_told, "{}", paused.shell.state_for(AGENT, FRAMES));
    assert_eq!(numbers(&paused.shell.state_for(AGENT, FRAMES)), [1], "of {spellings:?}");
    assert!(outcomes.iter().all(|outcome| !failure(outcome).is_empty()), "{outcomes:?}");
    assert_eq!((paused.shell.open_files(), paused.states_telling_of_hidden_frames(&[])), (opened_before, Vec::new()));
}

/// Covers DEBUGRUN-117 (in the same words as one that is not there, before anything happens): with no permission and with every one, choosing and selecting a
/// frame outside is refused as for a frame that is not there, whatever the way to select is. Nothing changes, nothing is opened and the debugger is asked
/// nothing.
#[test]
fn frame_commands_when_an_agent_names_a_frame_outside_should_refuse_it_as_one_that_is_not_there() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    paused.select_as_a_person(&["1"]);
    paused.copy_elsewhere(COPIED_BEFORE);
    let ways: [(&'static str, Arguments<'_>); 6] = [
        (SET_CURRENT, &[]),
        (SELECT_ROW, &[]),
        (SELECT_ROW, &[("selection", "only")]),
        (SELECT_ROW, &[("selection", "toggle")]),
        (SELECT_ROW, &[("selection", "range")]),
        (SELECT_ROW, &[("selection", "diagonal")]),
    ];
    let every_permission = paused.shell.every_permission();
    let before = paused.left_alone();

    for (id, others) in ways {
        for permissions in [&[][..], &every_permission] {
            // Act
            let run = |number| {
                let pairs: Vec<(&str, &str)> = [("frame", number)].into_iter().chain(others.iter().copied()).collect();
                paused.shell.run_as_an_agent(permissions, id, &pairs)
            };
            let absent = run(ABSENT);
            let hidden = HIDDEN.map(|number| (number, run(number)));

            // Assert
            assert!(!failure(&absent).is_empty(), "{id} {others:?}: {absent:?}");
            for (number, outcome) in hidden {
                assert_eq!(failure(&outcome), failure(&absent).replace(ABSENT, number), "{id} {others:?}, frame {number}");
                assert!(!tells_of_a_hidden_frame(&json!(paused.status_for_an_agent())), "{id}: {}", paused.status_for_an_agent());
            }
        }
    }
    let after = paused.left_alone();
    assert_eq!((after.0, after.1, after.2), before);
}

/// Covers DEBUGRUN-112 and DEBUGRUN-115 with DEBUGRUN-117: what is no number of a frame is refused, for an agent that may do everything too, and nothing
/// changes.
#[test]
fn frame_commands_when_the_number_is_none_should_fail_and_change_nothing() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    let long = "9".repeat(100_000);
    let no_numbers = ["", " ", "0", "-1", "1.5", "one", "1;2", "1\n2", "0x1", "NaN", "4294967297", "18446744073709551617", "\0", &long];
    let every_permission = paused.shell.every_permission();
    let before = paused.left_alone();

    for id in [SET_CURRENT, SELECT_ROW] {
        for number in no_numbers {
            // Act
            let outcome = paused.shell.run_as_an_agent(&every_permission, id, &[("frame", number)]);

            // Assert
            let start: String = number.chars().take(30).collect();
            assert!(!failure(&outcome).is_empty(), "{id} {start:?}: {outcome:?}");
        }
        assert!(!failure(&paused.shell.run_as_an_agent(&every_permission, id, &[])).is_empty(), "{id} without a frame");
    }
    assert_eq!(paused.left_alone(), before);
}

/// Covers DEBUGRUN-118 with DEBUGRUN-117: a person has selected rows, among them one of a frame outside. Copy and Switch To Frame answer an agent, with and
/// without the permission to read, as they do when nothing is selected. The clipboard, the current frame, the selection and the documents stay.
#[test]
fn copy_and_switch_when_a_person_selected_a_frame_outside_should_answer_an_agent_as_without_a_selection() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    paused.copy_elsewhere(COPIED_BEFORE);
    let every_permission = paused.shell.every_permission();
    let ways = [&[][..], &[READ_PROGRAM_OUTPUT.name], &every_permission];
    let answers = |id: &'static str| ways.map(|permissions| paused.shell.run_as_an_agent(permissions, id, &[]));
    let nothing_selected = [COPY, SWITCH].map(answers);

    for selected in [&["2"][..], &["3"], &["5"], &["1", "2"], &["1", "6", "3"], &["4", "5"]] {
        // Arrange
        let selecting = paused.select_as_a_person(selected);
        let before = paused.left_alone();

        // Act
        let outcomes = [COPY, SWITCH].map(answers);

        // Assert
        assert!(selecting.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{selected:?}: {selecting:?}");
        assert_eq!(outcomes, nothing_selected, "{selected:?}");
        assert_eq!(paused.left_alone(), before, "{selected:?}");
    }
    assert!(nothing_selected.iter().flatten().all(|outcome| !failure(outcome).is_empty()), "{nothing_selected:?}");
}

/// Covers DEBUGRUN-117 and DEBUGRUN-118 with ADR 0006, point 6: whether a person has selected nothing or a frame outside makes no difference to what an agent
/// reads in any state, to the commands that are listed, or to which of those that act on the selection can run.
#[test]
fn states_when_a_person_selects_a_frame_outside_should_be_the_same_for_an_agent() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.call-stack", &[]);
    let read = || {
        let list = |app: &mut gpui::App| CommandDispatcher::run_for(app, AGENT, |agent_app| answer_request(AutomationRequest::ListCommands, agent_app));
        let commands = format!("{:?}", paused.shell.context.update(list));
        (paused.states_for_an_agent(&[]), commands, paused.enablement_for_an_agent(&[COPY, SWITCH, "edit.copy", "edit.select-all"]))
    };
    let (nothing_selected, commands_before, can_run_before) = read();

    for number in HIDDEN {
        // Act
        let selecting = paused.select_as_a_person(&[number]);
        let (selected, commands_after, can_run_after) = read();

        // Assert
        assert_eq!(selecting, [CommandOutcome::Completed], "frame {number}");
        let differing = nothing_selected.iter().zip(&selected).filter(|(one, other)| one != other);
        let told: Vec<String> = differing.map(|((id, one), (_, other))| format!("{id}: {}\n  {}", beginning(one), beginning(other))).collect();
        assert!(told.is_empty(), "frame {number}, states that differ:\n{}", told.join("\n"));
        assert_eq!((&commands_after, &can_run_after), (&commands_before, &can_run_before), "frame {number}");
    }
}

/// Covers DEBUGRUN-114, DEBUGRUN-115 and DEBUGRUN-118 with DEBUGRUN-117: an agent selects from one of its rows to another, over those that it is not told of,
/// and everything. Copy is refused then as without a selection, and what the agent reads tells nothing of what lies between.
#[test]
fn copy_when_an_agent_selected_over_frames_outside_should_be_refused_as_without_a_selection() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    paused.copy_elsewhere(COPIED_BEFORE);
    let reading = [READ_PROGRAM_OUTPUT.name];
    let nothing_selected = paused.shell.run_as_an_agent(&reading, COPY, &[]);
    let selections: [&[(&'static str, Arguments<'_>)]; 2] =
        [&[(SELECT_ROW, &[("frame", "1")]), (SELECT_ROW, &[("frame", "6"), ("selection", "range")])], &[("call-stack.select-all", &[])]];

    for steps in selections {
        // Act
        let selecting: Vec<CommandOutcome> = steps.iter().map(|(id, pairs)| paused.shell.run_as_an_agent(&[], id, pairs)).collect();
        let outcome = paused.shell.run_as_an_agent(&reading, COPY, &[]);

        // Assert
        assert!(selecting.iter().all(|step| *step == CommandOutcome::Completed && !tells_of_a_hidden_frame(&json!(format!("{step:?}")))), "{selecting:?}");
        assert_eq!((&outcome, paused.clipboard().as_str()), (&nothing_selected, COPIED_BEFORE), "{steps:?}");
        assert_eq!(paused.states_telling_of_hidden_frames(&reading), Vec::<&str>::new(), "{steps:?}");
    }
}

/// Covers DEBUGRUN-118 with DEBUGRUN-082 and ADR 0006, points 2 and 3: Copy needs Read Program Output and nothing else, for frames that the agent is told of
/// too. No other permission stands in for it, and the refusal is the same whether nothing, a frame inside or one outside is selected.
#[test]
fn copy_when_an_agent_lacks_the_permission_to_read_should_be_refused_whatever_is_selected() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    paused.copy_elsewhere(COPIED_BEFORE);
    let others: Vec<&'static str> = paused.shell.every_permission().into_iter().filter(|name| *name != READ_PROGRAM_OUTPUT.name).collect();
    let refused_to = |permissions: &[&'static str]| paused.shell.run_as_an_agent(permissions, COPY, &[]);
    let expected = refused_to(&[]);

    for selected in [&["1"][..], &["2"], &["1", "2"], &["1", "6"]] {
        for permissions in [&[][..], &[RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name], &others] {
            // Arrange
            paused.select_as_a_person(selected);

            // Act
            let outcome = refused_to(permissions);

            // Assert
            assert_eq!((&outcome, paused.clipboard().as_str()), (&expected, COPIED_BEFORE), "{selected:?} with {permissions:?}");
        }
    }
    assert!(failure(&expected).contains(READ_PROGRAM_OUTPUT.name) && !tells_of_a_hidden_frame(&json!(failure(&expected))), "{expected:?}");
    paused.select_as_a_person(&["6", "1"]);
    let allowed = refused_to(&[READ_PROGRAM_OUTPUT.name]);
    assert_eq!((allowed, paused.clipboard().trim_end()), (CommandOutcome::Completed, "Harbor.Nail() Line 6\tC#\nHarbor.Main() Line 1\tC#"));
}

/// Covers DEBUGRUN-118 with DEBUGRUN-117: the person works in the Call Stack and has selected a frame outside and one inside. The commands of the Edit menu,
/// which act where the person works, are no way for an agent around the refusal of Copy, with and without the permission to read.
#[test]
fn edit_commands_when_the_person_works_in_the_call_stack_should_give_an_agent_nothing() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    let window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.call-stack", &[]);
    window.run_until_parked();
    paused.select_as_a_person(&["1", "2"]);
    paused.copy_elsewhere(COPIED_BEFORE);

    for id in ["edit.copy", "edit.cut", "edit.select-all", "edit.copy", "edit.delete", "edit.quick-find", "edit.find-in-files"] {
        for permissions in [&[][..], &[READ_PROGRAM_OUTPUT.name]] {
            // Act
            let outcome = paused.shell.run_as_an_agent(permissions, id, &[]);

            // Assert
            assert!(outcome != CommandOutcome::Unknown && !tells_of_a_hidden_frame(&json!(format!("{outcome:?}"))), "{id}: {outcome:?}");
            assert_eq!(paused.clipboard(), COPIED_BEFORE, "{id} with {permissions:?}: {outcome:?}");
            assert_eq!(paused.states_telling_of_hidden_frames(permissions), Vec::<&str>::new(), "{id} with {permissions:?}");
        }
    }
}

/// Covers DEBUGRUN-118 with DEBUGRUN-115: Switch To Frame makes the frame that an agent selected the current one without a permission, when it is told of it,
/// and opens its file. The rows that a person selected before do not stand in its way.
#[test]
fn switch_to_frame_when_an_agent_selected_a_frame_inside_should_make_it_the_current_one() {
    // Arrange
    let paused = CallStackLimitsShell::paused_in_six_frames().expect("the program pauses");
    paused.select_as_a_person(&["2", "3"]);

    // Act
    let selecting = paused.shell.run_as_an_agent(&[], SELECT_ROW, &[("frame", "6")]);
    let switching = paused.shell.run_as_an_agent(&[], SWITCH, &[]);
    let is_shown = paused.wait_until(|waiting| waiting.shell.active_file() == "Quay.cs");

    // Assert
    assert_eq!((selecting, switching, is_shown), (CommandOutcome::Completed, CommandOutcome::Completed, true));
    let current: Vec<Value> = frames_in(&paused.shell.state_for(AGENT, FRAMES)).into_iter().filter(|frame| frame["isCurrent"] == json!(true)).collect();
    assert_eq!(current.iter().map(|frame| frame["frame"].clone()).collect::<Vec<Value>>(), [json!(6)]);
}
