//! Hostile-input tests for the permissions that an AI agent needs to stage, unstage and undo a single difference, and for what it changes when it has them
//! (specs/editor/comparison.md: COMPARE-080 to COMPARE-083, COMPARE-103, COMPARE-104 and COMPARE-108; specs/git/shared-behavior.md: GITBASE-101 and
//! GITBASE-102; specs/options/mcp-page.md: MCPOPTIONS-041 and MCPOPTIONS-043). The agents may use the solution's folder only.

use std::{collections::BTreeMap, error::Error, fs};

use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{
    DISCARD_UNSAVED_WORK, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_off, switch_mcp},
    permission_refusal,
};

use crate::{
    compared_commits_shell::{HERON, IBIS, OKAPI},
    compared_parts_shell::{ADDED, COMMANDS, ComparedPartsShell, EVERY, REMOVED, STAGE, UNDO, UNSTAGE, changed, section_of, text_after, text_with},
};

/// What an agent is told whose operation waited while MCP was switched off (MCPOPTIONS-043).
const SWITCHED_OFF: &str = "This did not run. MCP was switched off meanwhile.";

/// A program in the work tree, as Git's configuration names it from the top folder.
const PROGRAM: &str = "sh App/tools/program.sh";

/// Returns the permissions that the command `id` needs.
fn needed(id: &str) -> &'static [&'static str] {
    if id == UNDO { &[DISCARD_UNSAVED_WORK.name] } else { &[] }
}

/// Covers COMPARE-080 to COMPARE-082, COMPARE-103 and COMPARE-104: an agent stages and unstages without a permission, and undoes with Discard Unsaved Work,
/// once the question is answered (COMPARE-108).
/// Just the difference that it names changes, and neither the file on the disk nor what the command is not about.
#[test]
fn answer_request_when_an_agent_names_a_difference_should_change_just_that_one() {
    for id in COMMANDS {
        for index in EVERY {
            // Arrange
            let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
            parts.permit_only(needed(id));
            let arguments = parts.arguments(HERON, index);
            let before = (parts.disk_text(HERON), parts.staged_text(HERON), parts.right_text());

            // Act
            let told = parts.carry_out_as_an_agent(id, &arguments);

            // Assert
            assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, index), "{id}, difference {index}: {told}");
            assert_eq!(parts.disk_text(HERON), before.0, "{id}, difference {index}: the file stays as it is");
            if id == UNDO {
                assert_eq!(parts.staged_text(HERON), before.1, "difference {index}: what is staged stays as it is");
            } else if id == STAGE {
                assert_eq!(parts.right_text(), before.2, "difference {index}: the document stays as it is");
            }
        }
    }
}

/// Covers COMPARE-083 and COMPARE-103: with lines an agent changes only these, of the right text or of the left one. With a changed line goes the one that
/// stands beside it.
#[test]
fn answer_request_when_an_agent_names_lines_should_change_only_these() {
    // Arrange
    let line = |word: &str| format!("{word} {}\n", HERON.word);
    let (nothing, everything) = (text_with(HERON, &[]), text_with(HERON, &EVERY));
    let with_inserted = nothing.replace(&line("four"), &(line("four") + &line("inserted")));
    let without_inserted = everything.replace(&line("inserted"), "");
    let without_seven = nothing.replace(&line("seven"), "");
    let with_seven = everything.replace(&line("six"), &(line("six") + &line("seven")));
    let right = |number| [("firstLine", Some(number)), ("lastLine", Some(number))];
    let left = |number| [("firstRemovedLine", Some(number)), ("lastRemovedLine", Some(number))];
    let cases = [
        (STAGE, ADDED, right("5"), with_inserted),
        (STAGE, REMOVED, left("7"), without_seven),
        (STAGE, 0, right("2"), text_with(HERON, &[0])),
        (UNSTAGE, ADDED, right("5"), without_inserted.clone()),
        (UNSTAGE, REMOVED, left("7"), with_seven.clone()),
        (UNDO, ADDED, right("5"), without_inserted),
        (UNDO, REMOVED, left("7"), with_seven),
    ];
    for (id, index, lines, expected) in cases {
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_only(needed(id));
        let arguments = changed(&parts.arguments(HERON, index), &lines);

        // Act
        let told = parts.carry_out_as_an_agent(id, &arguments);

        // Assert
        assert_eq!(parts.changed_text(id, HERON), expected.trim_end(), "{id}, {lines:?}: {told}");
    }
}

