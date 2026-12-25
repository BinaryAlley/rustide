//! Tests for where an agent could learn of the place of a frame outside its folders but in the states of the Call Stack: the next statement, the status bar,
//! and a link that was turned between two pauses (specs/debugger/running-and-stepping.md, DEBUGRUN-044, DEBUGRUN-045 and DEBUGRUN-117), written from the
//! specification by a session that knows no implementation.

use std::{cell::RefCell, fs, rc::Rc};

use gpui::Subscription;
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentConnections, AgentFolders, CommandDispatcher, FolderPlace, READ_PROGRAM_OUTPUT, StatusMessage};
use serde_json::{Value, json};

use crate::{
    call_stack_limits_shell::{
        CallStackLimitsShell, FRAMES, SELECT_ROW, SET_CURRENT, WINDOW, beginning, frame_at, frames_in, numbers, tells_of_a_hidden_frame,
    },
    debug_limits_shell::{AGENT, MISSING, OUTSIDE, OUTSIDE_LINE, failure, read_whole},
    variables_limits_shell::{FRAME_SET, LOCALS, plain, rows_in, text_in},
};

/// The state that tells the next statement.
const NEXT_STATEMENT: &str = "debug.next-statement";

/// The state of the status bar.
const STATUS_BAR: &str = "shell.status-bar";

/// The one field that the next statement has for an agent when the newest frame is left out.
const ELAPSED: &str = "elapsedMilliseconds";

/// What the status bar shows before something is said about a frame.
const SAID_BEFORE: &str = "The pears are ripe";

/// What the status bar shows afterwards.
const SAID_AFTERWARDS: &str = "The plums are ripe";

/// The name of the frame whose path goes through the link.
const TURNED: &str = "Harbor.Turn()";

/// Returns the fields of `state` that an agent may not have when the newest frame is left out.
fn fields_too_many(state: &Value) -> Vec<String> {
    state.as_object().into_iter().flat_map(|fields| fields.keys()).filter(|field| *field != ELAPSED).cloned().collect()
}

