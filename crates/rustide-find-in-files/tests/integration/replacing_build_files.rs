//! Behavior tests for what follows from an agent's replacement in closed files, and what it depends on (specs/options/mcp-page.md, MCPOPTIONS-041 and
//! MCPOPTIONS-061).

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Evaluations, fixtures::switch_mcp};
use rustide_workspace::EvaluationWork;

use crate::{
    agents::{run_as_agent, start_as},
    replace_shell::{AFTER, BEFORE, REPLACE_ALL, UNDO_GLOBAL, has_run, on_disk, three_files},
    replacing_agents::with_permission,
};

/// Covers MCPOPTIONS-061, "What counts as writing": when an agent replaces in a closed file that the build reads, or takes such a replacement back, nothing is
/// built for an agent without Open Solutions any more. What a person replaces does not count, until an agent takes that back.
#[test]
fn replace_all_when_a_closed_file_is_read_by_the_build_should_count_as_written_only_by_an_agent() {
    for is_agent in [false, true] {
        // Arrange
        let (mut files, _) = three_files();
        let targets = files.write("Shop/App/Directory.Build.targets", BEFORE);
        files.add_project("Targets", &["Shop/App/Directory.Build.targets"]);
        let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
        let is_open = || shell.context.read(|app| Evaluations::is_open_to_agents(app, EvaluationWork::Build));
        let at_first = is_open();
        let options = [("text", "Total"), ("newText", "Sum"), ("lookIn", "entire-solution")];

        // Act
        let replaced = if is_agent { run_as_agent(&shell, REPLACE_ALL, &options) } else { shell.run(REPLACE_ALL, &options) };
        let after_replacing = (on_disk(&targets), is_open());
        let undone = run_as_agent(&shell, UNDO_GLOBAL, &[]);

        // Assert
        assert!(at_first, "agent: {is_agent}: nothing was written yet");
        assert!(matches!(replaced, CommandOutcome::Started { .. }) && has_run(&undone), "agent: {is_agent}: {replaced:?}, {undone:?}");
        assert_eq!(after_replacing, (AFTER.to_owned(), !is_agent), "agent: {is_agent}: after replacing");
        assert_eq!((on_disk(&targets), is_open()), (BEFORE.to_owned(), false), "agent: {is_agent}: after the agent has taken it back");
    }
}

/// Covers MCPOPTIONS-041, "What has not started is checked again when its turn comes": an agent's replacement waits until the one before it has ended. When MCP
/// is off by then, it writes nothing.
#[test]
fn replace_all_when_mcp_is_switched_off_while_an_agent_waits_for_another_replacement_should_write_only_while_it_is_on() {
    for is_on in [true, false] {
        // Arrange
        let (files, paths) = three_files();
        let (shell, _settings) = with_permission(&files).expect("the shell can be set up");
        let first = shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
        let second = start_as(&shell, None, REPLACE_ALL, &[("text", "one"), ("newText", "two"), ("lookIn", "entire-solution")]);

        // Act
        shell.context.update(|app| switch_mcp(app, is_on));
        shell.settle();

        // Assert
        assert!(has_run(&first) && has_run(&second), "MCP on: {is_on}: {first:?}, {second:?}");
        let written = paths.iter().filter(|path| on_disk(path).starts_with("two")).count();
        assert_eq!(written, if is_on { paths.len() } else { 0 }, "MCP on: {is_on}: the files that the agent has changed");
    }
}
