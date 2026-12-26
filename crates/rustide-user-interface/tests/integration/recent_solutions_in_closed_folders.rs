//! Behavior tests for what an agent reads of recent solutions in folders that are closed to agents, and in which words (specs/shell/recent-solutions.md,
//! RECENTSLN-013; specs/options/mcp-page.md, MCPOPTIONS-054).

use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, FolderPlace, StateRegistry, fixtures::switch_mcp};
use serde_json::{Value, json};

use crate::recent_solutions::RecentShell;

/// The agent, which was given the folder with all solutions.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// Returns the state `state` as the agent reads it.
fn read_by_the_agent(recent: &RecentShell, state: &str) -> Value {
    let origin = CommandOrigin::Agent(Some(AGENT));
    recent.shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reader| StateRegistry::read(reader, state))).unwrap_or_default()
}

/// Covers RECENTSLN-013 with MCPOPTIONS-054: a solution in a closed folder counts as outside, although the folder around it is one of the agent's. The place
/// stays in front of the text of the menu, and the state says why the path is not there in the words of other states.
#[test]
fn read_when_a_solution_is_in_a_closed_folder_should_withhold_it() {
    // Arrange
    let recent = RecentShell::new(&["Zanzibar", "Harbor"]).expect("the shell can be set up");
    let given = FolderPlace::new(recent.folder.path()).follow();
    recent.shell.context.update(|app| {
        switch_mcp(app, true);
        AgentFolders::give(app, AGENT, vec![given]);
    });
    let before = read_by_the_agent(&recent, "shell.recentSolutions");
    let closed = ClosedFolder::new(recent.folder.path().join("Zanzibar"), "This did not run. The keys are closed.").follow();

    // Act
    recent.shell.context.update(|app| ClosedFolders::close(app, closed));
    let after = read_by_the_agent(&recent, "shell.recentSolutions");

    // Assert
    let of_the_person = recent.shell.state("shell.recentSolutions");
    assert_eq!(before, of_the_person, "nothing is closed yet");
    assert_eq!(after[0], of_the_person[0]);
    let words = "The text is not shown, because the file is in a folder that is closed to AI agents.";
    assert_eq!(after[1], json!({ "place": 2, "withheld": words }));
    let menus = read_by_the_agent(&recent, "shell.menus").to_string();
    assert!(menus.contains("\"2 A solution outside the folders AI agents may use\"") && !menus.contains("Zanzibar"), "{menus}");
}
