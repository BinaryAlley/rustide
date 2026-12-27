//! Hostile-input tests for what an agent may do with the next statement of a paused program (specs/debugger/running-and-stepping.md, DEBUGRUN-034, DEBUGRUN-073
//! and DEBUGRUN-084, with ADR 0006 and AGENTS.md rule 63). They were written from the specification by a test author (AGENTS.md rule 48), before the commands
//! existed: all of them wait for the feature "next statement".
//!
//! Whether the pinned debugger can move the next statement is open. A command that stays not implemented says so and does nothing, which the tests of Set Next
//! Statement take as well; what it needs from an agent it names from the moment it is registered.

use rustide_commands::{AgentAccess, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::RUN_PROGRAMS;
use serde_json::Value;

use crate::{
    debug_limits_shell::{
        AGENT, DebugLimitsShell, INSIDE, MISSING, OUTSIDE, OUTSIDE_LINE, OUTSIDE_LINE_TEXT, OUTSIDE_REFUSAL, REFUSED, RUN_PROGRAMS_ALONE, failure, is_done,
        whole_spellings,
    },
    edit_shell::told_by,
    mcp_shell::refused_for,
};

/// Shows the next statement.
const SHOW: &str = "debug.show-next-statement";

/// Moves the next statement.
const SET: &str = "debug.set-next-statement";

/// The state that tells the next statement.
const NEXT_STATEMENT: &str = "debug.next-statement";

/// The file in the solution's folder, below the folder of both folders.
const INSIDE_PLACE: &str = "work/Pier.cs";

/// The file outside the folders of an agent, below the folder of both folders.
const OUTSIDE_PLACE: &str = "elsewhere/Zebra.cs";

/// Lines that no text has.
const NO_LINES: [&str; 12] = ["", " ", "0", "-1", "-2147483648", "1.5", "five", "5;6", "5\n6", "0x5", "NaN", "99999999999999999999999999"];

/// Returns what a refused command must leave as it is: what [`DebugLimitsShell::left_alone`] reads, and how many requests the debugger of `program` got.
fn left_alone(shell: &DebugLimitsShell, program: &FakeDebuggedProgram) -> ((Vec<Value>, Vec<&'static str>), usize) {
    (shell.left_alone(), program.requests().len())
}

/// Returns whether `outcome` says that the command is registered and does nothing yet.
const fn is_not_implemented(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::NotImplemented { .. })
}

/// Covers DEBUGRUN-073, DEBUGRUN-084 and ADR 0006, points 2 and 8: showing the next statement needs nothing, and moving it, which takes a file and a line,
/// needs Run Programs. Waits for the feature "next statement".
#[test]
fn create_when_called_should_register_the_commands_of_the_next_statement_with_what_an_agent_needs() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let registrations = [SHOW, SET].map(|id| shell.registration(id));

    // Assert
    let [showing, setting] = registrations.map(|registration| registration.unwrap_or((AgentAccess::UserOnly { reason: "not registered" }, Vec::new())));
    assert_eq!(showing.0, AgentAccess::Harmless, "{SHOW}");
    assert_eq!(setting.0, RUN_PROGRAMS_ALONE, "{SET}");
    assert!(["file", "line"].iter().all(|name| setting.1.contains(name)), "{SET} takes {:?}", setting.1);
}

/// Covers DEBUGRUN-010 and DEBUGRUN-073: an agent without any permission brings the next statement of a paused program to the front. Without a session the
/// command fails, and not for want of a permission. Waits for the feature "next statement".
#[test]
fn run_when_an_agent_has_no_permission_should_show_the_next_statement() {
    // Arrange
    let resting = DebugLimitsShell::new().expect("the workbench opens");
    let (shell, _program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 6, "breakpoint").expect("the program pauses");
    let opened = shell.run_as_a_person("file.open-file", &[("path", &shell.argument("work/Quay.cs"))]);
    let in_front_before = shell.active_file();

    // Act
    let without_a_session = resting.run_as_an_agent(&[], SHOW, &[]);
    let outcome = shell.run_as_an_agent(&[], SHOW, &[]);

    // Assert
    let reason = failure(&without_a_session);
    assert!(!reason.is_empty() && !reason.contains("permission"), "without a session: {}", told_by(&without_a_session));
    assert_eq!((opened, in_front_before.as_str()), (CommandOutcome::Completed, "Quay.cs"), "another document is in front");
    assert!(is_done(&outcome), "{}", told_by(&outcome));
    assert!(shell.wait_until(|waiting| waiting.active_file() == INSIDE), "{}", shell.state("shell.documents"));
    assert_eq!(shell.permissions_on(), Vec::<&str>::new());
}

