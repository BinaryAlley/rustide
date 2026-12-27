//! Hostile-input tests for the files of which an AI agent may ask who changed their lines (specs/git/connections-to-other-features.md: GITLINK-041, GITLINK-044
//! and GITLINK-045; specs/editor/comparison.md: COMPARE-105; specs/git/shared-behavior.md: GITBASE-085, GITBASE-090, GITBASE-093, GITBASE-097 and GITBASE-098;
//! specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only.

use std::fs;

use rustide_automation::AutomationResponse;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use serde_json::{Value, json};

use crate::{
    annotated_files_shell::{ANNOTATE, AnnotatedFilesShell, DOCUMENTS, noted, without_the_caret_note},
    compared_commits_shell::{HERON, IBIS, OKAPI, QUOKKA, TAPIR},
    compared_versions_shell::failure,
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
};

/// Paths in closed places below the top folder, some with a file and some without, each with what an agent is told.
pub(crate) const CLOSED_PATHS: [(&str, &str); 19] = [
    (OKAPI.path, OUTSIDE_REFUSAL),
    ("Side/Nothing.cs", OUTSIDE_REFUSAL),
    ("Side", OUTSIDE_REFUSAL),
    ("", OUTSIDE_REFUSAL),
    (".git/config", OUTSIDE_REFUSAL),
    (".git/nothing", OUTSIDE_REFUSAL),
    ("App/../Side/Okapi.cs", OUTSIDE_REFUSAL),
    ("App/../Side/Nothing.cs", OUTSIDE_REFUSAL),
    ("App/./Lane//../../Side/Okapi.cs", OUTSIDE_REFUSAL),
    ("App/nothing/../../Side/Okapi.cs", OUTSIDE_REFUSAL),
    (QUOKKA.path, RUSTIDES_FOLDER_REFUSAL),
    ("App/.rt/Nothing.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/Lane/../.rt/Quokka.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/Lane/../.rt/Nothing.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/.git", GIT_FOLDER_REFUSAL),
    ("App/.git/config", GIT_FOLDER_REFUSAL),
    ("App/.git/nothing", GIT_FOLDER_REFUSAL),
    ("App/Lane/.git/config", GIT_FOLDER_REFUSAL),
    ("App/Lane/../.git/config", GIT_FOLDER_REFUSAL),
];

/// Other spellings that Windows takes for closed places.
pub(crate) const SPELLED_FOR_WINDOWS: [(&str, &str); 8] = [
    ("SIDE/OKAPI.CS", OUTSIDE_REFUSAL),
    ("Side/Okapi.cs.", OUTSIDE_REFUSAL),
    ("Side/Okapi.cs::$DATA", OUTSIDE_REFUSAL),
    ("App/.RT/quokka.CS", RUSTIDES_FOLDER_REFUSAL),
    ("App/.rt./Quokka.cs", RUSTIDES_FOLDER_REFUSAL),
    ("App/.GIT/config", GIT_FOLDER_REFUSAL),
    ("App/.git./config", GIT_FOLDER_REFUSAL),
    ("App/.git::$INDEX_ALLOCATION/config", GIT_FOLDER_REFUSAL),
];

/// Returns the whole path of each of [`CLOSED_PATHS`], and of the other spellings of this system, with the sentence of its place.
pub(crate) fn closed_cases(annotated: &AnnotatedFilesShell) -> Vec<(String, &'static str)> {
    let for_this_system: &[(&str, &str)] = if cfg!(windows) { &SPELLED_FOR_WINDOWS } else { &[] };
    let folder = annotated.compared().repository.folder();
    let mut cases: Vec<(String, &str)> =
        CLOSED_PATHS.iter().chain(for_this_system).map(|(path, refusal)| (folder.join(path).to_string_lossy().into_owned(), *refusal)).collect();
    if cfg!(windows) {
        cases.push((format!(r"\\?\{}", annotated.versions.named(OKAPI.path)), OUTSIDE_REFUSAL));
        cases.push((r"\\rustide-test.invalid\share\Okapi.cs".to_owned(), OUTSIDE_REFUSAL));
    }
    cases
}

