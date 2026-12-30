//! Behavior tests for the question before a difference is undone when an agent's answer to it is refused, and for the commands for selected lines in a
//! comparison that is closed to an agent (specs/editor/comparison.md, COMPARE-108; specs/git/connections-to-other-features.md, GITLINK-046 and GITLINK-047).

use std::collections::BTreeMap;

use rustide_commands::CommandOutcome;
use rustide_user_interface::OUTSIDE_REFUSAL;

use crate::{
    compared_commits_shell::{OKAPI, TAPIR},
    compared_parts_shell::{ADDED, ComparedPartsShell, UNDO, text_after},
};

/// Covers COMPARE-108 and GITBASE-085: a link refuses the agent's `undo` after the question has closed. It opens again for the person also when an agent ran
/// the command, and the answer of the person undoes the difference.
#[test]
fn answer_question_when_the_agent_that_caused_it_is_refused_should_ask_the_person_again() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, TAPIR).expect("the comparison opens");
    parts.permit_all_but(&[]);
    parts.run_as_an_agent(UNDO, &parts.arguments(TAPIR, ADDED));
    let first = parts.question()["id"].clone();
    parts.versions.compared.lead_lane_outside().expect("the folder can be replaced");

    // Act
    let told = parts.answer_as_an_agent("undo");
    let again = parts.question();
    let answered = parts.answer_as_a_person("undo");

    // Assert
    assert!(first.is_u64() && again["id"].is_u64() && first != again["id"], "{told}: {first}, {again}");
    assert_eq!(answered, CommandOutcome::Completed);
    assert_eq!(parts.changed_text(UNDO, TAPIR), text_after(UNDO, TAPIR, ADDED));
}

/// Covers GITLINK-046, GITLINK-047 and MCPOPTIONS-059: in a comparison of a file outside the agent's folders it is told so by every command for the selected
/// lines, whichever side has the keyboard, and not that there is nothing to act on.
#[test]
fn range_commands_when_the_compared_file_is_closed_to_the_agent_should_say_so_first() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, OKAPI).expect("the comparison opens");
    parts.permit_all_but(&[]);
    let before = parts.right_text();

    for _ in 0..2 {
        for command in ["git.stage-selected-range", "git.revert-selected-range", "git.copy-permalink"] {
            // Act
            let told = parts.run_as_an_agent(command, &BTreeMap::new());

            // Assert
            assert!(told.contains(OUTSIDE_REFUSAL), "{command}: {told}");
            assert!(!parts.is_asked_before_undoing(), "{command}");
        }
        parts.run_as_a_person("comparison.switch-side", &BTreeMap::new());
    }
    assert_eq!(parts.right_text(), before);
}
