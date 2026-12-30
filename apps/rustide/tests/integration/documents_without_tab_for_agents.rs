//! Hostile-input tests for AI agents and the unsaved text of a document that only a comparison shows (specs/editor/comparison.md, COMPARE-105 and COMPARE-107;
//! DOCWELL-059 and DOCWELL-063 of specs/shell/document-well.md; MCPOPTIONS-054 and MCPOPTIONS-059 of specs/options/mcp-page.md): an attached agent reads no
//! text that is closed to it, and closes, saves and gives up nothing that it may not.

use std::fs;

use rustide_automation::RunOutcome;
use rustide_user_interface::DISCARD_UNSAVED_WORK;
use serde_json::{Value, json};

use crate::{
    document_tab_limits_for_agents::{CLOSE, CLOSE_ALL, CLOSED, FIRST, FORBIDDEN, ORDINARY, OUTSIDE, SECOND, SECRET, TYPED, TabLimits, is_refused},
    mcp_shell::{refused_for, text},
};

/// The commands that close the comparison while [`SECOND`] has a tab too.
const CLOSING: [&str; 4] = [CLOSE, CLOSE_ALL, "window.close-other-tabs", "window.close-all-but-pinned"];

/// The states that say something of open documents, comparisons and questions.
const TELLING_STATES: [&str; 5] = ["shell.documents", "comparison.active", "shell.question", "shell.status-bar", "files.unsaved-work"];

/// Returns the app with only `permissions` on and with a tab of [`SECOND`]. A person has compared the file `left` with the file `right` and has typed [`TYPED`]
/// at the start of the latter, which has no tab.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that cannot be set up must fail the test")]
fn typing_in_a_comparison(permissions: &[&str], left: &str, right: &str) -> TabLimits {
    let limits = TabLimits::new(permissions).expect("the app can be set up");
    limits.open(SECOND);
    limits.shell.run("comparison.compare-files", &[("leftPath", &limits.path(left)), ("rightPath", &limits.path(right))]);
    limits.shell.settle();
    limits.shell.run("editor.set-selection", &[("anchor", "0")]);
    limits.shell.run("editor.insert-text", &[("text", TYPED)]);
    limits.shell.settle();
    let documents = without_tab(&limits.shell.state("shell.documents"));
    let is_typed = documents.iter().any(|document| text(document, "path") == limits.path(right) && document.to_string().contains(TYPED));
    assert!(is_typed, "nothing was typed into {right} without a tab: {documents:?}");
    limits
}

