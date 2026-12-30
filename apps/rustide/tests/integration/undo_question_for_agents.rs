//! Hostile-input tests for the question before a difference is undone when an AI agent causes it or answers it, and for what changes between the command, the
//! question and the answer (specs/editor/comparison.md: COMPARE-086, COMPARE-104, COMPARE-105 and COMPARE-108; specs/shell/question-dialog.md: QUESTION-060 to
//! QUESTION-062 and QUESTION-070; specs/git/shared-behavior.md: GITBASE-085 and GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-041, MCPOPTIONS-054 and
//! MCPOPTIONS-059). The agents may use the solution's folder only.

use std::{collections::BTreeMap, fs};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    DISCARD_UNSAVED_WORK, OUTSIDE_REFUSAL,
    fixtures::{switch_agent_permissions_off, switch_mcp},
    permission_refusal,
};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{DifferingFile, HERON, OKAPI, QUOKKA, TAPIR, WOMBAT, field},
    compared_parts_shell::{ADDED, ComparedPartsShell, EVERY, UNDO, changed, section_of, text_after, text_with},
    compared_versions_shell::telling_lines,
    comparison_ways_for_agents::RUSTIDES_FOLDER_REFUSAL,
    peeked_difference_shell::{committed_lines, document_lines},
};

/// The command that answers the open question.
const ANSWER: &str = "window.answer-question";

/// Files of which an agent may not have a difference undone, each with the sentence of its closed place. Only the earlier path of [`WOMBAT`] is closed, but the
/// lines that undoing would bring into the open document come from there.
const CLOSED_FILES: [(DifferingFile, &str); 3] = [(QUOKKA, RUSTIDES_FOLDER_REFUSAL), (OKAPI, OUTSIDE_REFUSAL), (WOMBAT, OUTSIDE_REFUSAL)];

/// Has the question before [`ADDED`] of `file` is undone opened, by an agent when `is_an_agent` holds and by a person otherwise. Every permission is on.
///
/// # Errors
///
/// Returns why the comparison did not open, or that nothing was asked.
fn asking(file: DifferingFile, is_an_agent: bool) -> Result<ComparedPartsShell, String> {
    let parts = ComparedPartsShell::new(UNDO, &[file]).map_err(|error| error.to_string())?;
    parts.permit_all_but(&[]);
    // The new path of the renamed file is staged, so only the comparison with the last commit has the closed one.
    parts.compare(file, (file != WOMBAT).then(|| section_of(UNDO)))?;
    let arguments = parts.arguments(file, ADDED);
    let told = if is_an_agent { parts.run_as_an_agent(UNDO, &arguments) } else { format!("{:?}", parts.run_as_a_person(UNDO, &arguments)) };
    if parts.is_asked_before_undoing() { Ok(parts) } else { Err(format!("nothing was asked: {told}")) }
}

/// Returns everything that was `told`, and what the Git Changes window says.
fn said(parts: &ComparedPartsShell, told: &str) -> String {
    format!("{told}; {}", field(&parts.versions.compared.shell().state("git.changes"), "message"))
}

/// Returns whether any document of `parts` has unsaved changes.
fn is_anything_unsaved(parts: &ComparedPartsShell) -> bool {
    parts.versions.compared.shell().state("shell.documents").to_string().contains("\"isDirty\":true")
}

/// Covers COMPARE-104, COMPARE-108, QUESTION-060 and QUESTION-062: the command of an agent only asks. The question says who caused it and which permission its
/// answer needs. `undo` undoes the difference and saves nothing, and `cancel` changes nothing and needs no permission.
#[test]
fn answer_question_when_an_agent_caused_it_should_undo_or_leave_everything() {
    for answer in ["undo", "cancel"] {
        // Arrange
        let parts = asking(HERON, true).expect("the agent is asked");
        let question = parts.question();
        let while_asked = (parts.right_text(), is_anything_unsaved(&parts));
        parts.permit_only(if answer == "undo" { &[DISCARD_UNSAVED_WORK.name] } else { &[] });

        // Act
        let told = parts.answer_as_an_agent(answer);

        // Assert
        let everything = text_with(HERON, &EVERY);
        let answers = field(&question, "answers").as_array().cloned().unwrap_or_default();
        let needed: Vec<(Value, bool)> = answers.iter().map(|given| (field(given, "id"), given.to_string().contains(DISCARD_UNSAVED_WORK.name))).collect();
        assert_eq!(field(&question, "causedBy"), "agent", "{question}");
        assert_eq!(needed, [(json!("undo"), true), (json!("cancel"), false)], "{question}");
        assert_eq!(while_asked, (Some(everything.clone()), false), "{answer}: nothing changes before the answer");
        let expected = if answer == "undo" { text_after(UNDO, HERON, ADDED) } else { everything.trim_end().to_owned() };
        assert_eq!(parts.changed_text(UNDO, HERON), expected, "{answer}: {told}");
        assert_eq!((parts.disk_text(HERON), is_anything_unsaved(&parts)), (Some(everything), answer == "undo"), "{answer}: {told}");
        assert_eq!(field(&parts.question(), "id"), Value::Null, "{answer}: {told}");
    }
}

