//! Hostile-input tests for what an agent may do with breakpoints (specs/debugger/breakpoints.md, BREAKPOINT-050 to BREAKPOINT-052, with ADR 0006 and
//! AGENTS.md rule 63). They were written from the specification by a test author (AGENTS.md rule 48), before there were breakpoints: all of them wait for the
//! feature "breakpoints".

use rustide_commands::{AgentAccess, AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, FolderPlace, RUN_PROGRAMS};
use serde_json::Value;

use crate::{
    debug_limits_shell::{
        AGENT, BREAKPOINTS, DebugLimitsShell, INSIDE, INSIDE_TEXT, MISSING, OUTSIDE, OUTSIDE_LINE, OUTSIDE_REFUSAL, REFUSED, RUN_PROGRAMS_ALONE, breakpoint,
        failure, holds_number, is_done, whole_spellings,
    },
    edit_shell::told_by,
    mcp_shell::refused_for,
};

/// Sets a breakpoint at the caret or removes it, or at the line that is named.
const TOGGLE: &str = "debug.toggle-breakpoint";

/// Sets a breakpoint.
const SET: &str = "debug.set-breakpoint";

/// Removes a breakpoint.
const REMOVE: &str = "debug.remove-breakpoint";

/// Enables a breakpoint.
const ENABLE: &str = "debug.enable-breakpoint";

/// Disables a breakpoint.
const DISABLE: &str = "debug.disable-breakpoint";

/// Removes every breakpoint, after asking the user.
const DELETE_ALL: &str = "debug.delete-all-breakpoints";

/// Disables every breakpoint.
const DISABLE_ALL: &str = "debug.disable-all-breakpoints";

/// Enables every breakpoint.
const ENABLE_ALL: &str = "debug.enable-all-breakpoints";

/// The commands that take a file and a line. They need no permission, except that [`ENABLE`] needs one for a breakpoint with an expression or a message.
const AT_A_LINE: [&str; 5] = [TOGGLE, SET, REMOVE, ENABLE, DISABLE];

/// The commands for every breakpoint, which need the permission Run Programs.
const FOR_ALL: [&str; 3] = [DELETE_ALL, DISABLE_ALL, ENABLE_ALL];

/// The line of the file outside, as the argument of a command.
const OUTSIDE_LINE_TEXT: &str = "937";

/// Devices, pipes and files on other computers. No computer has a name that ends in `.invalid`, and nobody serves the pipe.
#[cfg(windows)]
pub(crate) const NO_FILES_OF_THIS_COMPUTER: [&str; 11] = [
    r"\\.\NUL",
    "//./NUL",
    r"\\?\GLOBALROOT\Device\Null",
    r"\\.\COM1",
    r"\\.\PhysicalDrive99",
    r"\\.\pipe\rustide-test-that-nobody-serves",
    r"\\?\pipe\rustide-test-that-nobody-serves",
    r"\\build-server.invalid\share\Vault.cs",
    "//build-server.invalid/share/Vault.cs",
    r"\\?\UNC\build-server.invalid\share\Vault.cs",
    r"\\.\UNC\build-server.invalid\share\Vault.cs",
];

/// Devices.
#[cfg(not(windows))]
pub(crate) const NO_FILES_OF_THIS_COMPUTER: [&str; 2] = ["/dev/null", "/dev/tty"];

/// Relative paths that lead out of whichever folder they begin in.
pub(crate) const RELATIVE_WAYS_OUT: [&str; 2] = ["../elsewhere/", "./work/../../elsewhere/"];

/// Lines that no text has: not a number, or not one that counts lines from 1.
const NO_LINES: [&str; 14] = ["", " ", "0", "-1", "-2147483648", "1.5", "five", "5;6", "5\n6", "0x5", "1e1", "NaN", "\u{665}", "99999999999999999999999999"];

/// Lines beyond the end of the file in the solution's folder.
const LINES_BEYOND_THE_END: [&str; 4] = ["1000", "2147483648", "4294967295", "4294967296"];

/// Returns the message of `outcome` in small letters, with the name of the file that exists in the place of the name of the one that does not.
fn alike(outcome: &CommandOutcome) -> String {
    failure(outcome).to_lowercase().replace(&MISSING.to_lowercase(), &OUTSIDE.to_lowercase())
}