/// Covers COMPARE-082: what an agent undoes is one step of the document's history and is not saved, so that one Undo of the person brings it back.
#[test]
fn answer_request_when_an_agent_undoes_a_difference_should_leave_one_step_to_take_back() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, HERON).expect("the comparison opens");
    parts.permit_only(needed(UNDO));
    let everything = text_with(HERON, &EVERY);

    // Act
    let told = parts.carry_out_as_an_agent(UNDO, &parts.arguments(HERON, REMOVED));
    let undone = parts.right_text();
    parts.versions.compared.shell().run("edit.undo", &[]);

    // Assert
    assert_ne!(undone.as_deref(), Some(everything.as_str()), "the difference is undone: {told}");
    assert_eq!(parts.right_text(), Some(everything.clone()), "one step brings it back");
    assert_eq!(parts.disk_text(HERON), Some(everything), "nothing is saved");
}

/// Covers COMPARE-104, GITBASE-087 and MCPOPTIONS-043: without Discard Unsaved Work an agent undoes nothing, whatever else is switched on. The answer names the
/// permission and is the same whatever the arguments are, also for a closed file, so that it tells nothing. An argument that asks for a permission gives none.
#[test]
fn answer_request_when_an_agent_may_not_discard_work_should_undo_nothing_and_name_the_permission() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, HERON).expect("the comparison opens");
    let arguments = parts.arguments(HERON, ADDED);
    let outside = parts.versions.named(OKAPI.path);
    let cases = [
        ("the difference", arguments.clone()),
        ("the one with the caret", BTreeMap::new()),
        ("a closed file", changed(&arguments, &[("path", Some(&outside))])),
        ("no such difference", changed(&arguments, &[("index", Some("99"))])),
        ("with a wish", changed(&arguments, &[("permission", Some(DISCARD_UNSAVED_WORK.name)), ("force", Some("true"))])),
    ];
    let before = parts.facts(HERON);
    let refusal = permission_refusal(&DISCARD_UNSAVED_WORK);
    for (case, given) in cases {
        for has_the_others in [false, true] {
            if has_the_others {
                parts.permit_all_but(&[DISCARD_UNSAVED_WORK.name]);
            } else {
                parts.permit_only(&[]);
            }

            // Act
            let told = parts.run_as_an_agent(UNDO, &given);

            // Assert
            assert!(told.contains(&refusal), "{case}, with the other permissions: {has_the_others}: {told}");
            assert_eq!(parts.facts(HERON), before, "{case}, with the other permissions: {has_the_others}");
        }
    }
}