/// Returns what the next statement tells an agent for whom exactly `permissions` are on, when it tells more than how long the last step took.
fn next_statement_told(paused: &CallStackLimitsShell, permissions: &[&'static str]) -> Option<String> {
    let read = paused.read_as(AGENT, permissions, NEXT_STATEMENT);
    (!fields_too_many(&read).is_empty()).then(|| format!("with {} permissions: {read}", permissions.len()))
}

/// Returns whether the person is told where the next statement is and that it is marked, or why it is not.
fn is_told_to_the_person(paused: &CallStackLimitsShell) -> bool {
    let state = paused.shell.state(NEXT_STATEMENT);
    state.get("isMarked") == Some(&json!(true)) || state.get("reason").is_some()
}

/// The texts that the status bar has shown one after the other, each as the person sees it and as an agent reads it.
type Messages = Rc<RefCell<Vec<[String; 2]>>>;

/// Says [`SAID_BEFORE`] in the status bar, and keeps every text that it shows from then on for as long as the first result is kept.
fn follow_messages(paused: &CallStackLimitsShell) -> (Subscription, Messages) {
    let messages: Messages = Rc::default();
    let kept = Rc::clone(&messages);
    let following = paused.shell.context.update(|app| {
        app.observe_global::<StatusMessage>(move |app| {
            let of_agent = CommandDispatcher::run_for(app, AGENT, |agent_app| read_whole(agent_app, STATUS_BAR));
            let told = of_agent.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
            kept.borrow_mut().push([StatusMessage::text(app).to_string(), told]);
        })
    });
    say(paused, SAID_BEFORE);
    (following, messages)
}

/// Shows `text` in the status bar as one that everybody may read.
fn say(paused: &CallStackLimitsShell, text: &'static str) {
    paused.shell.context.update(|app| StatusMessage::set(app, text));
}

/// Returns whether one of `messages` holds `text` for the person.
fn was_said(messages: &Messages, text: &str) -> bool {
    messages.borrow().iter().any(|[of_person, _]| of_person.contains(text))
}

/// Returns those of `messages` that an agent did not get as it should: a text that holds `hidden_name` is told as the last one before it without that name,
/// and every other as it is. Other parts of Rustide, such as the language host, can say something at any moment.
fn wrongly_told(messages: &Messages, hidden_name: &str) -> Vec<String> {
    let mut last_open = String::new();
    let mut wrong = Vec::new();
    for [of_person, of_agent] in messages.borrow().iter() {
        if !of_person.contains(hidden_name) {
            last_open.clone_from(of_person);
        }
        if *of_agent != last_open {
            wrong.push(format!("{of_agent:?} in place of {last_open:?}"));
        }
    }
    wrong
}

/// Returns the numbers of the frames in `state` that are the current one.
fn current_numbers(state: &Value) -> Vec<Value> {
    frames_in(state).into_iter().filter(|frame| frame["isCurrent"] == json!(true)).filter_map(|frame| frame.get("frame").cloned()).collect()
}

/// Covers DEBUGRUN-117 with DEBUGRUN-045 and DEBUGRUN-081: the newest frame is outside the folders of an agent, by its path, through a link, by a way out of
/// the folder, in a file that is gone, and on another computer. The next statement tells the agent nothing: at the pause, after the person has closed the
/// document, and after the person has made a frame the current one that the agent is told of. No permission changes that.
#[test]
fn next_statement_when_the_newest_frame_is_outside_should_have_no_place_for_an_agent() {
    let missing = format!("elsewhere/{MISSING}");
    let places = ["elsewhere/Zebra.cs", "work/link/Zebra.cs", "work/../elsewhere/Zebra.cs", &missing, "another computer"];
    let mut told = Vec::new();
    for place in places {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        paused.turn_link("elsewhere").expect("the folder can be linked");
        let every_permission = paused.shell.every_permission();
        let hidden = if place == "another computer" {
            frame_at("Walrus.Dive()", "//build-server.invalid/elsewhere/Zebra.cs", OUTSIDE_LINE)
        } else {
            paused.frame("Walrus.Dive()", place, OUTSIDE_LINE)
        };
        let mut keep = |step: &str| {
            let tellings = [&[][..], &every_permission].into_iter().filter_map(|permissions| next_statement_told(&paused, permissions));
            told.extend(tellings.map(|telling| format!("{place}, {step}, {telling}")));
        };

        // Act
        paused.pause_in(vec![hidden, paused.frame("Harbor.Main()", "work/Quay.cs", 1)]).expect("the program pauses");
        let is_known = paused.wait_until(is_told_to_the_person);
        keep("at the pause");
        let active = paused.shell.state("shell.documents").get("active").and_then(Value::as_str).unwrap_or_default().to_owned();
        if active.ends_with(OUTSIDE) {
            let closed = paused.shell.run_as_a_person("window.close-document", &[("path", &active)]);
            assert_eq!(closed, CommandOutcome::Completed, "{place}");
            keep("after the document was closed");
        }
        let chosen = paused.shell.run_as_a_person(SET_CURRENT, &[("frame", "2")]);
        let is_current = paused.wait_until(|waiting| current_numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [json!(2)]);
        keep("with a frame inside as the current one");

        // Assert
        assert_eq!((is_known, chosen, is_current), (true, CommandOutcome::Completed, true), "{place}: {}", paused.shell.state_for(AGENT, FRAMES));
        assert!(!fields_too_many(&paused.shell.state(NEXT_STATEMENT)).is_empty(), "{place}: the person is told nothing");
    }
    assert!(told.is_empty(), "what the next statement tells an agent:\n{}", told.join("\n"));
}

/// Covers DEBUGRUN-117 with DEBUGRUN-042 and DEBUGRUN-045: a step of the person ends in a frame outside the folders of an agent. The person is told the place
/// and how long the step took, and the agent at most the time.
#[test]
fn next_statement_when_a_step_ends_outside_should_tell_an_agent_at_most_how_long_it_took() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let frames = vec![paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE), paused.frame("Harbor.Main()", "work/Quay.cs", 1)];
    paused.shell.fake_adapter.set_frames(frames);

    // Act
    paused.shell.run_as_a_person("debug.step-into", &[]);
    let has_come = paused.wait_until(|waiting| waiting.shell.state(NEXT_STATEMENT).to_string().contains(OUTSIDE));
    let (of_person, of_agent) = (paused.shell.state(NEXT_STATEMENT), paused.shell.state_for(AGENT, NEXT_STATEMENT));

    // Assert
    assert!(has_come && of_person.get(ELAPSED).is_some_and(Value::is_u64), "{of_person}");
    assert_eq!(fields_too_many(&of_agent), Vec::<String>::new(), "{of_agent}");
    assert!(of_agent.get(ELAPSED).is_none_or(|elapsed| Some(elapsed) == of_person.get(ELAPSED)), "{of_agent}");
}