/// Covers MCPOPTIONS-059 with DEBUGRUN-081: a person debugs into a file outside the folders of an agent and closes its document. Showing the next statement
/// opens it for the person, and not for the agent, whatever the agent may do. Waits for the feature "next statement".
#[test]
fn run_when_the_next_statement_is_outside_the_folders_of_an_agent_should_not_open_its_file_for_the_agent() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at(OUTSIDE_PLACE, OUTSIDE_LINE, "breakpoint").expect("the program pauses");
    let opened_at_the_pause = shell.open_files();
    let closed = shell.run_as_a_person("window.close-document", &[("path", &shell.outside())]);
    let every_permission = shell.every_permission();

    for permissions in [&[][..], &every_permission] {
        // Act
        let outcome = shell.run_as_an_agent(permissions, SHOW, &[]);

        // Assert
        assert_eq!(shell.open_files(), Vec::<String>::new(), "with {permissions:?}: {}", told_by(&outcome));
        assert_eq!(failure(&outcome), OUTSIDE_REFUSAL, "with {permissions:?}: {}", told_by(&outcome));
    }
    assert_eq!((opened_at_the_pause, closed), (vec![OUTSIDE.to_owned()], CommandOutcome::Completed), "the file was open for the person");
    let for_the_person = shell.run_as_a_person(SHOW, &[]);
    assert!(is_done(&for_the_person), "{}", told_by(&for_the_person));
    assert!(shell.wait_until(|waiting| waiting.active_file() == OUTSIDE), "{}", shell.state("shell.documents"));
}

/// Covers DEBUGRUN-073 and ADR 0006, point 3: with every permission but Run Programs, an agent that moves the next statement is refused in the words that name
/// this one, before its arguments are looked at. The debugger is asked nothing, and the session, the statement and the documents are as before. Waits for the
/// feature "next statement".
#[test]
fn run_when_an_agent_may_not_run_programs_should_refuse_to_move_the_next_statement() {
    // Arrange
    let (shell, program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 6, "breakpoint").expect("the program pauses");
    let others: Vec<&'static str> = shell.every_permission().into_iter().filter(|name| *name != RUN_PROGRAMS.name).collect();
    let (inside, outside) = (shell.inside(), shell.outside());
    let arguments: [Vec<(&str, &str)>; 5] = [
        vec![("file", &inside), ("line", "5")],
        vec![("file", &outside), ("line", OUTSIDE_LINE_TEXT)],
        vec![("file", &inside), ("line", "-1")],
        vec![("file", ""), ("line", "")],
        vec![],
    ];
    let before = left_alone(&shell, &program);

    for permissions in [&[][..], &others] {
        for pairs in &arguments {
            // Act
            let outcome = shell.run_as_an_agent(permissions, SET, pairs);

            // Assert
            let expected = refused_for(RUN_PROGRAMS.name);
            assert_eq!(format!("{:?}", rustide_automation::RunOutcome::Failed { message: failure(&outcome).to_owned() }), format!("{expected:?}"), "{pairs:?}");
            assert_eq!(left_alone(&shell, &program), before, "{pairs:?}: something changed");
        }
    }
}

/// Covers DEBUGRUN-073 and ADR 0006, point 2: with Run Programs alone, an agent that moves the next statement within the solution's folder is not refused for
/// want of a permission, and no other permission is on afterwards. Waits for the feature "next statement".
#[test]
fn run_when_an_agent_may_run_programs_should_not_refuse_to_move_the_next_statement_for_a_permission() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 6, "breakpoint").expect("the program pauses");

    // Act
    let outcome = shell.run_as_an_agent(&[RUN_PROGRAMS.name], SET, &[("file", &shell.inside()), ("line", "5")]);

    // Assert
    assert_ne!(outcome, CommandOutcome::Unknown, "the command is registered");
    assert!(!told_by(&outcome).contains("permission") && !failure(&outcome).starts_with(REFUSED), "{}", told_by(&outcome));
    assert_eq!(shell.permissions_on(), Vec::<&str>::new());
}

