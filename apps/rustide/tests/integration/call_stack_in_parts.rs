//! Tests for a Call Stack that is read in parts, and for paths that are too long to be one (specs/debugger/running-and-stepping.md, DEBUGRUN-110, DEBUGRUN-116
//! and DEBUGRUN-117; specs/shell/reading-long-state.md), written from the specification by a session that knows no implementation.

use std::iter;

use gpui::App;
use rustide_automation::{AutomationRequest, AutomationResponse, answer_request};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{CommandDispatcher, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{CallStackLimitsShell, FRAMES, SET_CURRENT, SWITCH, WINDOW, beginning, frame_at, frames_in, numbers},
    debug_limits_shell::{AGENT, OUTSIDE_LINE, holds_number},
};

/// The most frames that Rustide keeps (DEBUGRUN-056).
const MOST_FRAMES: u64 = 1_000;

/// The most bytes that the list of an answer has as text (LONGSTATE-012).
const LONGEST_LIST: usize = 4 * 1024 * 1024;

/// The most characters of a path that is known (DEBUGRUN-110).
const LONGEST_PATH: usize = 4_096;

/// How many frames the program has in the tests of their number. No state holds the number for another reason.
const FRAME_COUNT: u64 = 617;

/// The number of the last frame that an agent is told of in these tests. Before it every second one is outside, and behind it all are.
const LAST_TOLD: u64 = 601;

/// How many of the frames an agent is not told of in these tests. No state holds the number for another reason.
const LEFT_OUT_COUNT: u64 = FRAME_COUNT - LAST_TOLD.div_ceil(2);

/// How often the program pauses at most until the clock of the session shows none of the numbers above.
const MOST_PAUSES: usize = 20;

/// Returns the part of the Call Stack with at most `count` frames from `start` on, as an agent reads it, or null when the state is not read in parts.
fn part_for_an_agent(paused: &CallStackLimitsShell, start: Option<usize>, count: Option<usize>) -> Value {
    let read = |app: &mut App| StateRegistry::read_part(app, FRAMES, StatePart::new(start, count)).unwrap_or_default();
    paused.shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, read))
}

/// Returns the numbers that `state` has in fields of its own.
fn numbers_beside_the_list(state: &Value) -> Vec<u64> {
    state.as_object().into_iter().flat_map(|fields| fields.values()).filter_map(Value::as_u64).collect()
}

/// Opens the workbench with the program paused in [`FRAME_COUNT`] frames, of which an agent is told those with an odd number up to [`LAST_TOLD`]. No time of
/// the session is told with that count or with [`LEFT_OUT_COUNT`].
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn paused_with_gaps() -> Result<CallStackLimitsShell, String> {
    let paused = CallStackLimitsShell::new()?;
    let is_told = |number: u64| number % 2 == 1 && number <= LAST_TOLD;
    let frame = |number| {
        if is_told(number) { paused.frame("Harbor.Nail()", "work/Pier.cs", 6) } else { paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE) }
    };
    let expected: Vec<u64> = (1..=FRAME_COUNT).filter(|number| is_told(*number)).collect();
    for _ in 0..MOST_PAUSES {
        paused.pause_in((1..=FRAME_COUNT).map(frame).collect())?;
        if !paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == expected) {
            return Err(format!("the agent is not told of its frames: {}", beginning(&paused.shell.state_for(AGENT, FRAMES))));
        }
        if ![FRAME_COUNT, LEFT_OUT_COUNT].iter().any(|count| paused.shell.has_time_with(*count)) {
            return Ok(paused);
        }
    }
    Err("the clock of the session shows one of the counts at every pause".to_owned())
}

/// Covers DEBUGRUN-116 with LONGSTATE-002 and LONGSTATE-040: the list of states says that the Call Stack is long.
#[test]
fn list_states_when_called_should_say_that_the_call_stack_is_long() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");

    // Act
    let response = paused.shell.context.update(|app| answer_request(AutomationRequest::ListStates, app));

    // Assert
    let AutomationResponse::States { states } = response else { panic!("no states are listed: {response:?}") };
    let is_long = states.iter().find(|state| state.id == FRAMES).map(|state| state.is_long);
    assert_eq!(is_long, Some(true));
}