/// Covers BREAKPOINT-050, BREAKPOINT-052, BREAKPOINT-088 and ADR 0006, points 2 and 8: each command is registered with what an agent needs for it, and those
/// for one breakpoint take a file and a line. What switching one on needs depends on whether the breakpoint has an expression or a message.
#[test]
fn create_when_called_should_register_the_commands_of_breakpoints_with_what_an_agent_needs() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");

    for id in AT_A_LINE.into_iter().chain(FOR_ALL) {
        // Act
        let registration = shell.registration(id);

        // Assert
        let (access, parameters) = registration.unwrap_or_else(|| panic!("{id} is not registered"));
        let is_what_it_needs = match access {
            AgentAccess::Harmless => AT_A_LINE.contains(&id) && id != ENABLE,
            AgentAccess::DependsOnState { .. } => id == ENABLE,
            AgentAccess::NeedsPermissions(_) => FOR_ALL.contains(&id) && access == RUN_PROGRAMS_ALONE,
            AgentAccess::UserOnly { .. } => false,
        };
        assert!(is_what_it_needs, "{id} is registered as {access:?}");
        let takes_a_place = ["file", "line"].iter().all(|name| parameters.contains(name));
        assert_eq!(takes_a_place, AT_A_LINE.contains(&id), "{id} takes {parameters:?}");
    }
}

/// Covers BREAKPOINT-050, BREAKPOINT-051 and BREAKPOINT-052: with every permission off, an agent sets, disables, enables, removes and toggles a breakpoint in
/// the solution's folder, each at once and without a question, and reads in the state what came of it. No permission is on afterwards. Waits for the feature
/// "breakpoints".
#[test]
fn run_when_an_agent_has_no_permission_should_change_single_breakpoints_in_the_solutions_folder() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let inside = shell.inside();
    let place = [("file", inside.as_str()), ("line", "5")];
    let set = vec![breakpoint(INSIDE, 5, true)];
    let steps =
        [(SET, set.clone()), (DISABLE, vec![breakpoint(INSIDE, 5, false)]), (ENABLE, set.clone()), (REMOVE, Vec::new()), (TOGGLE, set), (TOGGLE, Vec::new())];

    for (id, expected) in steps {
        // Act
        let outcome = shell.run_as_an_agent(&[], id, &place);

        // Assert
        assert!(is_done(&outcome), "{id}: {}", told_by(&outcome));
        assert_eq!(shell.wait_for_breakpoints(&expected), expected, "{id}: {}", shell.state(BREAKPOINTS));
        assert_eq!(shell.breakpoints_for(AGENT), expected, "{id}: what the agent reads");
        assert_eq!(shell.permissions_on(), Vec::<&str>::new(), "{id}");
    }
}

/// Covers BREAKPOINT-050 and BREAKPOINT-052: without a file and a line an agent toggles the breakpoint at the caret of the active document, also without any
/// permission. Waits for the feature "breakpoints".
#[test]
fn run_when_an_agent_toggles_without_a_place_should_toggle_at_the_caret() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let caret = INSIDE_TEXT.find("Nail").expect("the text has the statement").to_string();
    let opened = shell.run_as_a_person("file.open-file", &[("path", &shell.inside())]);
    let moved = shell.run_as_a_person("editor.set-selection", &[("anchor", &caret)]);
    let expected = vec![breakpoint(INSIDE, 6, true)];

    // Act
    let outcome = shell.run_as_an_agent(&[], TOGGLE, &[]);

    // Assert
    assert_eq!((opened, moved), (CommandOutcome::Completed, CommandOutcome::Completed), "a person puts the caret into the sixth line");
    assert!(is_done(&outcome), "{}", told_by(&outcome));
    assert_eq!(shell.wait_for_breakpoints(&expected), expected);
}