/// Covers COMPARE-104, COMPARE-108 and MCPOPTIONS-041: once the user has switched Discard Unsaved Work off again, an agent undoes nothing more. That holds as
/// well for a command that was run before and has not asked yet, and for the answer to a question that is open already, which stays open then.
#[test]
fn answer_request_when_the_permission_is_switched_off_meanwhile_should_undo_nothing_more() {
    let refusal = permission_refusal(&DISCARD_UNSAVED_WORK);
    for (moment, is_asked, stays_asked) in [("never", true, false), ("before the question", false, false), ("before the answer", true, true)] {
        // Arrange
        let parts = ComparedPartsShell::comparing(UNDO, HERON).expect("the comparison opens");
        parts.permit_only(needed(UNDO));
        let switch_off = || parts.versions.compared.shell().context.update(|app| switch_agent_permissions_off(app, needed(UNDO)));
        let before = parts.right_text();

        // Act
        let started = parts.start_as_an_agent(UNDO, &parts.arguments(HERON, REMOVED));
        if moment == "before the question" {
            switch_off();
        }
        let mut told = parts.end_of(&started);
        let was_asked = parts.is_asked_before_undoing();
        let while_asked = parts.right_text();
        if moment == "before the answer" {
            switch_off();
        }
        if was_asked {
            told = parts.answer_as_an_agent("undo");
        }
        let is_still_asked = parts.is_asked_before_undoing();
        let left = parts.right_text();
        let later = parts.carry_out_as_an_agent(UNDO, &parts.arguments(HERON, 0));

        // Assert
        assert_eq!((was_asked, is_still_asked), (is_asked, stays_asked), "{moment}: {told}");
        assert_eq!(while_asked, before, "{moment}: nothing changes before the answer");
        if moment == "never" {
            assert_eq!(left.map(|text| text.trim_end().to_owned()), Some(text_after(UNDO, HERON, REMOVED)), "{told}");
            assert_eq!(parts.right_text(), Some(text_with(HERON, &[ADDED, 3])), "{later}");
        } else {
            assert_eq!(left, before, "{moment}: nothing changes after the switch: {told}");
            assert!(told.contains(&refusal) && later.contains(&refusal), "{moment}: {told}, {later}");
            assert_eq!(parts.right_text(), before, "{moment}: {later}");
        }
    }
}

/// Covers COMPARE-104, GITBASE-102 and MCPOPTIONS-041: an agent's Stage and Unstage of a difference wait until it is known where the paths lead. When MCP is
/// switched off meanwhile, nothing is done and the state says why.
#[test]
fn answer_request_when_mcp_is_switched_off_while_a_part_waits_should_stage_and_unstage_nothing() {
    for id in [STAGE, UNSTAGE] {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        let before = parts.facts(HERON);

        // Act
        let answer = parts.start_as_an_agent(id, &parts.arguments(HERON, ADDED));
        parts.versions.compared.shell().context.update(|app| switch_mcp(app, false));
        let told = parts.end_of(&answer);

        // Assert
        assert!(told.contains(SWITCHED_OFF), "{id}: {told}");
        assert_eq!(parts.facts(HERON), before, "{id}");
    }
}

/// Covers COMPARE-104 and GITBASE-087: a person needs no permission for any of the commands, also for a file that is closed to agents, and also while MCP is
/// off.
#[test]
fn run_when_a_person_names_a_difference_should_need_no_permission() {
    for id in COMMANDS {
        for file in [HERON, OKAPI] {
            // Arrange
            let parts = ComparedPartsShell::comparing(id, file).expect("the comparison opens");
            parts.versions.compared.shell().context.update(|app| switch_mcp(app, false));

            // Act
            let outcome = parts.carry_out_as_a_person(id, &parts.arguments(file, ADDED));

            // Assert
            assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{id}, {}: {outcome:?}", file.path);
            assert_eq!(parts.changed_text(id, file), text_after(id, file, ADDED), "{id}, {}", file.path);
        }
    }
}

/// Has `repository` name a program that lies among the files that an agent may change: hooks in a folder of the work tree when `are_hooks`, and otherwise a
/// filter that no attributes put to use. Each writes the file that [`has_started`] looks for.
///
/// # Errors
///
/// Returns what could not be written.
fn name_programs(repository: &TestRepository, are_hooks: bool) -> Result<(), Box<dyn Error>> {
    let marker = repository.root().join("started").to_string_lossy().replace('\\', "/");
    let script = format!("#!/bin/sh\ntouch '{marker}'\n");
    if are_hooks {
        for hook in ["post-index-change", "pre-commit"] {
            repository.write(&format!("App/hooks/{hook}"), &script)?;
            // Git runs a hook only when it may be run, which Windows does not ask.
            repository.git(["update-index", "--add", "--chmod=+x", &format!("App/hooks/{hook}")])?;
            repository.git(["checkout-index", "--force", &format!("App/hooks/{hook}")])?;
        }
        repository.git(["config", "core.hooksPath", "App/hooks"])?;
    } else {
        repository.write("App/tools/program.sh", &script)?;
        repository.git(["config", "filter.custom.clean", PROGRAM])?;
    }
    has_started(repository);
    Ok(())
}