/// Covers DEBUGRUN-117 with DEBUGRUN-045 (as long as Rustide has not found out where the path leads, it counts as outside): an agent reads the next statement
/// each time that something of the session changes, from the pause on. No read tells of the newest frame, which is outside by its path or through a link.
#[test]
fn next_statement_when_an_agent_reads_it_from_the_pause_on_should_never_tell_of_one_outside() {
    for place in ["elsewhere/Zebra.cs", "work/link/Zebra.cs"] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        paused.turn_link("elsewhere").expect("the folder can be linked");
        let watched = paused.watch(&[NEXT_STATEMENT, STATUS_BAR]);
        let before = paused.pause_count();

        // Act
        paused
            .pause_in(vec![paused.frame("Walrus.Dive()", place, OUTSIDE_LINE), paused.frame("Harbor.Main()", "work/Quay.cs", 1)])
            .expect("the program pauses");
        let is_known = paused.wait_until(|waiting| {
            waiting.read_watched(&watched);
            is_told_to_the_person(waiting)
        });

        // Assert
        let reads = watched.since(before);
        let telling: Vec<String> = reads
            .iter()
            .filter(|(state, read)| tells_of_a_hidden_frame(read) || (*state == NEXT_STATEMENT && !fields_too_many(read).is_empty()))
            .map(|(state, read)| format!("{state}: {read}"))
            .collect();
        assert!(is_known && !reads.is_empty(), "{place}: {}", paused.shell.state(NEXT_STATEMENT));
        assert!(telling.is_empty(), "{place}:\n{}", telling.join("\n"));
    }
}

/// Covers DEBUGRUN-045 with DEBUGRUN-117: only what lies outside is left out. When the newest frame is inside and another is not, an agent is told the next
/// statement as the person is, and of external code, which names no file, it is told why nothing is marked.
#[test]
fn next_statement_when_only_another_frame_is_outside_should_be_told_to_an_agent() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let hidden = paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE);
    let external = json!({"id": 10, "name": "Harbor.Start()", "line": 0, "column": 0});
    let cases = [("inside", paused.frame("Harbor.Main()", "work/Quay.cs", 1), "path"), ("external code", external, "reason")];

    for (case, newest, field) in cases {
        // Act
        paused.pause_in(vec![newest, hidden.clone()]).expect("the program pauses");
        let is_known = paused.wait_until(|waiting| {
            let read = waiting.shell.state_for(AGENT, NEXT_STATEMENT);
            read.get(field).is_some() && read == waiting.shell.state(NEXT_STATEMENT)
        });

        // Assert
        assert!(is_known, "{case}: {} {}", paused.shell.state(NEXT_STATEMENT), paused.shell.state_for(AGENT, NEXT_STATEMENT));
    }
}

/// Covers DEBUGRUN-117 with MCPOPTIONS-059: the folders belong to the connection of an agent, for the next statement too. The one that was given the folder
/// outside is told the place, another is not, and neither is once the first connection has ended.
#[test]
fn next_statement_when_a_connection_was_given_a_folder_should_be_told_to_it_alone_and_until_it_ends() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(paused.shell.path("elsewhere")).follow();
    paused.shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let read = |origin| paused.shell.state_for(origin, NEXT_STATEMENT);

    // Act
    paused.pause_in(vec![paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE)]).expect("the program pauses");
    let is_told = paused.wait_until(|waiting| waiting.shell.state_for(given, NEXT_STATEMENT).get("line") == Some(&json!(OUTSIDE_LINE)));
    let of_other = read(other);
    paused.shell.context.update(|app| AgentConnections::end(app, AgentConnectionId::new(1)));
    let afterwards = read(given);

    // Assert
    assert!(is_told, "{} {}", paused.shell.state(NEXT_STATEMENT), read(given));
    assert_eq!((fields_too_many(&of_other), fields_too_many(&afterwards)), (Vec::new(), Vec::new()), "{of_other} {afterwards}");
}