/// Covers QUESTION-061 and COMPARE-108: an answer that is none of the question's, or that names another question or none, does nothing, and the question stays
/// open under its number.
#[test]
fn answer_question_when_an_agent_names_no_answer_of_it_should_undo_nothing_and_leave_it_open() {
    // Arrange
    let parts = asking(HERON, true).expect("the agent is asked");
    let right = parts.answering("undo");
    let number = field(&parts.question(), "id").as_u64().expect("the question has a number");
    let [next, before_it] = [number.saturating_add(1), number.saturating_sub(1)].map(|other| other.to_string());
    let before = (parts.facts(HERON), number);
    let cases = [
        ("an empty answer", changed(&right, &[("answer", Some(""))])),
        ("another letter case", changed(&right, &[("answer", Some("Undo"))])),
        ("the label of the button", changed(&right, &[("answer", Some("Undo Change"))])),
        ("an answer of another question", changed(&right, &[("answer", Some("dont-save"))])),
        ("no answer", changed(&right, &[("answer", None)])),
        ("the number of the next question", changed(&right, &[("question", Some(&next))])),
        ("the number of the one before", changed(&right, &[("question", Some(&before_it))])),
        ("a word as the number", changed(&right, &[("question", Some("newest"))])),
        ("no number", changed(&right, &[("question", None)])),
        ("nothing", BTreeMap::new()),
    ];
    for (case, arguments) in cases {
        // Act
        let told = parts.run_as_an_agent(ANSWER, &arguments);

        // Assert
        assert_eq!((parts.facts(HERON), field(&parts.question(), "id").as_u64().unwrap_or_default()), before, "{case}: {told}");
    }
}

/// Covers COMPARE-104, COMPARE-108 and MCPOPTIONS-041: MCP is switched off before the question, before the answer, or while it is looked up after the answer
/// where the paths lead, and Discard Unsaved Work is switched off at the last of these moments. Nothing is undone.
#[test]
fn answer_question_when_everything_is_switched_off_meanwhile_should_undo_nothing() {
    for (moment, is_mcp) in [("before the question", true), ("before the answer", true), ("after the answer", true), ("after the answer", false)] {
        // Arrange
        let parts = ComparedPartsShell::comparing(UNDO, HERON).expect("the comparison opens");
        parts.permit_only(&[DISCARD_UNSAVED_WORK.name]);
        let before = (parts.right_text(), is_anything_unsaved(&parts));
        let switch_off = || {
            let context = &parts.versions.compared.shell().context;
            context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[DISCARD_UNSAVED_WORK.name]) });
        };

        // Act
        let started = parts.start_as_an_agent(UNDO, &parts.arguments(HERON, ADDED));
        if moment == "before the question" {
            switch_off();
        }
        let mut told = parts.end_of(&started);
        let was_asked = parts.is_asked_before_undoing();
        if was_asked {
            if moment == "before the answer" {
                switch_off();
            }
            let answered = parts.start_as_an_agent(ANSWER, &parts.answering("undo"));
            if moment == "after the answer" {
                switch_off();
            }
            told = parts.end_of(&answered);
        }

        // Assert
        let case = format!("{moment}, MCP: {is_mcp}: {told}");
        assert_eq!(was_asked, moment != "before the question", "{case}");
        assert_eq!((parts.right_text(), is_anything_unsaved(&parts)), before, "{case}");
        let missing = permission_refusal(&DISCARD_UNSAVED_WORK);
        assert!(is_mcp || said(&parts, &told).contains(&missing), "{case}");
    }
}

