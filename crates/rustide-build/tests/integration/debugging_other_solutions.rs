//! Behavior tests for the requirement in specs/debugger/running-and-stepping.md that no other solution takes the place of the open one during a debugging
//! session (DEBUGRUN-080, with DEBUGRUN-028 and DEBUGRUN-078), whoever asks for it and however.

use std::{collections::BTreeSet, fs};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, OPEN_SOLUTIONS, RecentSolutions,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{RecentSolutionChange, RecentSolutionsFile};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::debugging_shell::{DebuggingShell, STOP_DEBUGGING, asked_of_debugger};

/// The command that opens a solution, the one at `path` when it is given.
const OPEN_PROJECT_SOLUTION: &str = "file.open-project-solution";

/// The command that opens the entry `place` of the recent solutions.
const OPEN_RECENT_SOLUTION: &str = "file.open-recent-solution";

/// The commands that open another solution and work without a session.
const WORKING_COMMANDS: [&str; 2] = [OPEN_PROJECT_SOLUTION, OPEN_RECENT_SOLUTION];

/// The commands that will put another solution, or a folder, in the place of the open one once they are implemented.
const PLANNED_COMMANDS: [&str; 4] = ["file.new-project", "file.open-folder", "file.open-workspace", "file.open-web-site"];

/// Those of them of which nobody has decided what they may do for an agent.
const UNDECIDED_COMMANDS: [&str; 1] = ["file.new-project"];

/// The states in which there is a session (DEBUGRUN-076).
const SESSION_STATES: [&str; 3] = ["starting", "running", "paused"];

/// What the message of a command says that does not run because of the session.
const BEING_DEBUGGED: &str = "being debugged";

/// The file name of the other solution, which lies in the folder of the open one, so that an agent may open it.
const OTHER_SOLUTION: &str = "Other.slnx";

/// Who runs a command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Caller {
    /// A person.
    Person,
    /// An agent for whom every permission is off.
    AgentWithoutPermissions,
    /// An agent for whom every permission is on.
    AgentWithEveryPermission,
}

impl Caller {
    /// Every caller.
    const ALL: [Self; 3] = [Self::Person, Self::AgentWithoutPermissions, Self::AgentWithEveryPermission];

    /// Runs the command `id` with `arguments` as this caller, and lets what it started settle.
    fn run(self, debugging: &DebuggingShell, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
        let outcome = debugging.shell.context.update(|app| {
            let names_on: BTreeSet<&'static str> = match self {
                Self::Person => return run(app),
                Self::AgentWithoutPermissions => BTreeSet::new(),
                Self::AgentWithEveryPermission => CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect(),
            };
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run)
        });
        debugging.shell.settle();
        outcome
    }

    /// Returns whether `outcome` is how a command fails for this caller during a session: it says that a program is being debugged, or, for an agent that may
    /// not open solutions at all, it can name the permission instead.
    fn is_told_why(self, outcome: &CommandOutcome) -> bool {
        let CommandOutcome::Failed { message } = outcome else { return false };
        message.contains(BEING_DEBUGGED) || (self == Self::AgentWithoutPermissions && message.contains(OPEN_SOLUTIONS.name))
    }
}

/// Returns whether `outcome` is the refusal of a command of which nobody has decided what it may do for an agent (MCPOPTIONS-064).
fn is_refused_as_undecided(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains("not decided yet"))
}

/// Writes the other solution beside the open one and puts it at the top of the recent solutions. Returns the folder that keeps their list.
///
/// # Errors
///
/// Returns what could not be done.
fn add_other_solution(debugging: &DebuggingShell) -> Result<TempDir, String> {
    let path = debugging.shell.path_of(OTHER_SOLUTION);
    fs::write(&path, "<Solution />").map_err(|error| error.to_string())?;
    let list_folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    RecentSolutionsFile::new(list_folder.path()).change(&RecentSolutionChange::Opened(path)).map_err(|error| error.to_string())?;
    debugging.shell.context.update(|app| RecentSolutions::start(app, Some(list_folder.path().to_path_buf())));
    let is_listed = debugging.shell.wait_until_shown(|_| recent_place(debugging).is_some());
    if is_listed { Ok(list_folder) } else { Err("the other solution is not among the recent ones".to_owned()) }
}