/// Covers DEBUGRUN-117 with DEBUGRUN-082 and VARIABLES-070: the variables of a frame outside the folders of an agent are what the program holds. An agent with
/// Read Program Output is told them, and nothing of the place of the frame with them; without the permission they are withheld as always.
#[test]
fn locals_when_the_current_frame_is_outside_should_be_told_to_an_agent_that_may_read_them() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    paused.shell.fake_adapter.set_variables(FRAME_SET, vec![plain("pears", "12", "int")]);
    let names = |permissions: &[&'static str]| -> Vec<String> {
        rows_in(&paused.read_as(AGENT, permissions, LOCALS)).iter().map(|row| text_in(row, "name").to_owned()).collect()
    };

    // Act
    paused.pause_in(vec![paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE)]).expect("the program pauses");
    let is_told = paused.wait_until(|_| names(&[READ_PROGRAM_OUTPUT.name]) == ["pears"]);

    // Assert
    let read = paused.read_as(AGENT, &[READ_PROGRAM_OUTPUT.name], LOCALS);
    assert!(is_told && !tells_of_a_hidden_frame(&read), "{read}");
    assert_eq!(names(&[]), Vec::<String>::new());
}

/// Covers DEBUGRUN-117 with DEBUGRUN-041 and DEBUGRUN-044: the status bar names the file of a frame outside the folders of an agent, because the program pauses
/// in it or the person chooses it, and the file is gone. The agent gets the text that stood there before, also after the person has made a frame inside the
/// current one. What is said to everybody afterwards is told to the agent again.
#[test]
fn status_bar_when_it_names_the_file_of_a_frame_outside_should_give_an_agent_the_text_before() {
    let mut wrong = Vec::new();
    for is_newest in [true, false] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        let gone = paused.frame("Walrus.Dive()", &format!("elsewhere/{MISSING}"), OUTSIDE_LINE);
        let inside = paused.frame("Harbor.Main()", "work/Quay.cs", 1);
        let (_following, messages) = follow_messages(&paused);
        let (outside_number, inside_number) = if is_newest { ("1", "2") } else { ("2", "1") };

        // Act
        paused.pause_in(if is_newest { vec![gone, inside] } else { vec![inside, gone] }).expect("the program pauses");
        if !is_newest {
            paused.shell.run_as_a_person(SET_CURRENT, &[("frame", outside_number)]);
        }
        let is_said = paused.wait_until(|_| was_said(&messages, MISSING));
        paused.shell.run_as_a_person(SET_CURRENT, &[("frame", inside_number)]);
        say(&paused, SAID_AFTERWARDS);

        // Assert
        assert!(is_said && was_said(&messages, SAID_BEFORE) && was_said(&messages, SAID_AFTERWARDS), "newest: {is_newest}: {messages:?}");
        wrong.extend(wrongly_told(&messages, MISSING).into_iter().map(|told| format!("newest: {is_newest}: {told}")));
    }
    assert!(wrong.is_empty(), "what the status bar tells an agent:\n{}", wrong.join("\n"));
}