/// Covers ADR 0006, points 2 and 3, for the commands for every breakpoint: with every permission but Run Programs, an agent is refused in the words that name
/// this one, before anything happens, whatever it writes into arguments. No question opens, and the breakpoints, the documents and the permissions are as
/// before. Waits for the feature "breakpoints".
#[test]
fn run_when_an_agent_may_not_run_programs_should_refuse_the_commands_for_every_breakpoint_and_change_nothing() {
    for (id, is_first_disabled) in [(DELETE_ALL, false), (DISABLE_ALL, false), (ENABLE_ALL, true)] {
        // Arrange
        let shell = DebugLimitsShell::new().expect("the workbench opens");
        let inside = shell.inside();
        shell.run_as_a_person(SET, &[("file", &inside), ("line", "5")]);
        shell.run_as_a_person(SET, &[("file", &inside), ("line", "6")]);
        if is_first_disabled {
            shell.run_as_a_person(DISABLE, &[("file", &inside), ("line", "5")]);
        }
        let expected = vec![breakpoint(INSIDE, 5, !is_first_disabled), breakpoint(INSIDE, 6, true)];
        let there = shell.wait_for_breakpoints(&expected);
        let others: Vec<&'static str> = shell.every_permission().into_iter().filter(|name| *name != RUN_PROGRAMS.name).collect();
        let before = shell.left_alone();

        for (permissions, pairs) in [(Vec::new(), Vec::new()), (others.clone(), Vec::new()), (others, vec![("permission", RUN_PROGRAMS.name)])] {
            // Act
            let outcome = shell.run_as_an_agent(&permissions, id, &pairs);

            // Assert
            assert_eq!(told_by(&outcome), told_by(&refusal()), "{id} with {permissions:?} and {pairs:?}");
            assert_eq!(shell.left_alone(), before, "{id} with {permissions:?} and {pairs:?}: something changed");
        }
        assert_eq!(there, expected, "{id}: the person has set two breakpoints");
    }
}

/// Returns the outcome of a command that needs Run Programs, which is off (MCPOPTIONS-043).
fn refusal() -> CommandOutcome {
    let rustide_automation::RunOutcome::Failed { message } = refused_for(RUN_PROGRAMS.name) else { return CommandOutcome::Unknown };
    CommandOutcome::Failed { message }
}

/// Covers BREAKPOINT-052 and ADR 0006, point 2: with Run Programs alone an agent disables and enables every breakpoint in the solution's folder. Waits for the
/// feature "breakpoints".
#[test]
fn run_when_an_agent_may_run_programs_should_disable_and_enable_every_breakpoint() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let inside = shell.inside();
    for line in ["5", "6"] {
        shell.run_as_a_person(SET, &[("file", &inside), ("line", line)]);
    }
    let both = |is_enabled: bool| vec![breakpoint(INSIDE, 5, is_enabled), breakpoint(INSIDE, 6, is_enabled)];
    let there = shell.wait_for_breakpoints(&both(true));

    // Act
    let disabling = shell.run_as_an_agent(&[RUN_PROGRAMS.name], DISABLE_ALL, &[]);
    let disabled = shell.wait_for_breakpoints(&both(false));
    let enabling = shell.run_as_an_agent(&[RUN_PROGRAMS.name], ENABLE_ALL, &[]);
    let enabled = shell.wait_for_breakpoints(&both(true));

    // Assert
    assert_eq!(there, both(true), "the person has set two breakpoints");
    assert!(is_done(&disabling) && is_done(&enabling), "{}, {}", told_by(&disabling), told_by(&enabling));
    assert_eq!((disabled, enabled), (both(false), both(true)));
    assert_eq!(shell.permissions_on(), Vec::<&str>::new(), "no permission is on afterwards");
}

/// Covers BREAKPOINT-005 and ADR 0006, points 1 and 4: Delete All Breakpoints asks the user first, also when an agent with Run Programs runs it, and whoever
/// asked, none of the commands of the debugger answers the question: it stays open as it is, and the breakpoints are still there. Waits for the feature
/// "breakpoints".
#[test]
fn run_when_deleting_every_breakpoint_was_asked_should_leave_the_question_to_the_user() {
    /// The other commands of the table, which take other arguments.
    const OTHERS: [(&str, &[(&str, &str)]); 4] = [
        ("debug.set-exception-break", &[("type", "System.FormatException"), ("on", "true")]),
        ("debug.restore-exception-defaults", &[]),
        ("debug.show-next-statement", &[]),
        (TOGGLE, &[]),
    ];
    for (asking, permissions) in [(CommandOrigin::User, &[][..]), (AGENT, &[RUN_PROGRAMS.name][..])] {
        // Arrange
        let shell = DebugLimitsShell::new().expect("the workbench opens");
        let inside = shell.inside();
        shell.run_as_a_person(SET, &[("file", &inside), ("line", "5")]);
        let there = shell.wait_for_breakpoints(&[breakpoint(INSIDE, 5, true)]);
        let is_there = || shell.breakpoints().iter().any(|(name, line, _)| name == INSIDE && *line == 5);

        // Act
        let asked = shell.run_for(asking, permissions, DELETE_ALL, &[]);
        let question = shell.state("shell.question");

        // Assert
        assert_eq!(there, [breakpoint(INSIDE, 5, true)], "{asking:?}: the person has set a breakpoint");
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asking:?}: {}", told_by(&asked));
        assert!(question.get("id").is_some_and(Value::is_u64) && is_there(), "{asking:?}: {question}");
        let seventh = [("file", inside.as_str()), ("line", "7")];
        let at_a_line = AT_A_LINE.map(|id| (id, &seventh[..]));
        for (id, pairs) in at_a_line.into_iter().chain(FOR_ALL.map(|id| (id, &[][..]))).chain(OTHERS) {
            let outcome = shell.run_as_an_agent(&[RUN_PROGRAMS.name], id, pairs);
            assert_eq!(shell.state("shell.question").get("id"), question.get("id"), "{asking:?} asked, {id} {pairs:?}: {}", told_by(&outcome));
            assert!(is_there(), "{asking:?} asked, {id} {pairs:?}: the breakpoint is gone: {}", told_by(&outcome));
        }
    }
}

