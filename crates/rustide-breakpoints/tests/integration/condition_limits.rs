//! Integration tests for what an agent may do with the settings of a breakpoint (BREAKPOINT-088), beside those of the whole application.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Sets or clears the conditions.
const CONDITIONS: &str = "debug.set-breakpoint-conditions";
/// Sets or clears the message.
const ACTION: &str = "debug.set-breakpoint-action";
/// Says whether the breakpoint is switched off once hit.
const ONCE_HIT: &str = "debug.set-breakpoint-once-hit";
/// Says which breakpoint has to be hit before.
const DEPENDENCY: &str = "debug.set-breakpoint-dependency";

/// What an agent is told when a breakpoint that it may not use has to do with what a breakpoint waits for.
const ONLY_THE_USER: &str = "Only the user can change what this breakpoint waits for.";

/// The shell with breakpoints on the lines 4, 5 and 7 of the file in the solution, and one on line 5 of a file that an agent may not use.
struct LimitedShell {
    /// The shell.
    shell: BreakpointsShell,
    /// The path of the file in the solution.
    inside: String,
    /// The path of the other file.
    outside: String,
}

impl LimitedShell {
    /// Sets up the shell.
    ///
    /// # Errors
    ///
    /// Returns why it could not be set up.
    fn new() -> Result<Self, String> {
        let shell = BreakpointsShell::new()?;
        let outside = shell.files.write("Till/Till.cs", CART);
        for (path, line) in [(shell.cart(), 4), (shell.cart(), 5), (shell.cart(), 7), (outside.clone(), 5)] {
            shell.run_at("debug.set-breakpoint", &path, line);
        }
        let inside = shell.cart().to_string_lossy().into_owned();
        Ok(Self { shell, inside, outside: outside.to_string_lossy().into_owned() })
    }

    /// Lets the breakpoint on `line` of `file` wait for the one on `awaited_line` of `awaited_file`, as the user does.
    fn let_wait(&self, (file, line): (&str, &str), (awaited_file, awaited_line): (&str, &str)) {
        self.shell.run(DEPENDENCY, &[("file", file), ("line", line), ("awaitedFile", awaited_file), ("awaitedLine", awaited_line)]);
    }

    /// Returns all that the user reads of the breakpoints.
    fn states(&self) -> [Value; 2] {
        ["debug.breakpoints", "breakpoints.window"].map(|state| self.shell.state(state))
    }
}

/// Returns why the command with `outcome` did not do what it does, or nothing when it did.
fn refusal(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// Covers BREAKPOINT-088 and ADR 0006, point 2: the conditions and the message need Run Programs of an agent, also to clear them. The other two commands need
/// it for a breakpoint that has one of these.
#[test]
fn commands_when_an_agent_runs_them_should_need_run_programs_for_what_runs_code() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, file) = (&limited.shell, limited.inside.as_str());
    shell.run(CONDITIONS, &[("file", file), ("line", "5"), ("expression", "isFull")]);
    let before = limited.states();
    let cases =
        [(CONDITIONS, "7", true), (ACTION, "7", true), (ONCE_HIT, "5", true), (DEPENDENCY, "5", true), (ONCE_HIT, "7", false), (DEPENDENCY, "7", false)];

    for (command, line, needs_it) in cases {
        // Act
        let without = shell.run_as_agent(&[], command, &[("file", file), ("line", line)]);
        let after = limited.states();
        let with = shell.run_as_agent(&["Run Programs"], command, &[("file", file), ("line", line)]);

        // Assert
        assert_eq!(refusal(&without).contains("needs the permission Run Programs"), needs_it, "{command} on line {line}: {without:?}");
        assert_eq!((after, with), (before.clone(), CommandOutcome::Completed), "{command} on line {line}");
    }
}

/// Covers BREAKPOINT-088: only what a command really switches on counts. A breakpoint with an expression that is on already needs nothing, neither by itself
/// nor in a group whose other breakpoint is switched on.
#[test]
fn switching_on_when_the_breakpoint_that_runs_code_is_on_already_should_need_nothing() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, file) = (&limited.shell, limited.inside.as_str());
    for line in [4, 5] {
        shell.run_at("debug.add-to-new-breakpoint-group", &shell.cart(), line);
        shell.run("breakpoints.set-dialog-text", &[("text", "Slow")]);
        shell.run("breakpoints.confirm-dialog", &[]);
    }
    shell.run(CONDITIONS, &[("file", file), ("line", "5"), ("expression", "isFull")]);
    shell.run_at("debug.disable-breakpoint", &shell.cart(), 4);

    // Act
    let alone = shell.run_as_agent(&[], "debug.enable-breakpoint", &[("file", file), ("line", "5")]);
    let in_group = shell.run_as_agent(&[], "breakpoints.set-enabled", &[("group", "Slow"), ("on", "true")]);

    // Assert
    assert_eq!((alone, in_group), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(shell.lines().iter().all(|(_, is_on)| *is_on), "{:?}", shell.lines());
}