/// Covers DEBUGRUN-117 with DEBUGRUN-046: the person has closed the document of the next statement outside the folders of an agent, its file is deleted, and
/// the person wants to see the statement again. The status bar names the file, and gives the agent the text that stood there before.
#[test]
fn status_bar_when_the_closed_file_outside_is_deleted_should_give_an_agent_the_text_before() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    paused.pause_in(vec![paused.frame("Walrus.Dive()", "elsewhere/Zebra.cs", OUTSIDE_LINE)]).expect("the program pauses");
    let is_shown = paused.wait_until(|waiting| waiting.shell.active_file() == OUTSIDE);
    let closed = paused.shell.run_as_a_person("window.close-document", &[("path", &paused.shell.outside())]);
    fs::remove_file(paused.shell.path("elsewhere/Zebra.cs")).expect("the file can be deleted");
    let (_following, messages) = follow_messages(&paused);

    // Act
    paused.shell.run_as_a_person("debug.show-next-statement", &[]);
    let is_said = paused.wait_until(|_| was_said(&messages, OUTSIDE));

    // Assert
    assert_eq!((is_shown, closed, is_said), (true, CommandOutcome::Completed, true), "{messages:?}");
    assert_eq!(wrongly_told(&messages, OUTSIDE), Vec::<String>::new());
    assert_eq!(fields_too_many(&paused.shell.state_for(AGENT, NEXT_STATEMENT)), Vec::<String>::new());
}
/// Covers DEBUGRUN-117 (where a path leads is found out again at each pause, before an agent is told anything of its frames): a link that led inside at one
/// pause leads outside at the next. From the moment of that pause on, before the new way is known and afterwards, no read tells an agent of the frame behind
/// it, whether it is the newest or not, and the commands refuse it as one that is not there.
#[test]
fn frames_when_a_link_was_turned_outside_should_never_be_told_from_the_next_pause_on() {
    for place in [0, 1] {
        // Arrange
        let paused = CallStackLimitsShell::new().expect("the program pauses");
        paused.create_inner_folder().and_then(|()| paused.turn_link("work/inner")).expect("the folder can be linked");
        let mut frames = vec![paused.frame("Harbor.Nail()", "work/Pier.cs", 6)];
        frames.insert(place, paused.frame(TURNED, "work/link/Zebra.cs", 1));
        paused.pause_in(frames).expect("the program pauses");
        let was_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1, 2]);
        paused.turn_link("elsewhere").expect("the link can be turned");
        let watched = paused.watch(&[FRAMES, WINDOW, NEXT_STATEMENT]);
        let before = paused.pause_count();
        let (hidden, told) = if place == 0 { ("1", 2) } else { ("2", 1) };

        // Act
        paused.pause().expect("the program pauses");
        let is_left_out = paused.wait_until(|waiting| {
            waiting.read_watched(&watched);
            numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [told]
        });
        paused.shell.settle();
        paused.read_watched(&watched);
        let refusals = [SET_CURRENT, SELECT_ROW].map(|id| {
            let run = |number| failure(&paused.shell.run_as_an_agent(&[], id, &[("frame", number)])).to_owned();
            (run(hidden), run("7").replace('7', hidden))
        });

        // Assert
        let reads = watched.since(before);
        let is_telling = |state: &str, read: &Value| {
            let text = read.to_string();
            text.contains(TURNED) || text.contains(OUTSIDE) || (state == NEXT_STATEMENT && place == 0 && !fields_too_many(read).is_empty())
        };
        let telling: Vec<String> =
            reads.iter().filter(|(state, read)| is_telling(state, read)).map(|(state, read)| format!("{state}: {}", beginning(read))).collect();
        assert!(was_told && is_left_out && !reads.is_empty(), "frame {hidden}: {}", paused.shell.state_for(AGENT, FRAMES));
        assert!(telling.is_empty(), "frame {hidden}, {} of {} reads:\n{}", telling.len(), reads.len(), telling.join("\n"));
        assert!(refusals.iter().all(|(outside, absent)| !outside.is_empty() && outside == absent), "frame {hidden}: {refusals:?}");
    }
}

/// Covers DEBUGRUN-117 with DEBUGRUN-045: a link that led outside at one pause leads inside at the next. Where the path leads is found out again then, and the
/// agent is told of the frame behind it, of the next statement in it, and may choose it.
#[test]
fn frames_when_a_link_was_turned_inside_should_be_told_after_the_next_pause() {
    // Arrange
    let paused = CallStackLimitsShell::new().expect("the program pauses");
    paused.create_inner_folder().and_then(|()| paused.turn_link("elsewhere")).expect("the folder can be linked");
    paused.pause_in(vec![paused.frame(TURNED, "work/link/Zebra.cs", 1), paused.frame("Harbor.Nail()", "work/Pier.cs", 6)]).expect("the program pauses");
    let was_left_out = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [2]);
    paused.turn_link("work/inner").expect("the link can be turned");

    // Act
    paused.pause().expect("the program pauses");
    let is_told = paused.wait_until(|waiting| numbers(&waiting.shell.state_for(AGENT, FRAMES)) == [1, 2]);
    let is_statement_told = paused.wait_until(|waiting| waiting.shell.state_for(AGENT, NEXT_STATEMENT).get("line") == Some(&json!(1)));
    let choosing = paused.shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", "1")]);

    // Assert
    assert_eq!((was_left_out, is_told), (true, true), "{}", paused.shell.state_for(AGENT, FRAMES));
    assert!(is_statement_told, "{}", paused.shell.state_for(AGENT, NEXT_STATEMENT));
    assert_eq!(choosing, CommandOutcome::Completed);
}