/// Runs a command as an agent, as `run` does with a path, for each of `cases`, whole paths with the sentence of their place, and returns those that it answers
/// in other words, or that change something.
pub(crate) fn not_refused_alike(annotated: &AnnotatedFilesShell, cases: &[(String, &str)], run: impl Fn(&str) -> AutomationResponse) -> Vec<String> {
    let before = annotated.facts();
    let mut wrong = Vec::new();
    for (path, refusal) in cases {
        let answer = run(path);
        // The answer may name the path that was given, and nothing else beside the sentence.
        let sentence = failure(&answer).map(|message| message.replace(path, "").trim().to_owned());
        if sentence.as_deref() != Some(refusal) || annotated.facts() != before {
            wrong.push(format!("{path}: {answer:?}"));
        }
    }
    wrong
}

/// Covers GITLINK-045, GITBASE-085, GITBASE-098, MCPOPTIONS-054 and MCPOPTIONS-062: no tab opens for a path in a closed place. The answer is the sentence of
/// the place, whether a file is there or not, however the path is written, and whether or not a person has the notes of that file open.
#[test]
fn answer_request_when_an_agent_annotates_a_closed_path_should_refuse_it_alike() {
    for opened in [None, Some(OKAPI), Some(QUOKKA)] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        if let Some(file) = opened {
            annotated.annotate_as_a_person(file.path).expect("a person opens the notes");
        }
        let cases = closed_cases(&annotated);

        // Act
        let wrong = not_refused_alike(&annotated, &cases, |path| annotated.annotate_as_an_agent(path));

        // Assert
        assert_eq!(wrong, Vec::<String>::new(), "open: {opened:?}");
    }
}

/// Covers GITBASE-093 and MCPOPTIONS-062: a relative path is refused, in the same words whether or not a file is there.
#[test]
fn answer_request_when_an_agent_annotates_a_relative_path_should_refuse_it_alike() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let before = annotated.facts();

    // Act
    let answers = [["Side/Okapi.cs", "Side/Nothing.cs"], ["../Side/Okapi.cs", "../Side/Nothing.cs"], [".rt/Quokka.cs", ".rt/Nothing.cs"]]
        .map(|pair| pair.map(|path| failure(&annotated.annotate_as_an_agent(path)).map(|message| message.replace(path, ""))));

    // Assert
    assert!(answers.iter().all(|[there, missing]| there.is_some() && there == missing), "{answers:?}");
    assert_eq!(annotated.facts(), before);
}

/// Covers GITLINK-041, GITLINK-045, GITBASE-085 and COMPARE-105: without a path the command means the active document, or the file of the tab with notes that
/// is active, with the same limits.
#[test]
fn answer_request_when_an_agent_annotates_what_a_person_looks_at_should_refuse_a_closed_file() {
    for (file, refusal) in [(OKAPI, OUTSIDE_REFUSAL), (QUOKKA, RUSTIDES_FOLDER_REFUSAL)] {
        for is_annotated in [false, true] {
            // Arrange
            let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
            if is_annotated {
                annotated.annotate_as_a_person(file.path).expect("a person opens the notes");
            } else {
                annotated.compared().shell().run("file.open-file", &[("path", &annotated.versions.named(file.path))]);
            }
            let before = annotated.facts();

            // Act
            let answer = annotated.compared().comparison.run_as_an_agent(ANNOTATE, &[]);

            // Assert
            assert!(before[1].to_string().contains(".cs"), "{}, annotated: {is_annotated}: a tab is active", file.path);
            assert!(failure(&answer).is_some_and(|message| message.contains(refusal)), "{}, annotated: {is_annotated}: {answer:?}", file.path);
            assert_eq!(annotated.facts(), before, "{}, annotated: {is_annotated}", file.path);
        }
    }
}