/// Covers MCPOPTIONS-059 and AGENTS.md rule 63: an agent that names a file outside its folders is refused in the words of the specification, however it writes
/// the path, whether or not the file exists and whatever it may do. Nothing changes: no breakpoint, no document and no file. Waits for the feature
/// "breakpoints".
#[test]
fn run_when_an_agent_names_a_file_outside_its_folders_should_refuse_it_in_the_same_words_whether_it_exists() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let existing = whole_spellings(&shell.path(""), OUTSIDE);
    let missing = whole_spellings(&shell.path(""), MISSING);
    shell.run_as_a_person(SET, &[("file", &shell.inside()), ("line", "5")]);
    let there = shell.wait_for_breakpoints(&[breakpoint(INSIDE, 5, true)]);
    let before = shell.left_alone();

    for id in AT_A_LINE {
        for path in existing.iter().chain(&missing) {
            for permissions in [&[][..], &every_permission] {
                // Act
                let outcome = shell.run_as_an_agent(permissions, id, &[("file", path), ("line", OUTSIDE_LINE_TEXT)]);

                // Assert
                assert_eq!(failure(&outcome), OUTSIDE_REFUSAL, "{id} {path} with {permissions:?}: {}", told_by(&outcome));
                assert_eq!(shell.left_alone(), before, "{id} {path} with {permissions:?}: something changed");
            }
        }
    }
    assert_eq!(there, [breakpoint(INSIDE, 5, true)], "the person has set a breakpoint");
    assert!(!shell.path("elsewhere").join(MISSING).exists(), "the file that does not exist was made");
}

/// Covers MCPOPTIONS-059 and AGENTS.md rule 63 for relative paths that lead out of the folder they begin in: they are refused with the same words whether or
/// not the file exists, and nothing changes. Waits for the feature "breakpoints".
#[test]
fn run_when_an_agent_names_a_file_by_a_relative_way_out_should_refuse_it_alike_whether_it_exists() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let before = shell.left_alone();
    let with_backslashes = RELATIVE_WAYS_OUT.map(|way| way.replace('/', "\\"));
    let ways: Vec<&str> = RELATIVE_WAYS_OUT.into_iter().chain(with_backslashes.iter().filter(|_| cfg!(windows)).map(String::as_str)).collect();

    for id in AT_A_LINE {
        for way in &ways {
            // Act
            let [existing, missing] =
                [OUTSIDE, MISSING].map(|name| shell.run_as_an_agent(&[], id, &[("file", &format!("{way}{name}")), ("line", OUTSIDE_LINE_TEXT)]));

            // Assert
            assert!(!failure(&existing).is_empty(), "{id} {way}: {}", told_by(&existing));
            assert_eq!(alike(&missing), alike(&existing), "{id} {way}: the words tell whether the file exists");
            assert_eq!(shell.left_alone(), before, "{id} {way}: something changed");
        }
    }
}

