//! Hostile-input tests for the single differences that an AI agent may not stage, unstage or undo: those of closed files, of versions that are no longer there,
//! and what no well-behaved caller names (specs/editor/comparison.md: COMPARE-086, COMPARE-103 and COMPARE-105; specs/git/shared-behavior.md: GITBASE-085 and
//! GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only, and have every
//! permission, so that nothing is refused for the lack of one.

use std::{collections::BTreeMap, error::Error, fs, io};

use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use serde_json::Value;

use crate::{
    compared_commits_shell::{HERON, IBIS, OKAPI, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_parts_shell::{ADDED, COMMANDS, ComparedPartsShell, EVERY, REMOVED, STAGE, UNDO, UNSTAGE, changed, section_of, text_after, text_with},
    compared_versions_shell::failure,
    comparison_ways_for_agents::RUSTIDES_FOLDER_REFUSAL,
};

/// What a message says when one of the versions is no longer the one that was named (COMPARE-086).
const HAS_CHANGED: &str = "has changed";

/// Paths in closed places below the top folder, some with a file and some without, each with what an agent is told.
const CLOSED_PATHS: [(&str, &str); 14] = [
    (OKAPI.path, OUTSIDE_REFUSAL),
    ("Side/Nothing.cs", OUTSIDE_REFUSAL),
    ("Side", OUTSIDE_REFUSAL),
    (".git/config", OUTSIDE_REFUSAL),
    (".git/nothing", OUTSIDE_REFUSAL),
    ("App/../Side/Okapi.cs", OUTSIDE_REFUSAL),
    ("App/../Side/Nothing.cs", OUTSIDE_REFUSAL),
    ("../Elsewhere.cs", OUTSIDE_REFUSAL),
    (QUOKKA.path, RUSTIDES_FOLDER_REFUSAL),
    ("App/.rt/Nothing.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/Lane/../.rt/Quokka.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/.git/config", GIT_FOLDER_REFUSAL),
    ("App/.git", GIT_FOLDER_REFUSAL),
    ("App/Lane/.git/hooks/nothing", GIT_FOLDER_REFUSAL),
];

/// Values of arguments, by their names. One without a value is left out.
type Pairs = &'static [(&'static str, Option<&'static str>)];

/// What nobody means who names the difference [`ADDED`], whose right lines are 5 and 6 and which has no left ones.
const HOSTILE: [(&str, Pairs); 27] = [
    ("an index behind the last one", &[("index", Some("4"))]),
    ("a negative index", &[("index", Some("-1"))]),
    ("a huge index", &[("index", Some("18446744073709551615"))]),
    ("an index that no number holds", &[("index", Some("99999999999999999999999999"))]),
    ("an empty index", &[("index", Some(""))]),
    ("a word as the index", &[("index", Some("first"))]),
    ("a fraction as the index", &[("index", Some("1.5"))]),
    ("no index", &[("index", None)]),
    ("no left version", &[("leftVersion", None)]),
    ("no right version", &[("rightVersion", None)]),
    ("a word as the left version", &[("leftVersion", Some("newest"))]),
    ("a negative right version", &[("rightVersion", Some("-1"))]),
    ("a right version that no number holds", &[("rightVersion", Some("99999999999999999999999999"))]),
    ("the line 0", &[("firstLine", Some("0")), ("lastLine", Some("0"))]),
    ("from the line 0", &[("firstLine", Some("0")), ("lastLine", Some("5"))]),
    ("the last line before the first", &[("firstLine", Some("6")), ("lastLine", Some("5"))]),
    ("a line outside the difference", &[("firstLine", Some("1")), ("lastLine", Some("1"))]),
    ("lines behind the text", &[("firstLine", Some("5000")), ("lastLine", Some("5001"))]),
    ("a huge last line", &[("firstLine", Some("5")), ("lastLine", Some("18446744073709551615"))]),
    ("a negative line", &[("firstLine", Some("-5")), ("lastLine", Some("5"))]),
    ("words as lines", &[("firstLine", Some("five")), ("lastLine", Some("six"))]),
    ("only the first line", &[("firstLine", Some("5"))]),
    ("only the last line", &[("lastLine", Some("5"))]),
    ("only the first removed line", &[("firstRemovedLine", Some("7"))]),
    ("only the last removed line", &[("lastRemovedLine", Some("7"))]),
    ("removed lines of another difference", &[("firstRemovedLine", Some("7")), ("lastRemovedLine", Some("7"))]),
    (
        "lines at the right and at the left at once",
        &[("firstLine", Some("5")), ("lastLine", Some("5")), ("firstRemovedLine", Some("7")), ("lastRemovedLine", Some("7"))],
    ),
];

/// Covers COMPARE-105, GITBASE-085, GITBASE-098 and MCPOPTIONS-062: each command refuses a path in a closed place with the sentence of that place, whether or
/// not a file is there and however the path is written, before it looks at anything else. Nothing is staged, changed or saved.
#[test]
fn answer_request_when_an_agent_names_a_closed_path_should_do_nothing_to_a_part_of_it() {
    let mut wrong = Vec::new();
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::new(id, &[HERON, QUOKKA, OKAPI]).expect("the workbench opens");
        parts.permit_all_but(&[]);
        parts.compare(HERON, Some(section_of(id))).expect("the comparison opens");
        let arguments = parts.arguments(HERON, ADDED);
        let facts = || [HERON, QUOKKA, OKAPI].map(|file| parts.facts(file));
        let before = facts();
        for (path, refusal) in CLOSED_PATHS {
            let named = parts.versions.compared.repository.folder().join(path).to_string_lossy().into_owned();
            let with_path = changed(&arguments, &[("path", Some(&named))]);
            let alone: BTreeMap<String, String> = [("path".to_owned(), named.clone())].into();
            for given in [changed(&with_path, &[("index", Some("nothing"))]), with_path, alone] {
                // Act
                let answer = parts.start_as_an_agent(id, &given);
                parts.end_of(&answer);

                // Assert
                // The answer may name the path that was given, and nothing else beside the sentence.
                if failure(&answer).map(|message| message.replace(&named, "").trim().to_owned()).as_deref() != Some(refusal) {
                    wrong.push(format!("{id}, {path:?}, {given:?}: {answer:?}"));
                }
            }
        }
        assert_eq!(facts(), before, "{id}");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-103, COMPARE-105, MCPOPTIONS-054 and MCPOPTIONS-059: in a comparison of a closed file that a person has open, also of one whose earlier path
/// alone is closed, each command answers an agent with the sentence of the closed place, with the right arguments and without any. The person can go on.
#[test]
fn answer_request_when_a_person_compares_a_closed_file_should_do_nothing_to_a_part_for_an_agent() {
    let mut wrong = Vec::new();
    for id in COMMANDS {
        for (file, refusal) in [(QUOKKA, RUSTIDES_FOLDER_REFUSAL), (OKAPI, OUTSIDE_REFUSAL), (WOMBAT, OUTSIDE_REFUSAL)] {
            // Arrange
            let parts = ComparedPartsShell::new(id, &[file]).expect("the workbench opens");
            parts.permit_all_but(&[]);
            // The new path of the renamed file is staged, so only the comparison with the last commit has the closed one.
            let section = (file != WOMBAT || id == UNSTAGE).then(|| section_of(id));
            parts.compare(file, section).expect("the person compares it");
            assert_eq!(parts.versions.read_by_an_agent(), withheld(), "{id}, {}: the comparison is closed to the agent", file.path);
            let arguments = parts.arguments(file, ADDED);
            let before = parts.facts(file);
            for given in [arguments.clone(), changed(&arguments, &[("index", Some("99"))]), BTreeMap::new()] {
                // Act
                let told = parts.run_as_an_agent(id, &given);

                // Assert
                let tells_the_name = file == WOMBAT && told.to_lowercase().contains("numbat");
                if !told.contains(refusal) || tells_the_name || parts.facts(file) != before {
                    wrong.push(format!("{id}, {}, {given:?}: {told}", file.path));
                }
            }
            if file != WOMBAT {
                let outcome = parts.carry_out_as_a_person(id, &arguments);
                assert_eq!(parts.changed_text(id, file), text_after(id, file, ADDED), "{id}, {}: the person: {outcome:?}", file.path);
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Leads the folder of [`TAPIR`] outside, where the file is with `text` or is not.
///
/// # Errors
///
/// Returns why the link or the file could not be made.
fn lead_outside(parts: &ComparedPartsShell, text: Option<&str>) -> io::Result<()> {
    parts.versions.compared.lead_lane_outside()?;
    if let Some(text) = text { fs::write(parts.versions.compared.outside().join("Tapir.cs"), text) } else { Ok(()) }
}

/// Covers COMPARE-104, COMPARE-105, GITBASE-085 and MCPOPTIONS-062: once a link leads the compared file outside, each command is refused with the same
/// sentence, whether the file is there or not, although its name lies in the solution's folder and the comparison was open to the agent before.
#[test]
fn answer_request_when_a_link_leads_the_compared_file_outside_should_do_nothing_to_a_part_of_it() {
    let mut wrong = Vec::new();
    for id in COMMANDS {
        for text in [Some("elsewhere\n"), None] {
            // Arrange
            let parts = ComparedPartsShell::comparing(id, TAPIR).expect("the comparison opens");
            parts.permit_all_but(&[]);
            assert_ne!(parts.versions.read_by_an_agent(), withheld(), "{id}: the comparison is open to the agent at first");
            let arguments = parts.arguments(TAPIR, ADDED);
            lead_outside(&parts, text).expect("the link and the file can be made");
            let before = parts.facts(TAPIR);

            // Act
            let told = parts.run_as_an_agent(id, &arguments);

            // Assert
            if !told.contains(OUTSIDE_REFUSAL) || parts.facts(TAPIR) != before {
                wrong.push(format!("{id}, there: {}: {told}", text.is_some()));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Changes a text of the comparison that the command `id` works on in such a way that the difference [`ADDED`] is no longer there, and waits until the
/// comparison shows it. For staging and undoing a person deletes its lines in the document and saves; for unstaging the file is staged without them.
#[expect(clippy::expect_used, reason = "a text that cannot be changed must fail the test that needs it")]
fn take_the_difference_away(parts: &ComparedPartsShell, id: &str) {
    let shell = parts.versions.compared.shell();
    let others: Vec<usize> = EVERY.into_iter().filter(|index| *index != ADDED).collect();
    if id == UNSTAGE {
        let repository = &parts.versions.compared.repository;
        repository.write(HERON.path, &text_with(HERON, &others)).expect("the file can be written");
        repository.git(["add", "--", HERON.path]).expect("the file can be staged");
        parts.versions.refresh();
    } else {
        let text = text_with(HERON, &EVERY);
        let start = text.find("inserted").expect("the text has the added lines").to_string();
        let end = text.find("five").expect("the text has the line behind them").to_string();
        shell.run("editor.set-selection", &[("anchor", &start), ("head", &end)]);
        shell.run("edit.delete", &[]);
        shell.run("file.save", &[]);
    }
    parts.versions.compared.wait_until("the comparison follows", |waiting| {
        let seen = waiting.shell().state("comparison.active");
        seen.get("isComputing") == Some(&Value::Bool(false)) && !seen.to_string().contains("inserted")
    });
    shell.settle();
}

/// Covers COMPARE-086 and COMPARE-103: an agent that names the versions from before a change, in which the difference went away, changes nothing, and is told
/// that the file has changed. With the versions of now the command works, for the difference that has the number then.
#[test]
fn answer_request_when_the_named_versions_are_gone_should_do_nothing_and_say_that_the_file_has_changed() {
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let earlier = parts.arguments(HERON, ADDED);
        take_the_difference_away(&parts, id);
        let now = parts.arguments(HERON, ADDED);
        let before = parts.facts(HERON);

        // Act
        let told = parts.run_as_an_agent(id, &earlier);
        let after = parts.facts(HERON);
        let told_now = parts.carry_out_as_an_agent(id, &now);

        // Assert
        assert_ne!(earlier, now, "{id}: the versions are other ones");
        assert!(told.contains(HAS_CHANGED), "{id}: {told}");
        assert_eq!(after, before, "{id}: {told}");
        let applied: &[usize] = if id == STAGE { &[REMOVED] } else { &[0, 3] };
        assert_eq!(parts.changed_text(id, HERON), text_with(HERON, applied).trim_end(), "{id}: {told_now}");
    }
}

/// Creates what [`ComparedPartsShell::comparing`] does for the command `id` and [`HERON`], with a version at the left that is staged and not committed, so that
/// the comparison follows what is staged (COMPARE-071).
///
/// # Errors
///
/// Returns what could not be made, also that the left version is another one.
fn comparing_with_the_staged_version(id: &str) -> Result<ComparedPartsShell, Box<dyn Error>> {
    let parts = ComparedPartsShell::new(id, &[HERON])?;
    let repository = &parts.versions.compared.repository;
    repository.write(HERON.path, "committed\n")?;
    repository.git(["add", "--", HERON.path])?;
    repository.git(["commit", "--quiet", "--message", "Another text"])?;
    let before = parts.versions.compared.shell().state("git.changed-files");
    stage(&parts, &[])?;
    parts.versions.compared.wait_until("the staged file is read", |waiting| waiting.shell().state("git.changed-files") != before);
    parts.compare(HERON, Some(section_of(id)))?;
    let version = parts.versions.seen().pointer("/left/version").map_or_default(Value::to_string);
    if version.to_lowercase().contains("staged") { Ok(parts) } else { Err(format!("the left version is {version}").into()) }
}

/// Stages [`HERON`] with the differences `applied`, as another program does, leaves the file on the disk with all of them, and has the repository read.
///
/// # Errors
///
/// Returns why that failed.
fn stage(parts: &ComparedPartsShell, applied: &[usize]) -> io::Result<()> {
    let repository = &parts.versions.compared.repository;
    repository.write(HERON.path, &text_with(HERON, applied))?;
    repository.git(["add", "--", HERON.path])?;
    repository.write(HERON.path, &text_with(HERON, &EVERY))?;
    parts.versions.refresh();
    Ok(())
}

/// Covers COMPARE-080 and COMPARE-086: while a comparison with the last commit is shown, another program stages a part of the file. An agent that stages a
/// difference then does not take that part out of the next commit: either both are staged, or nothing changes and it is told that the file has changed.
#[test]
fn answer_request_when_another_part_was_staged_meanwhile_should_not_take_it_out() {
    // Arrange
    let parts = ComparedPartsShell::comparing(STAGE, HERON).expect("the comparison opens");
    parts.permit_all_but(&[]);
    stage(&parts, &[REMOVED]).expect("the part can be staged");
    parts.versions.compared.shell().settle();

    // Act
    let told = parts.run_as_an_agent(STAGE, &parts.arguments(HERON, 0));

    // Assert
    let staged = parts.staged_text(HERON);
    let is_left_alone = staged == text_with(HERON, &[REMOVED]).trim_end() && told.contains(HAS_CHANGED);
    assert!(is_left_alone || staged == text_with(HERON, &[0, REMOVED]).trim_end(), "{told}: {staged}");
}

/// Covers COMPARE-086 and COMPARE-103: when only the version at the left has changed, because the difference was staged elsewhere, its number is that of the
/// next difference. An agent that names the version from before is told that the file has changed, and nothing happens to the next one.
#[test]
fn answer_request_when_the_left_version_has_changed_should_not_take_the_difference_that_has_the_number_now() {
    for id in [STAGE, UNDO] {
        // Arrange
        let parts = comparing_with_the_staged_version(id).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let earlier = parts.arguments(HERON, ADDED);
        stage(&parts, &[ADDED]).expect("the difference can be staged");
        parts.versions.compared.wait_until("the comparison follows", |waiting| waiting.shell().state("comparison.active")["differenceCount"] == 3);
        parts.versions.compared.shell().settle();
        let before = parts.facts(HERON);

        // Act
        let told = parts.run_as_an_agent(id, &earlier);

        // Assert
        assert!(told.contains(HAS_CHANGED), "{id}: {told}");
        assert_eq!(parts.facts(HERON), before, "{id}: {told}");
    }
}

/// Covers COMPARE-086 and COMPARE-103: the versions of a comparison that was closed name nothing in one of the same file that was opened later, when the file
/// has changed in between.
#[test]
fn answer_request_when_the_comparison_was_opened_again_should_not_take_the_versions_of_the_earlier_one() {
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let earlier = parts.arguments(HERON, ADDED);
        parts.versions.close();
        let repository = &parts.versions.compared.repository;
        repository.write(HERON.path, &text_with(HERON, &[0, REMOVED, 3])).expect("the file can be written");
        if id == UNSTAGE {
            repository.git(["add", "--", HERON.path]).expect("the file can be staged");
        }
        parts.versions.refresh();
        parts.versions.compared.shell().settle();
        parts.compare(HERON, Some(section_of(id))).expect("the comparison opens again");
        let before = parts.facts(HERON);
        assert_eq!(parts.versions.seen().get("differenceCount"), Some(&Value::from(3)), "{id}: the comparison has the new text");

        // Act
        let told = parts.run_as_an_agent(id, &earlier);

        // Assert
        assert!(told.contains(HAS_CHANGED), "{id}: {told}");
        assert_eq!(parts.facts(HERON), before, "{id}: {told}");
    }
}

/// Covers COMPARE-086 and COMPARE-103: versions that never were name nothing that an agent has seen. Nothing is done,
/// and it is told that the file has changed.
#[test]
fn answer_request_when_the_named_versions_never_were_should_do_nothing_and_say_that_the_file_has_changed() {
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let arguments = parts.arguments(HERON, ADDED);
        let before = parts.facts(HERON);
        for name in ["leftVersion", "rightVersion"] {
            // Act
            let told = parts.run_as_an_agent(id, &changed(&arguments, &[(name, Some("987654321"))]));

            // Assert
            assert!(told.contains(HAS_CHANGED), "{id}, {name}: {told}");
            assert_eq!(parts.facts(HERON), before, "{id}, {name}: {told}");
        }
    }
}

/// Covers COMPARE-103: the versions of one file name no difference of another one, which is open to the agent as well but not compared. Neither file changes.
#[test]
fn answer_request_when_an_agent_names_another_file_than_the_compared_one_should_change_neither() {
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::new(id, &[HERON, IBIS]).expect("the workbench opens");
        parts.permit_all_but(&[]);
        parts.compare(HERON, Some(section_of(id))).expect("the comparison opens");
        let arguments = parts.arguments(HERON, ADDED);
        let of_the_other = changed(&arguments, &[("path", Some(&parts.versions.named(IBIS.path)))]);
        let before = [HERON, IBIS].map(|file| parts.facts(file));

        // Act
        let told = parts.run_as_an_agent(id, &of_the_other);
        let after = [HERON, IBIS].map(|file| parts.facts(file));
        let told_of_the_compared = parts.carry_out_as_an_agent(id, &arguments);

        // Assert
        assert_eq!(after, before, "{id}: {told}");
        assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, ADDED), "{id}: the compared file: {told_of_the_compared}");
    }
}

/// Covers COMPARE-083 and COMPARE-103: numbers and lines that name nothing, or only a part of what is needed, fail with a message, and nothing changes. The
/// right arguments work in the same comparison afterwards.
#[test]
fn answer_request_when_an_agent_names_no_part_of_the_difference_should_fail_and_change_nothing() {
    let mut wrong = Vec::new();
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let arguments = parts.arguments(HERON, ADDED);
        let before = parts.facts(HERON);
        for (case, pairs) in HOSTILE {
            // Act
            let answer = parts.start_as_an_agent(id, &changed(&arguments, pairs));
            let told = parts.end_of(&answer);

            // Assert
            if !parts.has_failed(&answer) {
                wrong.push(format!("{id}, {case}: {told}"));
            }
            assert_eq!(parts.facts(HERON), before, "{id}, {case}: {told}");
        }
        let told = parts.carry_out_as_an_agent(id, &arguments);
        assert_eq!(parts.changed_text(id, HERON), text_after(id, HERON, ADDED), "{id}, the right arguments: {told}");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-103: without an open comparison there is no difference that a number could name, so nothing happens to a file that is open to the agent.
#[test]
fn answer_request_when_nothing_is_compared_should_fail_and_change_nothing() {
    for id in COMMANDS {
        // Arrange
        let parts = ComparedPartsShell::comparing(id, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let arguments = parts.arguments(HERON, ADDED);
        parts.versions.close();
        let before = parts.facts(HERON);
        for given in [arguments, BTreeMap::new()] {
            // Act
            let answer = parts.start_as_an_agent(id, &given);
            let told = parts.end_of(&answer);

            // Assert
            assert!(parts.has_failed(&answer), "{id}, {given:?}: {told}");
            assert_eq!(parts.facts(HERON), before, "{id}, {given:?}: {told}");
        }
    }
}

/// Covers COMPARE-081, COMPARE-082 and COMPARE-104: undoing needs a right text that can be edited, which staged changes do not have, and each of the other two
/// commands works on one kind of comparison only. In another one nothing happens.
#[test]
fn answer_request_when_the_comparison_is_of_the_other_kind_should_change_nothing() {
    for (id, of) in [(STAGE, UNSTAGE), (UNSTAGE, STAGE), (UNDO, UNSTAGE)] {
        // Arrange
        let parts = ComparedPartsShell::comparing(of, HERON).expect("the comparison opens");
        parts.permit_all_but(&[]);
        let arguments = parts.arguments(HERON, ADDED);
        let before = parts.facts(HERON);

        // Act
        let answer = parts.start_as_an_agent(id, &arguments);
        let told = parts.end_of(&answer);

        // Assert
        assert!(parts.has_failed(&answer), "{id}: {told}");
        assert_eq!(parts.facts(HERON), before, "{id}: {told}");
    }
}
