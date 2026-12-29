//! Integration tests for what an agent has begun in the variables windows and what is taken from it before that goes on (MCPOPTIONS-041, MCPOPTIONS-043,
//! VARIABLES-121, VARIABLES-133, VARIABLES-134).

use gpui::App;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{
    AgentConnections, AgentFolders, FolderPlace, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StateRegistry, StatusMessage,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{CONNECTION, LOCALS, VariablesShell, failure, plain},
    watch_shell::{WATCH, WatchShell, box_in, count_of, question, set_in},
};

/// The permission to read what a program holds.
const READ: &str = READ_PROGRAM_OUTPUT.name;

/// The permission to run code of a program.
const RUN: &str = RUN_PROGRAMS.name;

/// What an agent is told when MCP is off by the time its work goes on (MCPOPTIONS-043).
const SWITCHED_OFF: &str = "MCP was switched off meanwhile";

/// What the user takes from an agent while something of it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loss {
    /// Nothing.
    Nothing,
    /// The permission with this name.
    Permission(&'static str),
    /// MCP itself.
    Mcp,
}

impl Loss {
    /// Takes it away.
    fn happen(self, app: &mut App) {
        match self {
            Self::Nothing => {}
            Self::Permission(name) => switch_agent_permissions_off(app, &[name]),
            Self::Mcp => switch_mcp(app, false),
        }
    }

    /// Returns what the reason names.
    const fn reason(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Permission(name) => name,
            Self::Mcp => SWITCHED_OFF,
        }
    }
}

/// Pauses a program with `total`, which is 4, and lets an agent connect that may read and run.
///
/// # Errors
///
/// Returns what could not be set up.
fn with_agent() -> Result<(WatchShell, FakeDebuggedProgram), String> {
    let (watched, program) = WatchShell::paused()?;
    watched.shell.connect_agent(&[READ, RUN]);
    Ok((watched, program))
}

/// Returns the text of the status bar as a person reads it.
fn status(shell: &VariablesShell) -> String {
    shell.context.read(StatusMessage::text).to_string()
}

/// Has the agent open the box of `total` in Locals with `text`.
fn open_box(watched: &WatchShell, text: &str) -> CommandOutcome {
    let row = watched.shell.id_of("total");
    watched.shell.run_for_agent("variables.edit-value", &[("row", &row), ("text", text), ("window", "locals")])
}

/// Has the agent set `total` to something that the language finds wrong, so that the question is open.
fn ask(watched: &WatchShell) {
    watched.knows_settable("total", "int", &["4"]);
    watched.finds_value_wrong("total", "The name 'walrus' is unknown here");
    open_box(watched, "walrus");
    watched.shell.run_for_agent("watch.apply-edit", &[("window", "locals")]);
    watched.settle();
}

/// Has the agent give `answer` to the open question.
fn answer(watched: &WatchShell, answer: &str) -> CommandOutcome {
    let id = watched.shell.state("shell.question").get("id").map_or_default(ToString::to_string);
    watched.shell.run_for_agent("window.answer-question", &[("question", id.trim_matches('"')), ("answer", answer)])
}

/// Covers MCPOPTIONS-041 and VARIABLES-133: the box of a value opens once the language has said that it can be set. When the agent may not open it any more by
/// then, none opens, and the reason is told.
#[test]
fn edit_value_when_something_is_taken_away_before_the_box_opens_should_open_none() {
    let mut seen = Vec::new();
    for loss in [Loss::Nothing, Loss::Permission(READ), Loss::Permission(RUN), Loss::Mcp] {
        // Arrange
        let (watched, _program) = with_agent().expect("the program is paused");
        open_box(&watched, "9");
        let at_once = box_in(&watched, LOCALS);

        // Act
        watched.shell.context.update(|app| loss.happen(app));
        watched.reader.answer_waiting("total", Ok(WatchShell::settable("total", "int")));
        watched.settle();

        // Assert
        assert_eq!(at_once, None, "{loss:?}: the box waits for the language");
        seen.push((loss, box_in(&watched, LOCALS).is_some(), status(&watched.shell).contains(loss.reason())));
    }
    let expected = [Loss::Nothing, Loss::Permission(READ), Loss::Permission(RUN), Loss::Mcp].map(|loss| (loss, loss == Loss::Nothing, true));
    assert_eq!(seen, expected, "what was taken away, whether a box opened, and whether the reason was told");
}