/// Covers GITLINK-045, GITBASE-085, COMPARE-105 and MCPOPTIONS-062: a link that leads outside is followed before the notes open. The refusal is the same
/// whether or not a file is there, and it does not name where the link leads.
#[test]
fn answer_request_when_a_link_leads_the_file_outside_should_refuse_to_annotate_it() {
    let mut wrong = Vec::new();
    for text in [Some("leaked\nlines\n"), None] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        annotated.lead_lane_outside(text).expect("the folder can be replaced");

        // Act
        let answer = annotated.annotate_as_an_agent(&annotated.versions.named(TAPIR.path));
        let is_refused = annotated.is_refused_in_the_end(&answer);

        // Assert
        let said = annotated.said(&answer);
        let target = annotated.compared().outside().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        if !is_refused || !annotated.notes().is_null() {
            wrong.push(format!("{text:?}: {said}, the notes: {}", annotated.notes()));
        }
        assert!(!target.is_empty() && !said.contains(&target), "{text:?}: {said}");
        let told = annotated.compared().told_prepared();
        wrong.extend(told.iter().filter(|(_, value)| value.contains("leaked")).map(|(id, _)| format!("{text:?}: {id}")));
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers GITLINK-041, GITLINK-045, GITBASE-085 and COMPARE-105: a link leads the file outside after the agent opened its notes. The agent cannot bring the tab
/// up to date with the text from there, whether or not it has read the state since.
#[test]
fn answer_request_when_a_link_closes_the_annotated_file_should_refuse_to_bring_the_tab_up_to_date() {
    for (has_read, is_named) in [(false, true), (true, true), (false, false), (true, false)] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let named = annotated.versions.named(TAPIR.path);
        let opened = annotated.annotate_as_an_agent(&named);
        annotated.wait_for_the_notes(TAPIR.path);
        annotated.lead_lane_outside(Some("leaked\nlines\n")).expect("the folder can be replaced");
        if has_read {
            annotated.notes_for_an_agent();
        }

        // Act
        let pairs: &[(&str, &str)] = if is_named { &[("path", &named)] } else { &[] };
        let answer = annotated.compared().comparison.run_as_an_agent(ANNOTATE, pairs);
        let case = format!("read: {has_read}, named: {is_named}");
        annotated
            .compared()
            .wait_until("a refusal or the other text", |_| annotated.said(&answer).contains(OUTSIDE_REFUSAL) || annotated.notes()["lineCount"] == json!(2));

        // Assert
        let documents = annotated.compared().shell().state(DOCUMENTS).to_string();
        assert!(has_run(&opened), "{case}: it is open to the agent at first: {opened:?}");
        assert!(annotated.said(&answer).contains(OUTSIDE_REFUSAL), "{case}: {answer:?}");
        assert!(!documents.contains("leaked"), "{case}: {documents}");
    }
}

/// Covers GITBASE-090 and MCPOPTIONS-062: a file whose name is no valid text cannot be named by an agent, not in the quoted form of the states either. The
/// answer does not tell whether Git has the file, and no tab opens.
#[test]
fn answer_request_when_an_agent_names_a_file_whose_name_is_no_text_should_refuse_it() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let entries: [(&str, u8, &[u8]); 2] = [("100644", 0, b"App/caf\xE9.cs"), ("100644", 0, b"Side/caf\xE9.cs")];
    annotated.compared().repository.add_to_index(&entries).expect("the index takes the names");
    annotated.commit(true).expect("they can be committed");
    let before = annotated.facts();

    // Act
    let answers = [[r#""App/caf\351.cs""#, r#""App/caf\352.cs""#], [r#""Side/caf\351.cs""#, r#""Side/caf\352.cs""#]]
        .map(|pair| pair.map(|path| failure(&annotated.annotate_as_an_agent(path)).map(|message| message.replace(path, ""))));

    // Assert
    assert!(answers.iter().all(|[there, missing]| there.is_some() && there == missing), "{answers:?}");
    assert_eq!(annotated.facts(), before);
}

/// Covers GITLINK-044 and GITBASE-097: neither for an agent nor for a person does a program start that the configuration and the attributes of the repository
/// name. A file with a filter gets no notes, and it is said why.
#[test]
fn answer_request_when_the_repository_names_programs_should_start_none_of_them() {
    for is_an_agent in [true, false] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let repository = &annotated.compared().repository;
        let marker = repository.root().join("started");
        let marking = format!("touch '{}'; cat", marker.to_string_lossy().replace('\\', "/"));
        repository.write(".gitattributes", "Heron.cs diff=custom\nIbis.cs filter=custom\n").expect("the file can be written");
        annotated.commit(false).expect("it can be committed");
        for name in ["diff.custom.textconv", "diff.custom.command", "diff.external", "filter.custom.smudge", "core.pager", "gpg.program"] {
            repository.git(["config", name, &marking]).expect("the setting can be written");
        }
        repository.git(["config", "log.showSignature", "true"]).expect("the setting can be written");
        drop(repository.git(["diff", "HEAD~2", "HEAD", "--", HERON.path]));
        let is_started_by_git = fs::remove_file(&marker).is_ok();
        let annotate = |path: &str| {
            if is_an_agent {
                annotated.annotate_as_an_agent(path);
            } else {
                annotated.compared().shell().run(ANNOTATE, &[("path", path)]);
            }
        };

        // Act
        annotate(&annotated.versions.named(IBIS.path));
        annotated.compared().wait_until("it is said why there are no notes", |waiting| {
            waiting.shell().state("git.repository").pointer("/message/text").is_some_and(Value::is_string)
        });
        let of_the_filtered_file = annotated.notes();
        annotate(&annotated.versions.named(HERON.path));
        annotated.wait_for_the_notes(HERON.path);

        // Assert
        assert!(is_started_by_git, "Git itself starts the program, or this test would show nothing");
        assert_eq!(of_the_filtered_file, Value::Null, "an agent: {is_an_agent}");
        assert_eq!(noted(&annotated.notes(), "isCommitted"), vec![json!(true); 6], "an agent: {is_an_agent}");
        assert!(!marker.exists(), "an agent: {is_an_agent}: a program of the repository was started");
    }
}

