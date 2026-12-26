//! Behavior tests for an agent's Git operation whose turn has come and that waits for its documents to be saved (specs/git/shared-behavior.md, GITBASE-102;
//! specs/options/mcp-page.md, MCPOPTIONS-041).

use rustide_git::ASK_BEFORE_USING_UNSAVED_FILES;
use rustide_user_interface::{SettingsRegistry, fixtures::switch_mcp};
use serde_json::{Value, json};

use crate::{
    agent_folders::{described, run_as_agent, window_above_the_solution},
    agent_folders_links::question,
    branches_questions::open_changed,
    changes_window::modified,
};

/// Covers GITBASE-102, "before a document is saved for it and before Git starts, everything is checked": an agent's Stage All waits for the question which
/// version of a file is kept, which is open for as long as the user likes. When MCP is off by the time the person has answered, Git does not start.
#[test]
fn stage_all_when_mcp_is_switched_off_while_a_person_is_asked_about_a_file_should_start_only_while_it_is_on() {
    for is_on in [true, false] {
        // Arrange
        let mut shell = window_above_the_solution(vec![modified("Shop/first.txt")]).git.shell;
        let document = open_changed(&mut shell, "first.txt");
        document.update(&mut shell.context, |view, _| view.change_on_disk("theirs"));
        shell.context.update(|app| SettingsRegistry::set(app, &ASK_BEFORE_USING_UNSAVED_FILES, false));
        let outcome = run_as_agent(&shell, None, &[], "git.stage-all", &[]);
        let asked = question(&shell);
        let number = asked.get("id").map_or_default(Value::to_string);

        // Act
        shell.context.update(|app| switch_mcp(app, is_on));
        shell.run("window.answer-question", &[("question", &number), ("answer", "save-mine")]);
        let started = shell.next_operation().map(|operation| described(operation.operation()));

        // Assert
        assert_eq!(asked.get("causedBy"), Some(&json!("agent")), "MCP on: {is_on}: {outcome:?}, {asked}");
        assert_eq!(started.is_some(), is_on, "MCP on: {is_on}: {started:?}");
    }
}