/// Covers MCPOPTIONS-041 and VARIABLES-124: a new value is read by the language before it is set. When the agent may not run programs any more by then, nothing
/// is set.
#[test]
fn apply_when_something_is_taken_away_before_the_value_is_set_should_set_nothing() {
    let mut seen = Vec::new();
    for loss in [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp] {
        // Arrange
        let (watched, program) = with_agent().expect("the program is paused");
        open_box(&watched, "9");
        watched.reader.answer_waiting("total", Ok(WatchShell::settable("total", "int")));
        watched.settle();
        watched.shell.fake_adapter.set_values("total", &["9"]);
        let applied = watched.shell.run_for_agent("watch.apply-edit", &[("window", "locals")]);
        let at_once = set_in(&program);

        // Act
        watched.shell.context.update(|app| loss.happen(app));
        let was_waiting = watched.reader.answer_waiting("total", Ok(WatchShell::setting("total", "9")));
        watched.shell.wait_until(|_| loss != Loss::Nothing || !set_in(&program).is_empty());
        watched.settle();

        // Assert
        assert!(failure(&applied).is_empty() && at_once.is_empty() && was_waiting, "{loss:?}: {applied:?}, {at_once:?}");
        seen.push((loss, !set_in(&program).is_empty(), status(&watched.shell).contains(loss.reason())));
    }
    let expected = [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp].map(|loss| (loss, loss == Loss::Nothing, true));
    assert_eq!(seen, expected, "what was taken away, whether the value was set, and whether the reason was told");
}

/// Covers VARIABLES-092, VARIABLES-121 and DEBUGRUN-082: when the agent may not read any more before the value is read again, it learns neither the value nor
/// that nothing was set. A person does.
#[test]
fn apply_when_reading_is_taken_away_before_the_value_is_read_again_should_tell_the_agent_nothing() {
    // Arrange
    let (watched, program) = with_agent().expect("the program is paused");
    watched.knows_settable("total", "int", &["4"]);
    watched.takes("total", "8642");
    watched.knows_variable("8642", &["8642"]);
    open_box(&watched, "8642");
    watched.shell.fake_adapter.hold_next_value("total", "9753");

    // Act
    watched.shell.run_for_agent("watch.apply-edit", &[("window", "locals")]);
    let is_set = watched.shell.wait_until(|_| !set_in(&program).is_empty());
    watched.shell.permit(&[RUN]);
    program.answer_late();
    watched.settle();
    let states = watched.shell.states_for_agent();

    // Assert
    assert!(is_set, "the value is set");
    for (state, text) in states {
        assert!(!["8642", "9753"].iter().any(|value| text.contains(value)), "{state}: {text}");
    }
}

/// Covers MCPOPTIONS-041, QUESTION-062 and VARIABLES-133: Edit Again opens the box, so an agent that may not do that any more is refused, and the question
/// stays open for the person. The way out needs nothing.
#[test]
fn edit_again_when_a_permission_is_taken_away_should_be_refused_and_leave_the_question() {
    for loss in [Loss::Nothing, Loss::Permission(READ), Loss::Permission(RUN)] {
        // Arrange
        let (watched, program) = with_agent().expect("the program is paused");
        ask(&watched);
        let asked = question(&watched);

        // Act
        watched.shell.context.update(|app| loss.happen(app));
        let again = answer(&watched, "edit-again");
        let (after, opened) = (question(&watched), box_in(&watched, LOCALS));

        // Assert
        assert!(asked.is_some(), "{loss:?}");
        if loss == Loss::Nothing {
            assert_eq!((failure(&again), after, opened.is_some()), (String::new(), None, true));
        } else {
            assert!(failure(&again).contains(loss.reason()), "{loss:?}: {again:?}");
            assert_eq!((after, opened), (asked, None), "{loss:?}");
            assert_eq!((failure(&answer(&watched, "keep")), question(&watched)), (String::new(), None), "{loss:?}");
        }
        assert_eq!(set_in(&program), Vec::new(), "{loss:?}");
    }
}

/// Covers QUESTION-065 and VARIABLES-133: when the connection of the agent ends, its question gets the way out, which keeps the old value and opens no box.
#[test]
fn question_when_the_connection_of_the_agent_ends_should_keep_the_old_value() {
    // Arrange
    let (watched, program) = with_agent().expect("the program is paused");
    ask(&watched);
    let asked = question(&watched);

    // Act
    watched.shell.context.update(|app| AgentConnections::end(app, CONNECTION));
    watched.settle();

    // Assert
    assert!(asked.is_some());
    assert_eq!((question(&watched), box_in(&watched, LOCALS)), (None, None));
    assert_eq!((set_in(&program), watched.shell.value_of("total")), (Vec::new(), "4".to_owned()));
}