/// Covers COMPARE-086 and COMPARE-108: a person types or closes the comparison while the question of an agent is open, or while it is looked up after its
/// answer where the paths lead. Nothing is undone, what the person typed stays, it is said why, and nobody is asked again.
#[test]
fn answer_question_when_a_person_changes_something_meanwhile_should_undo_nothing_for_an_agent() {
    for (id, pairs) in [("editor.insert-text", &[("text", "typed ")][..]), ("window.close-document", &[])] {
        for is_answered_first in [false, true] {
            // Arrange
            let parts = asking(HERON, true).expect("the agent is asked");
            let answering = parts.answering("undo");
            let person = parts.versions.compared.shell();

            // Act
            let answered = is_answered_first.then(|| parts.start_as_an_agent(ANSWER, &answering));
            person.run(id, pairs);
            let told = match answered {
                Some(answered) => parts.end_of(&answered),
                None => parts.run_as_an_agent(ANSWER, &answering),
            };

            // Assert
            let case = format!("{id}, answered first: {is_answered_first}: {}", said(&parts, &told));
            let is_typed = !pairs.is_empty();
            let right = parts.right_text();
            assert_eq!(right.as_ref().is_some_and(|text| text.contains("typed ")), is_typed, "{case}");
            assert_eq!(right.map(|text| text.replacen("typed ", "", 1)), is_typed.then(|| text_with(HERON, &EVERY)), "{case}");
            assert_eq!(is_anything_unsaved(&parts), is_typed, "{case}");
            assert_eq!(parts.disk_text(HERON), Some(text_with(HERON, &EVERY)), "{case}");
            assert!(case.contains(if is_typed { "has changed" } else { "undone" }), "{case}");
            assert_eq!(field(&parts.question(), "id"), Value::Null, "{case}");
        }
    }
}

/// Covers COMPARE-086 and COMPARE-108: another program stages the whole file while the question of an agent is open, so that the left text is another one and
/// the difference is gone. The answer changes nothing, and it is told that the file has changed.
#[test]
fn answer_question_when_the_left_text_changes_meanwhile_should_undo_nothing_for_an_agent() {
    // Arrange
    let parts = asking(HERON, true).expect("the agent is asked");
    let answering = parts.answering("undo");
    parts.versions.compared.repository.git(["add", "--", HERON.path]).expect("the file can be staged");
    parts.versions.refresh();
    parts.versions.compared.wait_until("the comparison follows", |waiting| field(&waiting.shell().state("comparison.active"), "differenceCount") == json!(0));

    // Act
    let told = parts.run_as_an_agent(ANSWER, &answering);

    // Assert
    let case = said(&parts, &told);
    assert_eq!((parts.right_text(), is_anything_unsaved(&parts)), (Some(text_with(HERON, &EVERY)), false), "{case}");
    assert!(case.contains("has changed"), "{case}");
    assert_eq!(field(&parts.question(), "id"), Value::Null, "{case}");
}

/// Covers COMPARE-105, COMPARE-108, GITBASE-085 and GITBASE-098 with QUESTION-070: a person is asked about a file that is closed to agents, or whose earlier
/// path is. An agent with every permission cannot answer `undo`: it gets the sentence of the closed place, and the question is open for the person as it was,
/// whose own answer works.
#[test]
fn answer_question_when_a_person_was_asked_about_a_closed_file_should_refuse_an_agent_and_stay_open() {
    for (file, refusal) in CLOSED_FILES {
        // Arrange
        let parts = asking(file, false).expect("the person is asked");
        let before = (parts.facts(file), field(&parts.question(), "id"));

        // Act
        let told = parts.answer_as_an_agent("undo");
        let after = (parts.facts(file), field(&parts.question(), "id"));
        let caused_by = field(&parts.question(), "causedBy");
        let by_the_person = parts.answer_as_a_person("undo");

        // Assert
        assert!(told.contains(refusal), "{}: {told}", file.path);
        assert!(!told.to_lowercase().contains("numbat"), "{}: the earlier path is told: {told}", file.path);
        assert_eq!((after, caused_by), (before, json!("user")), "{}: {told}", file.path);
        assert_eq!(by_the_person, CommandOutcome::Completed, "{}", file.path);
        assert_eq!(parts.changed_text(UNDO, file), text_after(UNDO, file, ADDED), "{}", file.path);
    }
}