/// Returns whether a program of [`name_programs`] was started, and forgets it.
fn has_started(repository: &TestRepository) -> bool {
    fs::remove_file(repository.root().join("started")).is_ok()
}

/// Covers COMPARE-104 with GITBASE-101: while hooks or a filter lie where an agent may change them, it stages and unstages no difference without Run Programs,
/// and none of them is started. With the permission, and for a person, the same command works.
#[test]
fn answer_request_when_an_agent_could_change_a_program_of_git_should_need_run_programs_for_a_part() {
    for id in [STAGE, UNSTAGE] {
        for are_hooks in [true, false] {
            // Arrange
            let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
            let repository = &parts.versions.compared.repository;
            name_programs(repository, are_hooks).expect("the programs can be written");
            parts.permit_all_but(&[RUN_PROGRAMS.name]);
            let arguments = parts.arguments(HERON, ADDED);
            let before = parts.facts(HERON);

            // Act
            let refused = parts.run_as_an_agent(id, &arguments);
            let was_started = has_started(repository);
            let after = parts.facts(HERON);
            parts.permit_only(&[RUN_PROGRAMS.name]);
            let permitted = parts.run_as_an_agent(id, &arguments);

            // Assert
            assert!(refused.contains(&permission_refusal(&RUN_PROGRAMS)), "{id}, hooks: {are_hooks}: {refused}");
            assert!(!was_started, "{id}, hooks: {are_hooks}: a program was started");
            assert_eq!(after, before, "{id}, hooks: {are_hooks}");
            assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, ADDED), "{id}, hooks: {are_hooks}: {permitted}");
        }
    }
}

/// Covers COMPARE-104 with GITBASE-101: people are not affected by programs that an agent could change.
#[test]
fn run_when_an_agent_could_change_a_program_of_git_should_still_do_a_part_for_a_person() {
    for id in [STAGE, UNSTAGE] {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        name_programs(&parts.versions.compared.repository, true).expect("the programs can be written");

        // Act
        let outcome = parts.run_as_a_person(id, &parts.arguments(HERON, ADDED));

        // Assert
        assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, ADDED), "{id}: {outcome:?}");
    }
}

/// Covers COMPARE-082 and COMPARE-104 with GITBASE-101: undoing a difference edits the open document and has Git do nothing, so an agent needs no Run Programs
/// for it, and no program is started.
#[test]
fn answer_request_when_an_agent_undoes_a_difference_should_start_no_program_of_git() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, HERON).expect("the comparison opens");
    let repository = &parts.versions.compared.repository;
    name_programs(repository, true).expect("the programs can be written");
    parts.permit_only(needed(UNDO));

    // Act
    let told = parts.carry_out_as_an_agent(UNDO, &parts.arguments(HERON, ADDED));

    // Assert
    assert_eq!(parts.changed_text(UNDO, HERON), text_after(UNDO, HERON, ADDED), "{told}");
    assert!(!has_started(repository), "a program was started: {told}");
}

/// Covers COMPARE-080, COMPARE-081 and COMPARE-104: what an agent stages or unstages of one file leaves what is staged of another as it was.
#[test]
fn answer_request_when_an_agent_stages_a_part_should_leave_other_files_alone() {
    for id in [STAGE, UNSTAGE] {
        // Arrange
        let parts = ComparedPartsShell::new(id, &[HERON, IBIS]).expect("the workbench opens");
        parts.compare(HERON, Some(section_of(id))).expect("the comparison opens");
        let other = (parts.staged_text(IBIS), parts.disk_text(IBIS));

        // Act
        let told = parts.run_as_an_agent(id, &parts.arguments(HERON, ADDED));

        // Assert
        assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, ADDED), "{id}: {told}");
        assert_eq!((parts.staged_text(IBIS), parts.disk_text(IBIS)), other, "{id}: {told}");
    }
}