/// Covers DEBUGRUN-116 with LONGSTATE-011, LONGSTATE-012 and LONGSTATE-023: a thousand frames whose names are as long as they can be are too much for one
/// answer. Each answer has at least one frame and no list of more than 4 MiB, and reading on from where one ends gives an agent every frame once, in order.
#[test]
fn frames_when_they_are_too_large_for_one_answer_should_all_be_read_in_parts() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let long = "\u{20ac}".repeat(4_000);
    let frames = (1..=MOST_FRAMES).map(|number| paused.frame(&format!("Harbor.Dive{number}{long}()"), "work/Pier.cs", 6)).collect();
    paused.pause_in(frames).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| !frames_in(&waiting.shell.state_for(AGENT, FRAMES)).is_empty());

    // Act
    let (mut read, mut sizes) = (Vec::new(), Vec::new());
    for _ in 0..MOST_FRAMES {
        let part = part_for_an_agent(&paused, Some(read.len()), Some(usize::MAX));
        if frames_in(&part).is_empty() {
            break;
        }
        sizes.push(part["frames"].to_string().len());
        read.extend(numbers(&part));
    }
    let without_a_count = frames_in(&part_for_an_agent(&paused, None, None)).len();

    // Assert
    assert!(is_told, "{}", beginning(&paused.shell.state_for(AGENT, FRAMES)));
    assert_eq!(read, (1..=MOST_FRAMES).collect::<Vec<u64>>());
    assert!(sizes.len() > 1 && sizes.iter().all(|size| *size <= LONGEST_LIST), "{sizes:?}");
    assert!((1..=StatePart::DEFAULT_COUNT).contains(&without_a_count), "{without_a_count}");
}

/// Covers DEBUGRUN-116 (read in parts by the place in what the agent is told) with DEBUGRUN-117, LONGSTATE-010, LONGSTATE-012, LONGSTATE-013 and LONGSTATE-020:
/// a part begins at the place that was asked for among the frames that the agent is told of, so that no part is shorter for those that are left out. Next to
/// the list stand the number of the frames told and the place asked for, also when the part is empty.
#[test]
fn frames_when_some_are_outside_should_be_read_by_the_place_in_what_an_agent_is_told() {
    // Arrange
    let paused = paused_with_gaps().expect("the program pauses");
    let told: Vec<u64> = (1..=LAST_TOLD).step_by(2).collect();
    let parts = [(0, 3), (1, 1), (10, 5), (298, 200), (300, 1), (301, 5), (5_000, 5), (usize::MAX, 1), (7, 0)];

    for (start, count) in parts {
        // Act
        let part = part_for_an_agent(&paused, Some(start), Some(count));

        // Assert
        let expected: Vec<u64> = told.iter().copied().skip(start).take(count).collect();
        assert_eq!(numbers(&part), expected, "{count} from {start}: {}", beginning(&part));
        let beside = numbers_beside_the_list(&part);
        let wanted = [told.len(), start].map(|number| u64::try_from(number).unwrap_or(u64::MAX));
        assert!(wanted.iter().all(|number| beside.contains(number)), "{count} from {start}: {beside:?} without one of {wanted:?}");
    }
}

/// Covers DEBUGRUN-117 with DEBUGRUN-116 and LONGSTATE-020: the last frames are outside the folders of an agent. No state, whole or in part, tells it how many
/// frames there are or how many are left out.
#[test]
fn frames_when_the_last_are_outside_should_not_tell_an_agent_how_many_there_are() {
    // Arrange
    let paused = paused_with_gaps().expect("the program pauses");
    let _window = paused.shell.open_window().expect("the main window opens");
    paused.shell.run_as_a_person("view.call-stack", &[]);
    let tells = |value: &Value| {
        let is_word = |number: u64| value.to_string().split(|character: char| !character.is_alphanumeric()).any(|word| word == number.to_string());
        [FRAME_COUNT, LEFT_OUT_COUNT].into_iter().any(|number| holds_number(value, number) || is_word(number))
    };

    // Act
    let mut reads: Vec<(String, Value)> = paused.states_for_an_agent(&[]).into_iter().map(|(id, state)| (id.to_owned(), state)).collect();
    for (start, count) in [(None, None), (Some(0), Some(0)), (Some(300), Some(5)), (Some(1_000), Some(1_000))] {
        reads.push((format!("{FRAMES} from {start:?}, {count:?} frames"), part_for_an_agent(&paused, start, count)));
    }

    // Assert
    let telling: Vec<String> = reads.iter().filter(|(_, state)| tells(state)).map(|(id, state)| format!("{id}: {}", beginning(state))).collect();
    assert!(telling.is_empty(), "what tells an agent how many frames there are:\n{}", telling.join("\n"));
    assert!(reads.iter().all(|(_, state)| !state.to_string().contains("notListedCount")), "that some are not listed is told");
    assert!(numbers(&paused.shell.state(FRAMES)).last() == Some(&FRAME_COUNT), "the person does not have every frame");
}