/// Returns the place of the other solution among the recent ones.
fn recent_place(debugging: &DebuggingShell) -> Option<u64> {
    let recent = debugging.shell.state("shell.recentSolutions");
    let is_other = |entry: &&Value| entry.get("path").and_then(Value::as_str).is_some_and(|path| path.ends_with(OTHER_SOLUTION));
    recent.as_array()?.iter().find(is_other)?.get("place")?.as_u64()
}

/// Returns the ways to ask for the other solution: each with what it is called, its command and the arguments.
fn attempts(debugging: &DebuggingShell) -> [(&'static str, &'static str, CommandArguments); 3] {
    let path = debugging.shell.path_of(OTHER_SOLUTION);
    let place = recent_place(debugging).map_or_else(String::new, |found| found.to_string());
    [
        ("opening by path", OPEN_PROJECT_SOLUTION, CommandArguments::default().with("path", path.to_string_lossy())),
        ("opening with the dialog", OPEN_PROJECT_SOLUTION, CommandArguments::default()),
        ("opening a recent one", OPEN_RECENT_SOLUTION, CommandArguments::default().with("place", place)),
    ]
}

/// Returns whether the other solution is the open one.
fn is_other_solution_open(debugging: &DebuggingShell) -> bool {
    debugging.shell.state("workspace.solution").to_string().contains(OTHER_SOLUTION)
}

/// Returns the names in the folder of the solution, sorted, without the folder in which Rustide keeps its own files.
fn names_in_folder(debugging: &DebuggingShell) -> Vec<String> {
    let entries = fs::read_dir(debugging.shell.path_of("")).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name != ".rt").collect();
    names.sort();
    names
}

/// Returns everything that a command which fails during a session leaves as it is: the session with its starts, what the debugger was asked, the open
/// solution, the open question, whether a dialog for files was shown, and what lies in the folder of the solution.
fn everything(debugging: &DebuggingShell, asked_count: usize) -> Value {
    json!({
        "session": debugging.look(),
        "askedCount": asked_count,
        "solution": debugging.shell.state("workspace.solution"),
        "question": debugging.shell.state("shell.question").get("id"),
        "hasFileDialog": debugging.shell.context.did_prompt_for_paths(),
        "names": names_in_folder(debugging),
    })
}

/// Covers DEBUGRUN-080: while there is a session, in whatever state, no command that would put another solution in the place of the open one is enabled. That
/// includes the ones that are not implemented yet, so that none is forgotten when it is.
///
/// What is wrong: none of these commands looks at the session.
#[test]
fn commands_that_replace_the_solution_when_there_is_a_session_should_not_be_enabled() {
    let mut enabled = Vec::new();
    for state in SESSION_STATES {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let _list_folder = add_other_solution(&debugging).expect("the other solution can be added");

        // Act
        let still_enabled = WORKING_COMMANDS.into_iter().chain(PLANNED_COMMANDS).filter(|id| debugging.shell.is_enabled(id));
        enabled.extend(still_enabled.map(|id| format!("{state}: {id}")));
    }

    // Assert
    assert_eq!(enabled, Vec::<String>::new(), "commands that are enabled during a session");
}