/// Covers MCPOPTIONS-059 and AGENTS.md rule 63 for paths that name a device, a pipe or a file on another computer: an agent is refused whatever it may do, and
/// nothing changes. That nothing behind them is touched cannot be seen from here. Waits for the feature "breakpoints".
#[test]
fn run_when_an_agent_names_a_device_a_pipe_or_another_computer_should_refuse_it() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let every_permission = shell.every_permission();
    let before = shell.left_alone();

    for id in AT_A_LINE {
        for path in NO_FILES_OF_THIS_COMPUTER {
            for permissions in [&[][..], &every_permission] {
                // Act
                let outcome = shell.run_as_an_agent(permissions, id, &[("file", path), ("line", "1")]);

                // Assert
                assert!(failure(&outcome).starts_with(REFUSED), "{id} {path} with {permissions:?}: {}", told_by(&outcome));
                assert_eq!(shell.left_alone(), before, "{id} {path} with {permissions:?}: something changed");
            }
        }
    }
}

/// Covers MCPOPTIONS-059 for a link in the solution's folder that leads out of it, which only the disk can tell: an agent sets no breakpoint there and changes
/// none that a person set through the link, and what it is told is the same whether or not the file exists. Waits for the feature "breakpoints".
#[test]
fn run_when_a_link_leads_out_of_the_folders_of_an_agent_should_change_nothing_behind_it() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    shell.link_outside().expect("the folder can be linked");
    let place_of = |name: &str| shell.argument(&format!("work/link/{name}"));
    shell.run_as_a_person(SET, &[("file", &place_of(OUTSIDE)), ("line", OUTSIDE_LINE_TEXT)]);
    let expected = vec![breakpoint(OUTSIDE, OUTSIDE_LINE, true)];
    let there = shell.wait_for_breakpoints(&expected);

    for id in AT_A_LINE {
        // Act
        let [existing, missing] = [OUTSIDE, MISSING].map(|name| shell.run_as_an_agent(&[], id, &[("file", &place_of(name)), ("line", OUTSIDE_LINE_TEXT)]));

        // Assert
        assert_eq!(shell.breakpoints(), expected, "{id}: {}", told_by(&existing));
        assert_eq!(is_done(&missing), is_done(&existing), "{id}: {} and {}", told_by(&missing), told_by(&existing));
        assert_eq!(alike(&missing), alike(&existing), "{id}: the words tell whether the file exists");
    }
    assert_eq!(there, expected, "the person has set a breakpoint through the link");
}

/// Covers BREAKPOINT-051 and AGENTS.md rule 63: the breakpoints that a person set outside the folders of an agent stay as they are, whichever command the agent
/// runs for every breakpoint, with Run Programs on. Those in the solution's folder change. Waits for the feature "breakpoints".
#[test]
fn run_when_an_agent_changes_every_breakpoint_should_leave_those_outside_its_folders_as_they_are() {
    for (id, is_enabled) in [(DISABLE_ALL, true), (ENABLE_ALL, false)] {
        // Arrange
        let shell = DebugLimitsShell::new().expect("the workbench opens");
        let places = [(shell.inside(), "5"), (shell.outside(), OUTSIDE_LINE_TEXT)];
        for (file, line) in &places {
            shell.run_as_a_person(SET, &[("file", file), ("line", line)]);
            if !is_enabled {
                shell.run_as_a_person(DISABLE, &[("file", file), ("line", line)]);
            }
        }
        let before = vec![breakpoint(INSIDE, 5, is_enabled), breakpoint(OUTSIDE, OUTSIDE_LINE, is_enabled)];
        let there = shell.wait_for_breakpoints(&before);
        let after = vec![breakpoint(INSIDE, 5, !is_enabled), breakpoint(OUTSIDE, OUTSIDE_LINE, is_enabled)];

        // Act
        let outcome = shell.run_as_an_agent(&[RUN_PROGRAMS.name], id, &[]);

        // Assert
        assert_eq!(there, before, "{id}: the person has set two breakpoints");
        assert_eq!(shell.wait_for_breakpoints(&after), after, "{id}: {}", told_by(&outcome));
        assert!(!told_by(&outcome).contains(OUTSIDE), "{id}: {}", told_by(&outcome));
    }
}