/// Covers MCPOPTIONS-059 and AGENTS.md rule 63: an agent that may do everything and names a file outside its folders is refused in the words of the
/// specification, however it writes the path and whether or not the file exists. The debugger is asked nothing and nothing changes. Waits for the feature "next
/// statement".
#[test]
fn run_when_an_agent_moves_the_next_statement_out_of_its_folders_should_refuse_it() {
    // Arrange
    let (shell, program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 6, "breakpoint").expect("the program pauses");
    let every_permission = shell.every_permission();
    let paths = [OUTSIDE, MISSING].map(|name| whole_spellings(&shell.path(""), name)).concat();
    let before = left_alone(&shell, &program);

    for path in &paths {
        // Act
        let outcome = shell.run_as_an_agent(&every_permission, SET, &[("file", path), ("line", OUTSIDE_LINE_TEXT)]);

        // Assert
        assert!(failure(&outcome) == OUTSIDE_REFUSAL || is_not_implemented(&outcome), "{path}: {}", told_by(&outcome));
        assert_eq!(left_alone(&shell, &program), before, "{path}: something changed");
    }
}

/// Covers MCPOPTIONS-059 for devices, pipes, other computers and relative ways out, and DEBUGRUN-034 with lines that no text has and arguments that are
/// missing: each fails with a message, the debugger is asked nothing and the program stays where it is. Waits for the feature "next statement".
#[test]
fn run_when_an_agent_moves_the_next_statement_to_no_place_should_fail_and_ask_the_debugger_nothing() {
    // Arrange
    let (shell, program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 6, "breakpoint").expect("the program pauses");
    let inside = shell.inside();
    let no_files: &[&str] = if cfg!(windows) {
        &["", r"\\.\NUL", r"\\.\pipe\rustide-test-that-nobody-serves", r"\\build-server.invalid\share\Vault.cs", "../elsewhere/Zebra.cs"]
    } else {
        &["", "/dev/null", "../elsewhere/Zebra.cs"]
    };
    let very_long = "9".repeat(100_000);
    let with_a_bad_file = no_files.iter().map(|&path| vec![("file", path), ("line", "5")]);
    let with_a_bad_line = NO_LINES.into_iter().chain([very_long.as_str(), "1000", "4294967296"]).map(|line| vec![("file", inside.as_str()), ("line", line)]);
    let missing = [vec![("file", inside.as_str())], vec![("line", "5")]];
    let before = left_alone(&shell, &program);

    for (index, pairs) in with_a_bad_file.chain(with_a_bad_line).chain(missing).enumerate() {
        // Act
        let outcome = shell.run_as_an_agent(&[RUN_PROGRAMS.name], SET, &pairs);

        // Assert
        assert!(!failure(&outcome).is_empty() || is_not_implemented(&outcome), "the arguments number {index}: {outcome:?}");
        assert_eq!(left_alone(&shell, &program), before, "the arguments number {index}: something changed");
    }
}

/// Covers DEBUGRUN-042 with DEBUGRUN-045 and DEBUGRUN-082: how long the last step took is nothing that the program wrote, so an agent without any permission
/// reads it as `elapsedMilliseconds`. Waits for the feature "next statement".
#[test]
fn state_when_a_person_has_stepped_should_tell_an_agent_without_permission_how_long_the_step_took() {
    // Arrange
    let (shell, _program) = DebugLimitsShell::paused_at(INSIDE_PLACE, 5, "breakpoint").expect("the program pauses");
    shell.lead_to(INSIDE_PLACE, 6);

    // Act
    let stepping = shell.run_as_a_person("debug.step-over", &[]);
    let has_paused = shell.wait_until(|waiting| {
        let statement = waiting.state(NEXT_STATEMENT);
        statement.get("line").and_then(Value::as_u64) == Some(6) && statement.get("isMarked").and_then(Value::as_bool) == Some(true)
    });
    let read = shell.state_for(AGENT, NEXT_STATEMENT);

    // Assert
    assert!(is_done(&stepping) && has_paused, "{}: {}", told_by(&stepping), shell.state(NEXT_STATEMENT));
    assert!(read.get("elapsedMilliseconds").is_some_and(Value::is_number), "{read}");
}
