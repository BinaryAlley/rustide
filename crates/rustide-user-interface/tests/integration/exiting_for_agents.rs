//! Behavior tests for an agent that exits Rustide while files are still being written (specs/shell/exiting.md, EXITING-020; specs/options/mcp-page.md,
//! MCPOPTIONS-041).

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, EXIT_RUSTIDE, ExitProgress,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::Value;

use crate::{file_command_shell::FileCommandShell, finishing_feature::progress};

/// Runs the command `id` with `pairs` as an agent that may exit Rustide.
fn run_as_agent(shell: &FileCommandShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [EXIT_RUSTIDE.name].into(), run));
    shell.context.run_until_parked();
    outcome
}

/// Covers EXITING-020 with MCPOPTIONS-041, "What has not started is checked again when its turn comes": an agent answers Save before Rustide exits, and MCP is
/// switched off while the file is written. The file stays written, and Rustide stays open.
#[test]
fn answer_question_when_mcp_is_switched_off_while_an_agent_saves_before_exiting_should_exit_only_while_it_is_on() {
    for is_on in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[EXIT_RUSTIDE.name]);
        });
        shell.context.run_until_parked();
        let document = shell.open(&folder.path().join("a.txt").to_string_lossy());
        shell.change(&document);
        shell.run("file.exit", &[]);
        let gate = shell.hold_saving(&document);
        let number = shell.state("shell.question").get("id").map_or_default(Value::to_string);

        // Act
        let answered = run_as_agent(&shell, "window.answer-question", &[("question", &number), ("answer", "save")]);
        let while_saving = progress(&shell.context);
        shell.context.update(|app| switch_mcp(app, is_on));
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        assert_eq!((answered, while_saving), (CommandOutcome::Completed, ExitProgress::Running), "MCP on: {is_on}");
        assert_eq!(shell.changes_and_saves(&document), Some((false, 1)), "MCP on: {is_on}");
        assert_eq!(progress(&shell.context), if is_on { ExitProgress::Ended } else { ExitProgress::Running }, "MCP on: {is_on}");
    }
}