/// Covers MCPOPTIONS-041 and VARIABLES-121: a watch that an agent added is evaluated once the language has read it. When the agent may not run programs any
/// more by then, a call in it is not run for it.
#[test]
fn add_when_something_is_taken_away_before_the_watch_is_evaluated_should_not_run_the_call() {
    let mut seen = Vec::new();
    for loss in [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp] {
        // Arrange
        let (watched, program) = with_agent().expect("the program is paused");
        watched.shell.fake_adapter.set_values("Count()", &["1"]);
        watched.shell.run_for_agent("watch.add", &[("expression", "Count()"), ("window", "watch-1")]);
        let at_once = count_of(&program, "Count()");

        // Act
        watched.shell.context.update(|app| loss.happen(app));
        let was_waiting = watched.reader.answer_waiting("Count()", Ok(WatchShell::call("Count()")));
        watched.settle();

        // Assert
        assert_eq!((at_once, was_waiting), (0, true), "{loss:?}: the call waits for the language");
        seen.push((loss, count_of(&program, "Count()")));
    }
    assert_eq!(seen, [(Loss::Nothing, 1), (Loss::Permission(RUN), 0), (Loss::Mcp, 0)], "what was taken away, and how often the call ran");
}

/// Covers MCPOPTIONS-041 and VARIABLES-134: the expression at the caret is searched before it is added. When the agent may not run programs any more by then,
/// nothing is added.
#[test]
fn add_watch_when_something_is_taken_away_during_the_search_should_add_nothing() {
    let mut seen = Vec::new();
    for loss in [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp] {
        // Arrange
        let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        let shell = &paused.shell;
        let folder = paused.files.path("Cart.cs").parent().expect("the file is in a folder").to_path_buf();
        shell.connect_agent(&[RUN]);
        shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(&folder).follow()]));
        let caret = CART.find("Label").expect("the word is there").to_string();
        shell.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);

        // Act
        let mut at_once = Value::Null;
        let outcome = shell.run_for_agent_while("editor.add-watch", &[], |app| {
            at_once = StateRegistry::read(app, WATCH).and_then(|state| state.get("rowCount").cloned()).unwrap_or_default();
            loss.happen(app);
        });
        shell.wait_until(|waiting| loss != Loss::Nothing || !waiting.names(WATCH).is_empty());

        // Assert
        assert_eq!((failure(&outcome), at_once), (String::new(), json!(0)), "{loss:?}: the watch waits for the search");
        seen.push((loss, !shell.names(WATCH).is_empty(), status(shell).contains(loss.reason())));
    }
    let expected = [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp].map(|loss| (loss, loss == Loss::Nothing, true));
    assert_eq!(seen, expected, "what was taken away, whether a watch was added, and whether the reason was told");
}

/// Covers MCPOPTIONS-041 and VARIABLES-123: Quick Watch opens for an agent once the expression at the caret was found, and does not when the agent may not run
/// programs any more by then.
#[test]
fn quick_watch_when_something_is_taken_away_during_the_search_should_not_open() {
    let mut seen = Vec::new();
    for loss in [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp] {
        // Arrange
        let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        let shell = &paused.shell;
        let folder = paused.files.path("Cart.cs").parent().expect("the file is in a folder").to_path_buf();
        shell.connect_agent(&[RUN]);
        shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(&folder).follow()]));
        let caret = CART.find("Label").expect("the word is there").to_string();
        shell.run("editor.set-selection", &[("anchor", &caret), ("head", &caret)]);
        let is_open = || shell.state("debug.quick-watch").get("isOpen") == Some(&json!(true));

        // Act
        let outcome = shell.run_for_agent_while("debug.quick-watch", &[], |app| loss.happen(app));
        shell.wait_until(|_| loss != Loss::Nothing || is_open());

        // Assert
        assert_eq!(failure(&outcome), "", "{loss:?}");
        seen.push((loss, is_open(), status(shell).contains(loss.reason())));
    }
    let expected = [Loss::Nothing, Loss::Permission(RUN), Loss::Mcp].map(|loss| (loss, loss == Loss::Nothing, true));
    assert_eq!(seen, expected, "what was taken away, whether the dialog opened, and whether the reason was told");
}
