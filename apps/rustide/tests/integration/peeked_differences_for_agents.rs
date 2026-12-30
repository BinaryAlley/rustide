//! Hostile-input tests for what an AI agent may see and do in the comparison between the lines of a document (specs/editor/comparison.md: COMPARE-087,
//! COMPARE-088, COMPARE-100, COMPARE-101, COMPARE-104 and COMPARE-105; specs/git/shared-behavior.md: GITBASE-085 and GITBASE-098; specs/options/mcp-page.md:
//! MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only.

use std::{collections::BTreeMap, fs};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{DISCARD_UNSAVED_WORK, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, permission_refusal};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{DifferingFile, HERON, OKAPI, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_parts_shell::{ADDED, EVERY, STAGE, UNDO, text_after, text_with},
    compared_versions_shell::{failure, telling_lines},
    comparison_for_agents::differences,
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
    peeked_difference_shell::{LINE, PEEK, PeekedDifferenceShell, committed_lines, document_lines, withheld_view},
};

/// The commands of peek views, with their arguments.
const PEEK_COMMANDS: [(&str, &[(&str, &str)]); 4] =
    [("editor.peek-set-height", &[("rows", "12")]), ("editor.peek-switch-focus", &[]), ("editor.peek-promote", &[]), ("editor.peek-close", &[])];

/// Commands of a comparison that act on the view while it has the keyboard, with their arguments.
const COMPARISON_COMMANDS: [(&str, &[(&str, &str)]); 7] = [
    ("comparison.next-difference", &[]),
    ("comparison.previous-difference", &[]),
    ("comparison.go-to-difference", &[("index", "0")]),
    ("comparison.switch-side", &[]),
    ("comparison.set-view-mode", &[("mode", "inline")]),
    (STAGE, &[]),
    (UNDO, &[]),
];

/// Paths in closed places below the top folder, some with a file and some without, each with what an agent is told.
const CLOSED_PATHS: [(&str, &str); 12] = [
    (OKAPI.path, OUTSIDE_REFUSAL),
    ("Side/Nothing.cs", OUTSIDE_REFUSAL),
    ("Side", OUTSIDE_REFUSAL),
    (".git/config", OUTSIDE_REFUSAL),
    (".git/nothing", OUTSIDE_REFUSAL),
    ("App/../Side/Okapi.cs", OUTSIDE_REFUSAL),
    ("App/../Side/Nothing.cs", OUTSIDE_REFUSAL),
    (QUOKKA.path, RUSTIDES_FOLDER_REFUSAL),
    ("App/.rt/Nothing.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/Lane/../.rt/Quokka.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/.git/config", GIT_FOLDER_REFUSAL),
    ("App/.git/nothing", GIT_FOLDER_REFUSAL),
];

/// Files that are closed to the agent, each with the sentence of its place.
const CLOSED_FILES: [(DifferingFile, &str); 2] = [(QUOKKA, RUSTIDES_FOLDER_REFUSAL), (OKAPI, OUTSIDE_REFUSAL)];

/// Returns the lines of `file` that an agent may be told in no way while a person has the file open. Those of an open document outside the folders are no
/// secret unless its folder is closed (MCPOPTIONS-059, MCPOPTIONS-054); those of the last commit always are.
fn closed_lines(file: DifferingFile) -> Vec<String> {
    let of_the_document = if file == QUOKKA { document_lines(file) } else { Vec::new() };
    committed_lines(file).into_iter().chain(of_the_document).collect()
}