/// Returns the documents without a tab in `state`, which is `shell.documents`.
fn without_tab(state: &Value) -> Vec<Value> {
    state.get("withoutTab").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns everything that could be lost: the tabs, the documents without one, each with its text and whether it is unsaved, and what is in the files.
fn everything(limits: &TabLimits) -> Value {
    let documents: Vec<Value> = without_tab(&limits.shell.state("shell.documents"))
        .iter()
        .map(|document| json!({ "path": document.get("path"), "isDirty": document.get("isDirty"), "text": document.pointer("/state/text") }))
        .collect();
    json!({ "tabs": limits.kept(), "withoutTab": documents })
}

/// Covers COMPARE-107 with MCPOPTIONS-054: an agent sees that a document from a closed folder is open and unsaved, and by which path it is saved. No state has
/// a word of its text, neither of the file nor of what the person typed.
#[test]
fn read_state_when_the_document_without_a_tab_is_in_a_closed_folder_should_withhold_its_text() {
    // Arrange
    let limits = typing_in_a_comparison(&[], FIRST, CLOSED);

    // Act
    let told = TELLING_STATES.map(|state| limits.read_as_agent(state));

    // Assert
    let [documents, ..] = &told;
    let listed = without_tab(documents);
    let path = json!(limits.path(CLOSED));
    assert_eq!(listed.len(), 1, "{documents}");
    let document = listed.first().cloned().unwrap_or_default();
    assert_eq!((document.get("path"), document.get("isDirty")), (Some(&path), Some(&json!(true))), "{document}");
    let mut names: Vec<String> = document.get("state").and_then(Value::as_object).into_iter().flatten().map(|(name, _)| name.clone()).collect();
    names.sort_unstable();
    assert_eq!(names, ["path", "withheld"], "{document}");
    let tabs = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let has_named_it = tabs.iter().any(|tab| tab.get("unsavedDocument") == Some(&path) && tab.get("isDirty") == Some(&json!(true)));
    assert!(has_named_it, "the tab of the comparison is unsaved: {documents}");
    for (state, value) in TELLING_STATES.iter().zip(&told) {
        let said = value.to_string();
        assert!(!said.contains(SECRET.trim_end()) && !said.contains(TYPED.trim_end()), "{state}: {said}");
    }
}

/// Covers COMPARE-107 with MCPOPTIONS-059: a document outside the agent's folders that a person has open is no secret, also without a tab.
#[test]
fn read_state_when_the_document_without_a_tab_is_outside_should_tell_its_text() {
    // Arrange
    let limits = typing_in_a_comparison(&[], FIRST, OUTSIDE);

    // Act
    let documents = limits.read_as_agent("shell.documents");

    // Assert
    let listed = without_tab(&documents);
    let content = listed.first().and_then(|document| document.pointer("/state/text")).and_then(Value::as_str);
    assert_eq!(content, Some(format!("{TYPED}{SECRET}").as_str()), "{documents}");
}

/// Covers COMPARE-105 and COMPARE-107: the document without a tab is open to the agent, but the file at the left is not. The agent reads the document and no
/// word of the other file.
#[test]
fn read_state_when_only_the_left_file_is_closed_to_the_agent_should_tell_the_document_alone() {
    for left in FORBIDDEN {
        // Arrange
        let limits = typing_in_a_comparison(&[], left, FIRST);

        // Act
        let told = TELLING_STATES.map(|state| limits.read_as_agent(state));

        // Assert
        let [documents, ..] = &told;
        let listed = without_tab(documents);
        let content = listed.first().and_then(|document| document.pointer("/state/text")).and_then(Value::as_str);
        assert_eq!(content, Some(format!("{TYPED}{ORDINARY}").as_str()), "{left}: {documents}");
        for (state, value) in TELLING_STATES.iter().zip(&told) {
            assert!(!value.to_string().contains(SECRET.trim_end()), "{left}, {state}: {value}");
        }
    }
}

/// Covers COMPARE-107 and DOCWELL-059: an agent, also one that may discard unsaved work, closes no comparison that is the last to show unsaved text of a file
/// closed to it. Nothing closes, and nobody is asked.
#[test]
fn close_when_the_document_without_a_tab_is_closed_to_the_agent_should_leave_everything_as_it_is() {
    for command in CLOSING {
        for name in FORBIDDEN {
            // Arrange
            let limits = typing_in_a_comparison(&[DISCARD_UNSAVED_WORK.name], FIRST, name);
            let before = everything(&limits);

            // Act
            let outcome = limits.close_as_agent(command);

            // Assert
            assert!(is_refused(&outcome), "{command}, {name}: {outcome:?}");
            assert_eq!((everything(&limits), limits.question()), (before, Value::Null), "{command}, {name}: {outcome:?}");
        }
    }
}

/// Covers COMPARE-107, DOCWELL-059 and QUESTION-062: an agent that closes the comparison of a file that it may use is asked by the name of the file. Without
/// Discard Unsaved Work it cannot give the text up, and Cancel keeps all of it.
#[test]
fn close_when_an_agent_may_use_the_document_without_a_tab_should_ask_and_lose_nothing() {
    for command in CLOSING {
        // Arrange
        let limits = typing_in_a_comparison(&[], SECOND, FIRST);
        let before = everything(&limits);

        // Act
        let outcome = limits.close_as_agent(command);
        let (asked, number) = (limits.read_as_agent("shell.question"), limits.question());
        let given_up = limits.answer_as_agent("dont-save");
        let after_the_refusal = (everything(&limits), limits.question());
        limits.answer_as_agent("cancel");

        // Assert
        assert!(matches!(outcome, RunOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert!(asked.to_string().contains("First.txt"), "{command}: {asked}");
        assert_eq!(given_up, refused_for(DISCARD_UNSAVED_WORK.name), "{command}");
        assert_eq!(after_the_refusal, (before.clone(), number), "{command}");
        assert_eq!((everything(&limits), limits.question()), (before, Value::Null), "{command}: canceled");
    }
}

/// Covers COMPARE-107 and QUESTION-062: with Discard Unsaved Work an agent gives the text of a file that it may use up, and it saves the text without it.
#[test]
fn answer_question_when_an_agent_may_use_the_document_without_a_tab_should_save_it_or_give_it_up() {
    let cases: [(&[&str], &str, String); 2] = [(&[DISCARD_UNSAVED_WORK.name], "dont-save", ORDINARY.to_owned()), (&[], "save", format!("{TYPED}{ORDINARY}"))];
    for (permissions, answer, expected) in cases {
        // Arrange
        let limits = typing_in_a_comparison(permissions, SECOND, FIRST);
        limits.close_as_agent(CLOSE);

        // Act
        let outcome = limits.answer_as_agent(answer);

        // Assert
        let state = limits.shell.state("shell.documents");
        assert!(matches!(outcome, RunOutcome::Completed { .. }), "{answer}: {outcome:?}");
        assert_eq!(fs::read_to_string(limits.files.path(FIRST)).ok(), Some(expected), "{answer}");
        assert_eq!((without_tab(&state), state.to_string().contains("\"isDirty\":true")), (Vec::new(), false), "{answer}: {state}");
    }
}

/// Covers COMPARE-107 and DOCWELL-059 with QUESTION-070: a person closes the comparison. An agent to which the document is closed can only cancel; with any
/// other answer nothing is saved or lost, and the question stays for the person.
#[test]
fn answer_question_when_a_person_closes_a_comparison_of_a_closed_document_should_let_an_agent_only_cancel() {
    for name in FORBIDDEN {
        // Arrange
        let limits = typing_in_a_comparison(&[DISCARD_UNSAVED_WORK.name], FIRST, name);
        let before = everything(&limits);
        limits.shell.run(CLOSE, &[]);
        limits.shell.settle();
        let number = limits.question();
        assert!(number.is_u64(), "{name}: the person was not asked");

        for answer in ["save", "dont-save"] {
            // Act
            let outcome = limits.answer_as_agent(answer);

            // Assert
            assert!(matches!(outcome, RunOutcome::Failed { .. }), "{name}, {answer}: {outcome:?}");
            assert_eq!((everything(&limits), limits.question()), (before.clone(), number.clone()), "{name}, {answer}: {outcome:?}");
        }
        limits.answer_as_agent("cancel");
        assert_eq!((everything(&limits), limits.question()), (before, Value::Null), "{name}: canceled");
    }
}

/// Covers COMPARE-107: the document has no tab, so an agent that names its path closes and pins nothing, whatever it may do.
#[test]
fn close_when_an_agent_names_the_path_of_a_document_without_a_tab_should_refuse() {
    for name in [FIRST].into_iter().chain(FORBIDDEN) {
        // Arrange
        let limits = typing_in_a_comparison(&[DISCARD_UNSAVED_WORK.name], SECOND, name);
        let before = everything(&limits);

        for command in [CLOSE, "window.pin-tab"] {
            // Act
            let outcome = limits.run_as_agent(command, &[("path", &limits.path(name))]);

            // Assert
            assert!(matches!(outcome, RunOutcome::Failed { .. }), "{command}, {name}: {outcome:?}");
            assert_eq!((everything(&limits), limits.question()), (before.clone(), Value::Null), "{command}, {name}: {outcome:?}");
        }
    }
}

/// Covers COMPARE-107 with MCPOPTIONS-054 and MCPOPTIONS-059: an agent saves no document without a tab that is closed to it, whether it names the path, saves
/// in the comparison or saves everything.
#[test]
fn save_when_the_document_without_a_tab_is_closed_to_the_agent_should_write_nothing() {
    for name in FORBIDDEN {
        // Arrange
        let limits = typing_in_a_comparison(&[], FIRST, name);
        let before = everything(&limits);
        let path = limits.path(name);

        for (command, pairs) in [("file.save", &[("path", path.as_str())][..]), ("file.save", &[]), ("file.save-all", &[])] {
            // Act
            let outcome = limits.run_as_agent(command, pairs);

            // Assert
            assert_eq!(everything(&limits), before, "{command}, {} arguments, {name}: {outcome:?}", pairs.len());
        }
    }
}