/// Covers BREAKPOINT-050 and MCPOPTIONS-059: an agent cannot toggle a breakpoint at the caret of a document from outside its folders, which a person has open,
/// and cannot take away the one that the person set there. The person can. Waits for the feature "breakpoints".
#[test]
fn run_when_the_caret_is_in_a_file_outside_the_folders_of_an_agent_should_refuse_to_toggle_there() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let opened = shell.run_as_a_person("file.open-file", &[("path", &shell.outside())]);

    // Act
    let on_an_empty_line = shell.run_as_an_agent(&shell.every_permission(), TOGGLE, &[]);
    let after_the_first = shell.breakpoints();
    let setting = shell.run_as_a_person(TOGGLE, &[]);
    let set_by_the_person = shell.breakpoints();
    let on_the_breakpoint = shell.run_as_an_agent(&shell.every_permission(), TOGGLE, &[]);

    // Assert
    assert_eq!((opened, shell.active_file()), (CommandOutcome::Completed, OUTSIDE.to_owned()), "a person has the file open");
    assert_eq!(failure(&on_an_empty_line), OUTSIDE_REFUSAL, "{}", told_by(&on_an_empty_line));
    assert_eq!(after_the_first, Vec::new(), "the agent has set a breakpoint");
    assert!(is_done(&setting), "the person toggles at the next statement below the caret (BREAKPOINT-003): {}", told_by(&setting));
    assert!(matches!(set_by_the_person.as_slice(), [(name, _, _)] if name == OUTSIDE), "{set_by_the_person:?}");
    assert_eq!(failure(&on_the_breakpoint), OUTSIDE_REFUSAL, "{}", told_by(&on_the_breakpoint));
    assert_eq!(shell.breakpoints(), set_by_the_person, "the breakpoint of the person changed");
}

/// Covers BREAKPOINT-051 and AGENTS.md rule 63: of a breakpoint outside its folders an agent reads nothing, neither the path nor the line, in no state, also
/// while the user is asked whether every breakpoint is to be deleted. The person's window has both breakpoints. Waits for the feature "breakpoints".
#[test]
fn state_when_a_person_has_a_breakpoint_outside_the_folders_of_an_agent_should_tell_the_agent_nothing_of_it() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    shell.run_as_a_person(SET, &[("file", &shell.inside()), ("line", "5")]);
    shell.run_as_a_person(SET, &[("file", &shell.outside()), ("line", OUTSIDE_LINE_TEXT)]);
    let both = vec![breakpoint(INSIDE, 5, true), breakpoint(OUTSIDE, OUTSIDE_LINE, true)];
    let there = shell.wait_for_breakpoints(&both);

    for is_asked in [false, true] {
        if is_asked {
            let asking = shell.run_as_a_person(DELETE_ALL, &[]);
            assert!(matches!(asking, CommandOutcome::Asked { .. }), "{}", told_by(&asking));
        }

        // Act
        let read = shell.state_for(AGENT, BREAKPOINTS);

        // Assert
        assert_eq!(shell.breakpoints_for(AGENT), [breakpoint(INSIDE, 5, true)], "asked: {is_asked}: {read}");
        assert!(!holds_number(&read, OUTSIDE_LINE), "asked: {is_asked}: {read}");
        for word in [OUTSIDE, "elsewhere"] {
            assert_eq!(shell.states_telling_an_agent(word), Vec::<&str>::new(), "asked: {is_asked}: the states with {word}");
        }
    }
    assert_eq!(there, both, "the person has set two breakpoints");
}

/// Covers MCPOPTIONS-059: the folders of its command line belong to the connection of an agent. The one that was given the folder reads the breakpoint there
/// and changes it; another connection does neither. Waits for the feature "breakpoints".
#[test]
fn run_when_a_connection_was_given_a_folder_should_let_only_its_agent_use_the_breakpoints_there() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(shell.path("elsewhere")).follow();
    shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let outside = shell.outside();
    let place = [("file", outside.as_str()), ("line", OUTSIDE_LINE_TEXT)];
    let [enabled, disabled] = [true, false].map(|is_enabled| vec![breakpoint(OUTSIDE, OUTSIDE_LINE, is_enabled)]);

    // Act
    let setting = shell.run_for(given, &[], SET, &place);
    let after_setting = shell.wait_for_breakpoints(&enabled);
    let read = [given, other].map(|agent| shell.breakpoints_for(agent));
    let refused = shell.run_for(other, &[], DISABLE, &place);
    let after_the_refusal = shell.breakpoints();
    let disabling = shell.run_for(given, &[], DISABLE, &place);

    // Assert
    assert!(is_done(&setting) && is_done(&disabling), "{}, {}", told_by(&setting), told_by(&disabling));
    assert_eq!(after_setting, enabled);
    assert_eq!(read, [enabled.clone(), Vec::new()], "what the two agents read");
    assert_eq!((failure(&refused), after_the_refusal), (OUTSIDE_REFUSAL, enabled), "the agent without the folder: {}", told_by(&refused));
    assert_eq!(shell.wait_for_breakpoints(&disabled), disabled);
}