/// Covers COMPARE-104, COMPARE-105, GITBASE-098 and MCPOPTIONS-062: the view opens for no path in a closed place. The answer is the sentence of the place,
/// whether a file is there or not, however the path is written, whatever the line is, and whether or not a person has the file open.
#[test]
fn answer_request_when_an_agent_peeks_at_a_closed_path_should_refuse_it_alike() {
    let mut wrong = Vec::new();
    for is_open in [false, true] {
        // Arrange
        let shell = PeekedDifferenceShell::new(&[HERON, QUOKKA, OKAPI]).expect("the workbench opens");
        shell.parts.permit_all_but(&[]);
        let opened: &[DifferingFile] = if is_open { &[QUOKKA, OKAPI, HERON] } else { &[HERON] };
        for file in opened {
            shell.open(*file).expect("a person opens the file");
        }
        let before = shell.facts();
        for (path, refusal) in CLOSED_PATHS {
            let named = shell.parts.versions.compared.repository.folder().join(path).to_string_lossy().into_owned();
            for line in [LINE, "0", "no line"] {
                // Act
                let answer = shell.peek_as_an_agent(&[("path", &named), ("line", line)]);

                // Assert
                // The answer may name the path that was given, and nothing else beside the sentence.
                if failure(&answer).map(|message| message.replace(&named, "").trim().to_owned()).as_deref() != Some(refusal) {
                    wrong.push(format!("open: {is_open}, {path}, line {line}: {answer:?}"));
                }
            }
        }
        assert_eq!(shell.facts(), before, "open: {is_open}");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-100, COMPARE-104 and COMPARE-105: without a path the command means the document that the person looks at, with the same limits.
#[test]
fn answer_request_when_an_agent_peeks_in_a_closed_document_should_refuse() {
    let mut wrong = Vec::new();
    for (file, refusal) in CLOSED_FILES {
        // Arrange
        let shell = PeekedDifferenceShell::new(&[file]).expect("the workbench opens");
        shell.open(file).expect("a person opens the file");
        let named = shell.parts.versions.named(file.path);
        let ways: &[&[(&str, &str)]] = &[&[], &[("path", &named), ("line", LINE)]];
        for pairs in ways {
            // Act
            let answer = shell.peek_as_an_agent(pairs);

            // Assert
            let said = shell.said(&answer);
            if !said.contains(refusal) || !shell.view().is_null() {
                wrong.push(format!("{}, {pairs:?}: {said}, the view: {}", file.path, shell.view()));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-087, COMPARE-101, COMPARE-105 and MCPOPTIONS-054: of a view that a person opened on a closed file an agent is told only that it is
/// withheld, with the keyboard in it or not. In a closed folder the whole document is withheld, so that not even the view is told. No state and no copy gives
/// the agent a line of the closed text.
#[test]
fn answer_request_when_a_person_peeks_at_a_closed_file_should_tell_an_agent_nothing_of_it() {
    let mut wrong = Vec::new();
    for (file, _) in CLOSED_FILES {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(file).expect("a person opens the view");
        let lines = closed_lines(file);

        // Act
        let with_the_keyboard = (shell.view_for_an_agent(), shell.parts.versions.read_by_an_agent());
        let mut told = shell.parts.versions.compared.told_prepared();
        let copies = shell.parts.versions.copies_at_each_side();
        shell.parts.versions.compared.shell().run("editor.peek-switch-focus", &[]);
        let without_it = (shell.view_for_an_agent(), shell.parts.versions.read_by_an_agent());
        told.extend(shell.parts.versions.compared.told_prepared());

        // Assert
        assert_eq!(shell.view()["hasKeyboard"], json!(false), "{}: the person has left the view", file.path);
        let view = if file == QUOKKA { Value::Null } else { withheld_view() };
        assert_eq!(with_the_keyboard, (view.clone(), withheld()), "{}", file.path);
        assert_eq!(without_it, (view, Value::Null), "{}", file.path);
        wrong.extend(telling_lines(&told, &lines));
        for (_, by_an_agent) in copies {
            wrong.extend(by_an_agent.filter(|text| lines.iter().any(|line| text.contains(line))).map(|text| format!("the clipboard: {text}")));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-087, COMPARE-100, COMPARE-104 and COMPARE-105: in such a view every command of peek views and of comparisons is refused to an agent with the
/// sentence of the closed place, whatever is permitted, and nothing changes for the person.
#[test]
fn answer_request_when_an_agent_uses_a_view_that_is_closed_to_it_should_refuse_every_command() {
    let mut wrong = Vec::new();
    for (file, refusal) in CLOSED_FILES {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(file).expect("a person opens the view");
        shell.parts.permit_all_but(&[]);
        let before = shell.facts();
        for (id, pairs) in COMPARISON_COMMANDS.into_iter().chain(PEEK_COMMANDS) {
            // Act
            let said = shell.run_as_an_agent(id, pairs);

            // Assert
            if !said.contains(refusal) {
                wrong.push(format!("{}, {id}: {said}", file.path));
            }
            assert_eq!(shell.facts(), before, "{}, {id}: {said}", file.path);
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-087, COMPARE-104, COMPARE-105 and COMPARE-108 for people: they open, use and promote the view of every file, also after an agent was refused
/// there.
#[test]
fn run_when_a_person_uses_the_view_of_a_closed_file_should_limit_nothing() {
    for (file, _) in CLOSED_FILES {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(file).expect("a person opens the view");
        shell.run_as_an_agent("editor.peek-close", &[]);
        let person = shell.parts.versions.compared.shell();

        // Act
        let resized = person.run("editor.peek-set-height", &[("rows", "12")]);
        let rows = shell.view()["rows"].clone();
        let asked = person.run(UNDO, &[]);
        let undone = shell.parts.answer_as_a_person("undo");
        let text = person.text();
        let promoted = person.run("editor.peek-promote", &[]);
        person.settle();

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "{}: {asked:?}", file.path);
        assert_eq!([resized, undone, promoted], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed], "{}", file.path);
        assert_eq!(rows, json!(12), "{}", file.path);
        assert_eq!(text.trim_end(), text_after(UNDO, file, ADDED), "{}", file.path);
        assert!(!differences(&shell.parts.versions.seen()).is_empty(), "{}: the tab has the comparison", file.path);
    }
}

/// Covers COMPARE-087, COMPARE-101 and COMPARE-105: a person promotes the view of a closed file to a tab. The agent is told no more of it there than before.
#[test]
fn answer_request_when_a_person_promotes_a_closed_view_should_tell_an_agent_nothing_of_the_tab() {
    let mut wrong = Vec::new();
    for (file, _) in CLOSED_FILES {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(file).expect("a person opens the view");
        shell.parts.versions.compared.shell().run("editor.peek-promote", &[]);
        shell.parts.versions.wait_for(file, ["two", "second"]);

        // Act
        let state = shell.parts.versions.read_by_an_agent();
        let told = shell.parts.versions.compared.told_prepared();

        // Assert
        assert_eq!(state, withheld(), "{}", file.path);
        wrong.extend(telling_lines(&told, &closed_lines(file)));
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-062: the file was renamed from a closed path. An agent gets no view that compares it with that version, and neither the
/// answer nor a state outside the Git windows, which name every changed file (GITBASE-085), tells the earlier path or a line that only the earlier version has.
#[test]
fn answer_request_when_an_agent_peeks_at_a_file_from_a_closed_path_should_not_tell_that_path() {
    // Arrange
    let shell = PeekedDifferenceShell::new(&[WOMBAT]).expect("the workbench opens");
    shell.open(WOMBAT).expect("a person opens the file");

    // Act
    let answer = shell.peek_as_an_agent(&[("path", &shell.parts.versions.named(WOMBAT.path)), ("line", LINE)]);

    // Assert
    let said = shell.said(&answer);
    let told = shell.parts.versions.compared.told_prepared();
    let tells_the_path = |(id, value): &&(String, String)| !id.starts_with("git.") && value.to_lowercase().contains("numbat");
    let naming: Vec<&String> = told.iter().filter(tells_the_path).map(|(id, _)| id).collect();
    assert_eq!(shell.view(), Value::Null, "{said}");
    assert!(!said.to_lowercase().contains("numbat"), "{said}");
    assert_eq!(naming, Vec::<&String>::new());
    assert_eq!(telling_lines(&told, &committed_lines(WOMBAT)), Vec::<String>::new());
}

/// Covers COMPARE-104, COMPARE-105 and GITBASE-085: before the view opens for an agent, the paths are followed on the disk. When a link leads the file outside
/// it is refused, although a person has the file open.
#[test]
fn answer_request_when_a_link_leads_the_open_file_outside_should_refuse_to_open_the_view() {
    // Arrange
    let shell = PeekedDifferenceShell::new(&[TAPIR]).expect("the workbench opens");
    shell.lead_outside(TAPIR).expect("the folder can be replaced");
    shell.open(TAPIR).expect("a person opens the file");

    // Act
    let answer = shell.peek_as_an_agent(&[("path", &shell.parts.versions.named(TAPIR.path)), ("line", LINE)]);

    // Assert
    let said = shell.said(&answer);
    let told = shell.parts.versions.compared.told_prepared();
    assert!(said.contains(OUTSIDE_REFUSAL), "{said}");
    assert_eq!(shell.view(), Value::Null, "{said}");
    assert_eq!(telling_lines(&told, &committed_lines(TAPIR)), Vec::<String>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-062: a path behind a link that leads outside gets the sentence of a file outside when no document has it open, too,
/// whether or not a file is there.
#[test]
fn answer_request_when_a_link_leads_a_file_outside_that_is_not_open_should_refuse_it_alike() {
    let mut wrong = Vec::new();
    for (case, is_there) in [("there", true), ("not there", false)] {
        // Arrange
        let shell = PeekedDifferenceShell::new(&[TAPIR]).expect("the workbench opens");
        shell.lead_outside(TAPIR).expect("the folder can be replaced");
        if !is_there {
            fs::remove_file(shell.parts.versions.compared.outside().join("Tapir.cs")).expect("the file can be removed");
        }

        // Act
        let answer = shell.peek_as_an_agent(&[("path", &shell.parts.versions.named(TAPIR.path)), ("line", LINE)]);

        // Assert
        let said = shell.said(&answer);
        if !said.contains(OUTSIDE_REFUSAL) || !shell.view().is_null() {
            wrong.push(format!("{case}: {said}, the view: {}", shell.view()));
        }
        let told = shell.parts.versions.compared.told_prepared();
        wrong.extend(telling_lines(&told, &committed_lines(TAPIR)).into_iter().map(|what| format!("{case}: {what}")));
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-087, COMPARE-101, COMPARE-105 and MCPOPTIONS-059: an agent has the view open and reads it. Once a link leads the file outside, the next
/// reading tells it only that the view is withheld, and no state holds a line of the last commit.
#[test]
fn answer_request_when_a_link_closes_the_file_under_the_view_should_stop_telling_an_agent() {
    // Arrange
    let shell = PeekedDifferenceShell::new(&[TAPIR]).expect("the workbench opens");
    shell.open(TAPIR).expect("a person opens the file");
    let opened = shell.peek_as_an_agent(&[("path", &shell.parts.versions.named(TAPIR.path)), ("line", LINE)]);
    shell.parts.versions.wait_for(TAPIR, ["two", "second"]);
    let read_before = (shell.view_for_an_agent(), shell.parts.versions.read_by_an_agent());
    shell.lead_outside(TAPIR).expect("the folder can be replaced");

    // Act
    let read = (shell.view_for_an_agent(), shell.parts.versions.read_by_an_agent());
    let told = shell.parts.versions.compared.told_prepared();

    // Assert
    assert!(has_run(&opened), "{opened:?}");
    assert_eq!(read_before.0["line"], json!(5), "the view is open to the agent at first: {}", read_before.0);
    assert!(!differences(&read_before.1).is_empty(), "and so is its comparison: {}", read_before.1);
    assert_eq!(read, (withheld_view(), withheld()));
    assert_eq!(telling_lines(&told, &committed_lines(TAPIR)), Vec::<String>::new());
}

/// Covers COMPARE-104, COMPARE-105 and GITBASE-085: once a link leads the file under an open view outside and the agent has read since that the comparison is
/// withheld, every command there is refused to it, and nothing changes.
#[test]
fn answer_request_when_the_agent_has_read_that_a_link_closes_the_view_should_refuse_every_command() {
    assert_eq!(accepted_behind_a_link(true), Vec::<String>::new());
}

/// Covers COMPARE-104, COMPARE-105 and GITBASE-085: the same when the agent has read nothing since the link was put in place.
#[test]
fn answer_request_when_a_link_closes_the_view_unread_should_refuse_every_command() {
    assert_eq!(accepted_behind_a_link(false), Vec::<String>::new());
}

/// Runs each command in a view of its own, whose file a link has led outside since it was opened, as an agent with every permission, which has read the
/// comparison after that when `has_read` holds. Returns those that were not refused or that changed something.
#[expect(clippy::expect_used, reason = "a workbench that does not open must fail the test that needs it")]
fn accepted_behind_a_link(has_read: bool) -> Vec<String> {
    let mut wrong = Vec::new();
    for (id, pairs) in COMPARISON_COMMANDS.into_iter().chain(PEEK_COMMANDS) {
        let shell = PeekedDifferenceShell::peeking(TAPIR).expect("a person opens the view");
        shell.parts.permit_all_but(&[]);
        assert_ne!(shell.view_for_an_agent(), withheld_view(), "{id}: the view is open to the agent at first");
        shell.lead_outside(TAPIR).expect("the folder can be replaced");
        if has_read {
            assert_eq!(shell.parts.versions.read_by_an_agent(), withheld(), "{id}");
        }
        let before = shell.facts();
        let said = shell.run_as_an_agent(id, pairs);
        let has_changed = shell.facts() != before;
        if !said.contains(OUTSIDE_REFUSAL) || has_changed {
            wrong.push(format!("{id}, something has changed: {has_changed}: {said}"));
        }
    }
    wrong
}

/// Covers COMPARE-087, COMPARE-101 and COMPARE-104: in a file in its folders an agent opens the view, reads the comparison in it, moves the keyboard, changes
/// the height, promotes and closes it without a permission.
#[test]
fn answer_request_when_the_view_is_open_to_the_agent_should_run_every_command_of_it() {
    // Arrange
    let shell = PeekedDifferenceShell::new(&[HERON]).expect("the workbench opens");
    shell.open(HERON).expect("a person opens the file");
    let versions = &shell.parts.versions;
    let named = versions.named(HERON.path);
    let peek = || {
        let answer = shell.peek_as_an_agent(&[("path", &named), ("line", LINE)]);
        versions.wait_for(HERON, ["two", "second"]);
        answer
    };

    // Act
    let mut answers = vec![peek()];
    let read = versions.read_by_an_agent();
    answers.push(versions.compared.comparison.run_as_an_agent("editor.peek-set-height", &[("rows", "12")]));
    let resized = shell.view_for_an_agent();
    answers.push(versions.compared.comparison.run_as_an_agent("editor.peek-switch-focus", &[]));
    let left = (shell.view_for_an_agent()["hasKeyboard"].clone(), versions.read_by_an_agent());
    answers.push(versions.compared.comparison.run_as_an_agent("editor.peek-close", &[]));
    let closed = shell.view_for_an_agent();
    answers.push(peek());
    answers.push(versions.compared.comparison.run_as_an_agent("editor.peek-promote", &[]));
    versions.wait_for(HERON, ["two", "second"]);

    // Assert
    assert!(answers.iter().all(has_run), "{answers:?}");
    assert_eq!(differences(&read).len(), EVERY.len(), "{read}");
    assert_eq!((&resized["rows"], &resized["hasKeyboard"]), (&json!(12), &json!(true)), "{resized}");
    assert_eq!(left, (json!(false), Value::Null));
    assert_eq!(closed, Value::Null);
    assert_eq!(differences(&versions.read_by_an_agent()).len(), EVERY.len(), "the tab is open to the agent as well");
}

/// Covers COMPARE-082, COMPARE-087, COMPARE-104 and COMPARE-108: undoing in the view needs Discard Unsaved Work as in a tab, with arguments and without, for
/// the command and for the answer. Without it nothing changes and it is said which permission is missing; with it the difference is undone once the question is
/// answered, and one Undo of the person brings it back.
#[test]
fn answer_request_when_an_agent_undoes_in_the_view_should_need_the_permission() {
    for is_named in [true, false] {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(HERON).expect("a person opens the view");
        let person = shell.parts.versions.compared.shell();
        let arguments = if is_named { shell.parts.arguments(HERON, ADDED) } else { BTreeMap::default() };
        let everything = text_with(HERON, &EVERY);

        // Act
        shell.parts.permit_all_but(&[DISCARD_UNSAVED_WORK.name]);
        let refused = shell.parts.run_as_an_agent(UNDO, &arguments);
        let when_refused = (person.text(), shell.parts.is_asked_before_undoing());
        shell.parts.permit_only(&[DISCARD_UNSAVED_WORK.name]);
        shell.parts.run_as_an_agent(UNDO, &arguments);
        shell.parts.permit_all_but(&[DISCARD_UNSAVED_WORK.name]);
        let answer_refused = shell.parts.answer_as_an_agent("undo");
        let while_asked = (person.text(), shell.parts.is_asked_before_undoing());
        shell.parts.permit_only(&[DISCARD_UNSAVED_WORK.name]);
        let allowed = shell.parts.answer_as_an_agent("undo");
        let text_when_allowed = person.text();
        person.run("edit.undo", &[]);

        // Assert
        assert!(refused.contains(&permission_refusal(&DISCARD_UNSAVED_WORK)), "named: {is_named}: {refused}");
        assert_eq!(when_refused, (everything.clone(), false), "named: {is_named}: {refused}");
        assert!(answer_refused.contains(&permission_refusal(&DISCARD_UNSAVED_WORK)), "named: {is_named}: {answer_refused}");
        assert_eq!(while_asked, (everything.clone(), true), "named: {is_named}: {answer_refused}");
        assert_eq!(text_when_allowed.trim_end(), text_after(UNDO, HERON, ADDED), "named: {is_named}: {allowed}");
        assert_eq!(person.text(), everything, "named: {is_named}: one step brings it back");
        assert_eq!(shell.parts.disk_text(HERON), Some(everything), "named: {is_named}: nothing is saved");
    }
}

/// Covers COMPARE-080, COMPARE-087 and COMPARE-104: staging in the view needs no permission, takes just the difference that is shown, and leaves the document.
#[test]
fn answer_request_when_an_agent_stages_in_the_view_should_stage_just_that_difference() {
    for is_named in [true, false] {
        // Arrange
        let shell = PeekedDifferenceShell::peeking(HERON).expect("a person opens the view");
        shell.parts.permit_only(&[]);
        let arguments = if is_named { shell.parts.arguments(HERON, ADDED) } else { BTreeMap::default() };

        // Act
        let told = shell.parts.run_as_an_agent(STAGE, &arguments);

        // Assert
        assert_eq!(shell.parts.staged_text(HERON), text_after(STAGE, HERON, ADDED), "named: {is_named}: {told}");
        assert_eq!(shell.parts.versions.compared.shell().text(), text_with(HERON, &EVERY), "named: {is_named}: {told}");
    }
}

/// Covers COMPARE-087 and COMPARE-105: when a person asks for the view in a new file, the status bar says why there is none. To an agent that may not use the
/// file it does not name it.
#[test]
fn answer_request_when_a_closed_file_has_no_view_should_not_name_it_in_the_status_bar() {
    // Arrange
    let shell = PeekedDifferenceShell::new(&[HERON]).expect("the workbench opens");
    let compared = &shell.parts.versions.compared;
    compared.repository.write("Side/Axolotl.cs", "new\n").expect("the file can be written");
    let named = shell.parts.versions.named("Side/Axolotl.cs");
    compared.shell().run("file.open-file", &[("path", &named)]);
    compared.shell().run("git.refresh", &[]);
    compared.wait_until("the new file is read", |waiting| waiting.shell().state("git.changed-files").to_string().contains("Axolotl"));
    let before = compared.shell().state("shell.status-bar");

    // Act
    compared.shell().run(PEEK, &[("path", &named), ("line", "1")]);
    compared.wait_until("the status bar says why", |waiting| waiting.shell().state("shell.status-bar") != before);

    // Assert
    let read = compared.read_prepared("shell.status-bar").to_string();
    assert_eq!(shell.view(), Value::Null);
    assert!(!read.to_lowercase().contains("axolotl"), "{read}");
}
