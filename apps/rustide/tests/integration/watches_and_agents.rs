//! Integration tests for what a connected agent may do with the windows Watch 1 to Watch 4 in the whole workbench (VARIABLES-095, VARIABLES-121).

use rustide_automation::RunOutcome;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::variables_limits_shell::{VariablesLimitsShell, plain, read_over, rows_in, run_over, text_in};

/// The state of the window Watch 1.
const WATCH: &str = "debug.watch-1";

/// Covers VARIABLES-095 and VARIABLES-121 with AGENTS.md rule 62: a connected agent is refused with the name of the permission that it lacks and learns nothing
/// of the list. With both permissions it adds a watch, reads its value and removes it.
#[test]
fn run_when_an_agent_works_with_the_watches_should_need_the_permissions() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![plain("Nail", "\"axolotl\"", "string")]).expect("the program pauses");
    paused.shell.fake_adapter.set_values("Nail", &["\"axolotl\""]);
    let client = paused.connect();
    paused.switch("mcp.general", "mcp.enabled", true).expect("the user switches MCP on");
    let add = || run_over(&paused, &client, "watch.add", &[("expression", "Nail"), ("window", "watch-1")]);

    // Act
    let shown = run_over(&paused, &client, "view.watch-1", &[]);
    let (refused, withheld) = (add(), read_over(&paused, &client, WATCH, None));
    for setting in ["mcp.allow-read-program-contents", "mcp.allow-run-and-profile-programs"] {
        paused.switch("mcp.dangerous-actions", setting, true).expect("the user switches the permission on");
    }
    let added = add();
    let first = |state: &Value| rows_in(state).into_iter().next().unwrap_or_default();
    let has_value = paused.wait_until(|waiting| text_in(&first(&waiting.shell.state(WATCH)), "value") == "\"axolotl\"");
    let read = read_over(&paused, &client, WATCH, None);
    let removed = run_over(&paused, &client, "watch.remove", &[("row", &text_in(&first(&read), "id")), ("window", "watch-1")]);

    // Assert
    let is_done = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(is_done(&shown), "{shown:?}");
    assert!(matches!(&refused, Some(RunOutcome::Failed { message }) if message.contains(RUN_PROGRAMS.name)), "{refused:?}");
    assert!(text_in(&withheld, "withheld").contains(READ_PROGRAM_OUTPUT.name) && withheld.get("rowCount").is_none(), "{withheld}");
    assert!(is_done(&added) && has_value && is_done(&removed), "{added:?}, {read}, {removed:?}");
    assert_eq!(text_in(&first(&read), "name"), "Nail");
    assert_eq!(paused.shell.state(WATCH).get("rowCount"), Some(&json!(0)));
}