/// Covers DEBUGRUN-116 with DEBUGRUN-056 and LONGSTATE-001 (the other fields are in every answer): how many frames are not listed is told in every part, also
/// in one without frames.
#[test]
fn frames_when_some_are_not_listed_should_say_so_in_every_part() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let frames: Vec<Value> = (0..MOST_FRAMES).map(|_| paused.frame("Harbor.Nail()", "work/Pier.cs", 6)).collect();
    paused.shell.fake_adapter.answer_frames_with(json!({"stackFrames": frames, "totalFrames": MOST_FRAMES + FRAME_COUNT}));
    paused.pause().expect("the program pauses");
    paused.wait_until(|waiting| !frames_in(&waiting.shell.state_for(AGENT, FRAMES)).is_empty());

    for (start, count) in [(None, None), (Some(995), Some(10)), (Some(0), Some(0)), (Some(5_000), None)] {
        // Act
        let part = part_for_an_agent(&paused, start, count);

        // Assert
        assert_eq!(part.get("notListedCount"), Some(&json!(FRAME_COUNT)), "{count:?} from {start:?}: {}", beginning(&part));
    }
}

/// Covers DEBUGRUN-110 with DEBUGRUN-044, DEBUGRUN-081 and DEBUGRUN-117: a path of 4,096 characters is told to the person as every other. One that is longer
/// counts as not known, whether the frame is the newest or not: no state gives anybody a word of it, choosing the frame opens nothing, and the session goes on.
#[test]
fn frames_when_a_path_is_longer_than_a_path_can_be_should_count_it_as_not_known() {
    for (length, is_known) in [(LONGEST_PATH, true), (LONGEST_PATH + 1, false), (1_000_000, false)] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        let _window = paused.shell.open_window().expect("the main window opens");
        paused.shell.run_as_a_person("view.call-stack", &[]);
        let folder = paused.shell.argument("work");
        // One character of each part takes two bytes, so that counting bytes finds another length.
        let path: String = folder.chars().chain("/".chars()).chain(iter::repeat("walrus\u{e9}/").flat_map(str::chars)).take(length).collect();
        let inside = || paused.frame("Harbor.Nail()", "work/Pier.cs", 6);

        for is_newest in [false, true] {
            // Act
            let opened_before = paused.shell.open_files();
            let long = frame_at("Harbor.Long()", &path, 1);
            paused.pause_in(if is_newest { vec![long, inside()] } else { vec![inside(), long] }).expect("the program pauses");
            let number = if is_newest { 1 } else { 2 };
            paused.shell.run_as_a_person(SET_CURRENT, &[("frame", &number.to_string())]);
            paused.shell.run_as_a_person("call-stack.select-row", &[("frame", &number.to_string())]);
            paused.shell.run_as_a_person(SWITCH, &[]);
            let frames = frames_in(&paused.shell.state(FRAMES));
            let told_length =
                frames.iter().find(|frame| frame["frame"] == json!(number)).and_then(|frame| frame["path"].as_str()).map(|told| told.chars().count());

            // Assert
            let case = format!("{length} characters, newest: {is_newest}");
            assert_eq!((frames.len(), told_length), (2, is_known.then_some(length)), "{case}");
            assert_eq!(paused.shell.state("debug.session").get("state"), Some(&json!("paused")), "{case}");
            if !is_known {
                let states = [FRAMES, WINDOW, "debug.next-statement", "shell.status-bar", "output.text"];
                let telling: Vec<&str> = states.into_iter().filter(|state| paused.shell.state(state).to_string().contains("walrus")).collect();
                assert_eq!((telling, paused.states_telling_of_hidden_frames(&[])), (Vec::new(), Vec::new()), "{case}");
                assert_eq!(paused.shell.open_files(), opened_before, "{case}");
            }
        }
        let beside = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", "2")]);
        assert_eq!(beside, CommandOutcome::Completed, "{length} characters: the frame inside can be chosen");
    }
}