/// Covers COMPARE-108 and QUESTION-062: the way out is never refused, so an agent without a permission can cancel the question of a person, which undoes
/// nothing.
#[test]
fn answer_question_when_an_agent_cancels_for_a_person_should_undo_nothing() {
    for (file, _) in CLOSED_FILES {
        // Arrange
        let parts = asking(file, false).expect("the person is asked");
        parts.permit_only(&[]);

        // Act
        let told = parts.answer_as_an_agent("cancel");

        // Assert
        assert_eq!(field(&parts.question(), "id"), Value::Null, "{}: {told}", file.path);
        assert_eq!((parts.right_text(), is_anything_unsaved(&parts)), (Some(text_with(file, &EVERY)), false), "{}: {told}", file.path);
    }
}

/// Covers COMPARE-105, COMPARE-108 and MCPOPTIONS-054: while a person is asked about a closed file, no state gives an agent a line of its closed text, and the
/// question does not tell the closed path that a file had before.
#[test]
fn read_when_a_person_is_asked_about_a_closed_file_should_tell_an_agent_none_of_its_text() {
    for (file, _) in CLOSED_FILES {
        // Arrange
        let parts = asking(file, false).expect("the person is asked");

        // Act
        let told = parts.versions.compared.told_prepared();

        // Assert
        let of_the_document = if file == QUOKKA { document_lines(file) } else { Vec::new() };
        let closed: Vec<String> = committed_lines(file).into_iter().chain(of_the_document).collect();
        let question = parts.versions.compared.read_prepared("shell.question").to_string();
        assert_eq!(telling_lines(&told, &closed), Vec::<String>::new(), "{}", file.path);
        assert!(question.contains(UNDO) && !question.to_lowercase().contains("numbat"), "{}: {question}", file.path);
    }
}

/// Covers COMPARE-105, COMPARE-108 and GITBASE-085, "An answer and links": a link leads the file outside after the question has opened. An agent's `undo`
/// changes nothing, whether the file is there or not, and it is told so with the sentence of a file outside. When a person was asked, the question is there for
/// the person again, whose own answer works.
#[test]
fn answer_question_when_a_link_leads_the_file_outside_meanwhile_should_undo_nothing_for_an_agent() {
    for is_an_agent in [true, false] {
        for is_there in [true, false] {
            // Arrange
            let parts = asking(TAPIR, is_an_agent).expect("somebody is asked");
            let everything = text_with(TAPIR, &EVERY);
            parts.versions.compared.lead_lane_outside().expect("the folder can be replaced");
            if is_there {
                fs::write(parts.versions.compared.outside().join("Tapir.cs"), &everything).expect("the file can be written");
            }

            // Act
            let told = parts.answer_as_an_agent("undo");
            let left = parts.right_text();
            let is_asked_again = parts.is_asked_before_undoing();
            let by_the_person = is_asked_again.then(|| parts.answer_as_a_person("undo"));

            // Assert
            let case = format!("an agent was asked: {is_an_agent}, there: {is_there}: {}", said(&parts, &told));
            assert!(case.contains(OUTSIDE_REFUSAL), "{case}");
            assert_eq!(left.as_ref(), Some(&everything), "{case}");
            if !is_an_agent {
                assert_eq!(by_the_person, Some(CommandOutcome::Completed), "{case}");
                assert_eq!(parts.changed_text(UNDO, TAPIR), text_after(UNDO, TAPIR, ADDED), "{case}");
            }
        }
    }
}

/// Covers COMPARE-105 and COMPARE-108: a link leads the file outside between the command of an agent and the question. No question opens, because where the
/// paths lead is looked up before it.
#[test]
fn undo_difference_when_a_link_leads_the_file_outside_before_the_question_should_not_ask() {
    // Arrange
    let parts = ComparedPartsShell::comparing(UNDO, TAPIR).expect("the comparison opens");
    parts.permit_all_but(&[]);
    let arguments = parts.arguments(TAPIR, ADDED);
    let before = parts.right_text();
    parts.versions.compared.lead_lane_outside().expect("the folder can be replaced");

    // Act
    let told = parts.run_as_an_agent(UNDO, &arguments);

    // Assert
    assert!(told.contains(OUTSIDE_REFUSAL), "{told}");
    assert_eq!((parts.is_asked_before_undoing(), parts.right_text()), (false, before), "{told}");
}