/// Covers DEBUGRUN-080 with DEBUGRUN-078: opening another solution during a session, by its path, with the dialog or from the recent ones, fails for a person
/// and for an agent, whatever is turned on for the agent, and says that a program is being debugged. No dialog and no question is shown, the open solution
/// stays open, the session goes on, and its debugger is asked nothing.
///
/// What is wrong: the other solution is opened and the session ends with the one that it belongs to.
#[test]
fn opening_commands_when_there_is_a_session_should_fail_for_everybody_and_change_nothing() {
    let mut wrong = Vec::new();
    for state in SESSION_STATES {
        for caller in Caller::ALL {
            for attempt in 0..3 {
                // Arrange
                let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
                let _list_folder = add_other_solution(&debugging).expect("the other solution can be added");
                let (name, id, arguments) = attempts(&debugging).into_iter().nth(attempt).expect("there are three attempts");
                let before = everything(&debugging, asked_of_debugger(program.as_ref()).len());

                // Act
                let outcome = caller.run(&debugging, id, &arguments);

                // Assert
                let after = everything(&debugging, asked_of_debugger(program.as_ref()).len());
                if !caller.is_told_why(&outcome) || after != before {
                    wrong.push(format!("{state}, {caller:?}, {name}: {outcome:?}, the session is {}", debugging.session()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 27 attempts did not fail as they should:\n{}", wrong.len(), wrong.join("\n"));
}

/// Covers DEBUGRUN-080 with AGENTS.md rule 30: the commands that will put something else in the place of the open solution do not get around the session
/// either. As long as one is not implemented it says so to a person; from then on it says that a program is being debugged. An agent is refused what nobody
/// has decided yet, whatever is turned on for it (MCPOPTIONS-064). Either way nothing is opened or created and the session goes on.
#[test]
fn planned_commands_when_there_is_a_session_should_never_open_or_create_anything() {
    for state in SESSION_STATES {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let before = everything(&debugging, asked_of_debugger(program.as_ref()).len());

        for caller in Caller::ALL {
            for id in PLANNED_COMMANDS {
                // Act
                let outcome = caller.run(&debugging, id, &CommandArguments::default());

                // Assert
                let is_refused_without_permission = caller == Caller::AgentWithoutPermissions && matches!(outcome, CommandOutcome::Failed { .. });
                let is_honest = if caller != Caller::Person && UNDECIDED_COMMANDS.contains(&id) {
                    is_refused_as_undecided(&outcome)
                } else {
                    matches!(outcome, CommandOutcome::NotImplemented { .. }) || caller.is_told_why(&outcome) || is_refused_without_permission
                };
                assert!(is_honest, "{state}, {caller:?}, {id}: {outcome:?}");
                assert_eq!(everything(&debugging, asked_of_debugger(program.as_ref()).len()), before, "{state}, {caller:?}, {id}");
            }
        }
    }
}

/// Covers DEBUGRUN-080: only a session is in the way. Once it has ended, the commands are enabled again, and another solution opens by its path and from the
/// recent ones, for a person and for an agent that may open solutions.
#[test]
fn opening_commands_when_the_session_has_ended_should_open_the_other_solution() {
    for caller in [Caller::Person, Caller::AgentWithEveryPermission] {
        for attempt in [0, 2] {
            // Arrange
            let (debugging, _program) = DebuggingShell::in_state("running").expect("the session gets into the state");
            let _list_folder = add_other_solution(&debugging).expect("the other solution can be added");
            debugging.shell.run(STOP_DEBUGGING);
            let has_ended = debugging.wait_for_session("stopped");
            let disabled: Vec<&str> = WORKING_COMMANDS.into_iter().filter(|id| !debugging.shell.is_enabled(id)).collect();
            let (name, id, arguments) = attempts(&debugging).into_iter().nth(attempt).expect("there are three attempts");
            // The permission has to be on also when the solution is read, which is after the command (MCPOPTIONS-066).
            debugging.shell.context.update(|app| {
                switch_mcp(app, true);
                switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
            });

            // Act
            let outcome = caller.run(&debugging, id, &arguments);
            let has_opened = debugging.shell.wait_until_shown(|_| is_other_solution_open(&debugging));

            // Assert
            assert!(has_ended, "{caller:?}, {name}: the session is {}", debugging.session());
            assert_eq!(disabled, Vec::<&str>::new(), "{caller:?}, {name}: commands that stay disabled after the session");
            assert!(has_opened, "{caller:?}, {name}: the other solution did not open: {outcome:?}");
        }
    }
}