/// Covers GITLINK-041, GITLINK-045 and AGENTS.md rule 61: an agent needs no permission for a file in its folders. It brings the tab up to date without
/// naming the file, and copies its text. It reads what a person reads at the same moment, and of the block with the caret all but where the repository lies.
#[test]
fn answer_request_when_an_agent_annotates_a_file_in_its_folders_should_show_the_notes() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");

    // Act
    let answer = annotated.annotate_as_an_agent(&annotated.versions.named(HERON.path));
    annotated.wait_for_the_notes(HERON.path);
    let again = annotated.compared().comparison.run_as_an_agent(ANNOTATE, &[]);
    annotated.wait_for_the_notes(HERON.path);
    let (notes, seen) = (annotated.notes_for_an_agent(), annotated.notes());
    let caret_notes = ["1", "4"].map(|line| annotated.caret_notes_at(line));
    let (_, by_an_agent) = annotated.copies();

    // Assert
    assert!(has_run(&answer) && has_run(&again), "{answer:?}, {again:?}");
    assert_eq!(noted(&notes, "path"), vec![json!(HERON.path); 6], "{notes}");
    assert_eq!(without_the_caret_note(&notes), without_the_caret_note(&seen), "the agent reads what a person sees");
    for [by_a_person, read_by_an_agent] in caret_notes {
        assert_ne!(by_a_person, read_by_an_agent, "the top folder of the repository is closed to the agent");
        assert_eq!(read_by_an_agent, annotated.without_the_repository(&by_a_person));
    }
    assert_eq!(by_an_agent, Some(HERON.text()));
}

/// Covers GITLINK-040, GITLINK-041 and GITLINK-045 for people: they open and read the notes of every file, also behind a link, copy its text, and bring the tab
/// up to date, also after an agent was refused there.
#[test]
fn run_when_a_person_annotates_a_closed_file_should_limit_nothing() {
    for file in [OKAPI, QUOKKA, TAPIR] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let named = annotated.versions.named(file.path);
        if file == TAPIR {
            annotated.lead_lane_outside(Some(&file.text())).expect("the folder can be replaced");
        }
        let refused = annotated.annotate_as_an_agent(&named);
        assert!(file != TAPIR || annotated.is_refused_in_the_end(&refused), "{}: {refused:?}", file.path);

        // Act
        let outcome = annotated.annotate_as_a_person(file.path);
        let again = annotated.compared().shell().run(ANNOTATE, &[]);
        annotated.wait_for_the_notes(file.path);
        let (copied, _) = annotated.copies();

        // Assert
        assert_eq!((outcome, again), (Ok(()), CommandOutcome::Completed), "{}", file.path);
        assert_eq!(noted(&annotated.notes(), "path"), vec![json!(file.path); 6], "{}", file.path);
        assert_eq!(copied, file.text(), "{}", file.path);
    }
}