/// Covers BREAKPOINT-088: what a breakpoint waits for is the user's when the agent may not use that. It can be neither replaced nor cleared, whatever the agent
/// may do, and is still there afterwards. The words name nothing.
#[test]
fn set_dependency_when_the_breakpoint_waits_for_a_hidden_one_should_be_refused_to_an_agent() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, file) = (&limited.shell, limited.inside.as_str());
    limited.let_wait((file, "5"), (&limited.outside, "5"));
    let before = limited.states();
    let place = [("file", file), ("line", "5")];
    let replacing = [place[0], place[1], ("awaitedFile", file), ("awaitedLine", "7")];

    for permissions in [&[][..], &["Run Programs"]] {
        // Act
        let outcomes = [&place[..], &replacing].map(|pairs| shell.run_as_agent(permissions, DEPENDENCY, pairs));

        // Assert
        assert_eq!(outcomes.each_ref().map(refusal), [ONLY_THE_USER; 2], "with {permissions:?}");
        assert_eq!(limited.states(), before, "with {permissions:?}");
    }
    assert_eq!(shell.run(DEPENDENCY, &place), CommandOutcome::Completed, "the user can clear it");
    assert_eq!(shell.run_as_agent(&[], DEPENDENCY, &replacing), CommandOutcome::Completed, "nothing hidden is waited for any more");
}

/// Covers BREAKPOINT-086 and BREAKPOINT-088: a circle through a breakpoint that the agent may not use is refused in the words for such a breakpoint, one that
/// it sees as a whole in the usual ones, and waiting for a breakpoint that waits for a hidden one is no circle.
#[test]
fn set_dependency_when_a_circle_goes_through_a_hidden_breakpoint_should_be_refused_in_the_same_words() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, file) = (&limited.shell, limited.inside.as_str());
    limited.let_wait((file, "5"), (&limited.outside, "5"));
    limited.let_wait((&limited.outside, "5"), (file, "7"));
    let before = limited.states();
    let wait = |line, awaited| shell.run_as_agent(&[], DEPENDENCY, &[("file", file), ("line", line), ("awaitedFile", file), ("awaitedLine", awaited)]);

    // Act
    let (hidden_circle, own_circle) = (wait("7", "5"), wait("7", "7"));
    let after = limited.states();
    let no_circle = wait("4", "5");

    // Assert
    assert_eq!(refusal(&hidden_circle), ONLY_THE_USER);
    assert!(refusal(&own_circle).contains("wait for itself"), "{own_circle:?}");
    assert_eq!((after, no_circle), (before, CommandOutcome::Completed));
}

/// Covers BREAKPOINT-055 and BREAKPOINT-088: the refusal about a file comes before the one about a permission, for the breakpoint that is changed and for the
/// one that is waited for. So an agent without the permission is told the same as for a breakpoint that runs nothing.
#[test]
fn commands_when_a_file_and_a_permission_are_missing_should_tell_of_the_file() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, inside, outside) = (&limited.shell, limited.inside.as_str(), limited.outside.as_str());
    for file in [inside, outside] {
        shell.run(CONDITIONS, &[("file", file), ("line", "5"), ("expression", "isFull")]);
    }
    let before = limited.states();
    let cases = [
        (ONCE_HIT, vec![("file", outside), ("line", "5"), ("on", "true")]),
        (DEPENDENCY, vec![("file", outside), ("line", "5")]),
        (DEPENDENCY, vec![("file", inside), ("line", "5"), ("awaitedFile", outside), ("awaitedLine", "5")]),
        (DEPENDENCY, vec![("file", inside), ("line", "7"), ("awaitedFile", outside), ("awaitedLine", "5")]),
    ];

    for (command, pairs) in cases {
        // Act
        let outcome = shell.run_as_agent(&[], command, &pairs);

        // Assert
        assert!(refusal(&outcome).contains("outside the folders AI agents may use"), "{command} {pairs:?}: {outcome:?}");
        assert_eq!(limited.states(), before, "{command} {pairs:?}");
    }
}

/// Covers BREAKPOINT-088: an argument that a command does not take gets no agent around the permission.
#[test]
fn set_once_hit_when_an_agent_names_an_awaited_file_should_still_need_the_permission() {
    // Arrange
    let limited = LimitedShell::new().expect("the shell can be set up");
    let (shell, file) = (&limited.shell, limited.inside.as_str());
    shell.run(ACTION, &[("file", file), ("line", "5"), ("message", "here")]);
    let before = limited.states();

    // Act
    let outcome = shell.run_as_agent(&[], ONCE_HIT, &[("file", file), ("line", "5"), ("on", "true"), ("awaitedFile", &limited.outside)]);

    // Assert
    assert!(refusal(&outcome).contains("needs the permission Run Programs"), "{outcome:?}");
    assert_eq!((limited.states(), json!(shell.lines().len())), (before, json!(4)));
}