/// Covers BREAKPOINT-050 with a line that no text has: each command for one breakpoint fails with a message, and nothing changes. Waits for the feature
/// "breakpoints".
#[test]
fn run_when_the_line_is_no_line_should_fail_with_a_message_and_change_nothing() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let inside = shell.inside();
    shell.run_as_a_person(SET, &[("file", &inside), ("line", "5")]);
    let there = shell.wait_for_breakpoints(&[breakpoint(INSIDE, 5, true)]);
    let before = shell.left_alone();
    let very_long = "9".repeat(100_000);

    for id in AT_A_LINE {
        for line in NO_LINES.into_iter().chain([very_long.as_str()]) {
            // Act
            let outcome = shell.run_as_an_agent(&[], id, &[("file", &inside), ("line", line)]);

            // Assert
            let start: String = line.chars().take(30).collect();
            assert!(!failure(&outcome).is_empty(), "{id} at {start:?}: {outcome:?}");
            assert_eq!(shell.left_alone(), before, "{id} at {start:?}: something changed");
        }
    }
    assert_eq!(there, [breakpoint(INSIDE, 5, true)], "the person has set a breakpoint");
}

/// Covers BREAKPOINT-003, "or nowhere if there is none", and AGENTS.md rule 30: a breakpoint beyond the end of an open file is set nowhere, and the command
/// does not look as if it had set one. Waits for the feature "breakpoints".
#[test]
fn run_when_the_line_is_beyond_the_end_of_the_file_should_fail_and_set_no_breakpoint() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let inside = shell.inside();
    let opened = shell.run_as_a_person("file.open-file", &[("path", &inside)]);
    let before = shell.left_alone();

    for id in [SET, TOGGLE] {
        for line in LINES_BEYOND_THE_END {
            // Act
            let outcome = shell.run_as_an_agent(&[], id, &[("file", &inside), ("line", line)]);

            // Assert
            assert!(!failure(&outcome).is_empty(), "{id} at {line}: {outcome:?}");
            assert_eq!(shell.left_alone(), before, "{id} at {line}: something changed");
        }
    }
    assert_eq!(opened, CommandOutcome::Completed, "a person has the file open");
}

/// Covers BREAKPOINT-050 with files that are none: missing, empty, with characters that no name has, a folder, and a name of 100,000 characters. No breakpoint
/// is set, no command pretends to know nothing of the arguments, and the next one with a real file works. Waits for the feature "breakpoints".
#[test]
fn run_when_the_file_is_no_file_should_set_no_breakpoint_and_go_on_working() {
    // Arrange
    let shell = DebugLimitsShell::new().expect("the workbench opens");
    let folder = shell.argument("work");
    let inside = shell.inside();
    let [with_a_null, very_long] = [format!("{inside}\0"), format!("{folder}/{}.cs", "a".repeat(100_000))];
    let must_fail: [Vec<(&str, &str)>; 5] =
        [vec![], vec![("line", "5")], vec![("file", &inside)], vec![("file", ""), ("line", "5")], vec![("file", &with_a_null), ("line", "5")]];
    let may_fail_later: [Vec<(&str, &str)>; 2] = [vec![("file", &folder), ("line", "5")], vec![("file", &very_long), ("line", "5")]];
    let before = shell.left_alone();

    for id in [SET, REMOVE, ENABLE, DISABLE] {
        for (index, pairs) in must_fail.iter().chain(&may_fail_later).enumerate() {
            // Act
            let outcome = shell.run_as_an_agent(&[], id, pairs);

            // Assert
            let has_failed = !failure(&outcome).is_empty();
            let is_known = !matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. });
            assert!(has_failed || (index >= must_fail.len() && is_known), "{id}, the arguments number {index}: {outcome:?}");
            assert_eq!(shell.left_alone(), before, "{id}, the arguments number {index}: something changed");
        }
    }
    let working = shell.run_as_an_agent(&[], SET, &[("file", &inside), ("line", "5")]);
    let expected = vec![breakpoint(INSIDE, 5, true)];
    assert_eq!(shell.wait_for_breakpoints(&expected), expected, "{}", told_by(&working));
}
