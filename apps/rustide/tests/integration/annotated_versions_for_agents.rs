//! Hostile-input tests for `git.annotate-version`, with which an AI agent opens an earlier version of a file with who changed each line
//! (specs/git/connections-to-other-features.md: GITLINK-041, GITLINK-043 and GITLINK-045; specs/editor/comparison.md: COMPARE-105 and COMPARE-106;
//! specs/git/shared-behavior.md: GITBASE-085 and GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use
//! the solution's folder only.

use rustide_automation::AutomationResponse;
use serde_json::{Value, json};

use crate::{
    annotated_files_shell::{AnnotatedFilesShell, DOCUMENTS, message_in, noted},
    annotation_refusals_for_agents::{closed_cases, not_refused_alike},
    annotations_for_agents::naming,
    compared_commits_shell::{HERON, OKAPI, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_versions_shell::{failure, lines_of, telling_lines},
    comparison_ways_for_agents::has_run,
};

/// The command that shows who changed each line of a file in a version of it.
const ANNOTATE_VERSION: &str = "git.annotate-version";

/// The id of a commit that no repository has.
const UNKNOWN_COMMIT: &str = "0123456789012345678901234567890123456789";

/// Returns the ids of the older and the newer commit.
fn commits(annotated: &AnnotatedFilesShell) -> [String; 2] {
    annotated.compared().commits().map(|id| id.trim().to_owned())
}

/// Runs the command as an agent for the whole path `path` in `commit`.
fn annotate_as_an_agent(annotated: &AnnotatedFilesShell, path: &str, commit: &str) -> AutomationResponse {
    annotated.versions.compare_as_an_agent(ANNOTATE_VERSION, path, &[("commit", commit)])
}

/// Waits until `answer` or the message bar says why nothing opens, or until there are notes. Returns whether nothing opened.
fn is_nothing_opened(annotated: &AnnotatedFilesShell, answer: &AutomationResponse) -> bool {
    annotated.compared().wait_until("the notes, or why there are none", |waiting| {
        failure(answer).is_some() || message_in(&waiting.shell().state("git.repository")).is_some() || !annotated.notes().is_null()
    });
    annotated.compared().shell().settle();
    annotated.notes().is_null()
}

/// Covers GITLINK-043, GITBASE-085, GITBASE-098, COMPARE-105, MCPOPTIONS-054 and MCPOPTIONS-062: a path in a closed place is refused with the sentence of the
/// place before anything is said of the commit: whether or not the file and the commit are there, and also when no commit can have that name.
#[test]
fn answer_request_when_an_agent_annotates_a_version_of_a_closed_path_should_refuse_it_alike() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let cases = closed_cases(&annotated);
    let [older, newer] = commits(&annotated);

    for commit in [older.as_str(), newer.as_str(), UNKNOWN_COMMIT, "HEAD", "--help", "one\ntwo", ""] {
        // Act
        let wrong = not_refused_alike(&annotated, &cases, |path| annotate_as_an_agent(&annotated, path, commit));

        // Assert
        assert_eq!(wrong, Vec::<String>::new(), "commit: {commit:?}");
    }
}

/// Covers GITLINK-043, GITLINK-045, COMPARE-105 and MCPOPTIONS-062: a version whose path a link leads outside is refused, although its text comes from Git. The
/// answer is the same whether or not the commit has the file, and does not name where the link leads.
#[test]
fn answer_request_when_a_link_leads_the_path_of_a_version_outside_should_refuse_it() {
    let mut told = Vec::new();
    for path in [TAPIR.path, "App/Lane/Nothing.cs"] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        annotated.lead_lane_outside(None).expect("the folder can be replaced");
        let [older, _] = commits(&annotated);
        let named = annotated.versions.named(path);

        // Act
        let answer = annotate_as_an_agent(&annotated, &named, &older);
        let is_refused = annotated.is_refused_in_the_end(&answer);

        // Assert
        let target = annotated.compared().outside().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        let said = annotated.said(&answer);
        assert!(is_refused && annotated.notes().is_null(), "{path}: {said}");
        assert!(!target.is_empty() && !said.contains(&target), "{path}: {said}");
        let message = message_in(&annotated.compared().read_prepared("git.repository")).unwrap_or_default();
        told.push((failure(&answer).map(|text| text.replace(&named, "")), message.replace(&named, "")));
    }
    assert_eq!(told[0], told[1], "whether the commit has the file is not told");
}

/// Covers GITLINK-043, GITLINK-045 and COMPARE-105: in the older commit the file still had a closed path. An agent that names the open one of today gets no
/// notes of it, and is not told where the file was. It is refused the closed one.
#[test]
fn answer_request_when_a_version_had_a_closed_path_should_not_tell_it() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let [older, _] = commits(&annotated);

    // Act
    let answer = annotate_as_an_agent(&annotated, &annotated.versions.named(WOMBAT.path), &older);
    let is_closed = is_nothing_opened(&annotated, &answer);

    // Assert
    let told = annotated.compared().told_prepared();
    assert!(is_closed, "{answer:?}");
    assert!(!annotated.said(&answer).to_lowercase().contains("numbat"), "{}", annotated.said(&answer));
    assert_eq!(naming(&told, "numbat"), Vec::<String>::new());
    assert_eq!(telling_lines(&told, &["before wombat".to_owned()]), Vec::<String>::new());
}

/// Covers COMPARE-106 and GITLINK-043: only an id names a commit. An expression, the name of a branch, an option of Git, a line break or too few digits open
/// nothing, and it is said why.
#[test]
fn answer_request_when_an_agent_names_no_commit_by_its_id_should_open_no_version() {
    let names = ["HEAD", "HEAD~1", "main", "abc", "--contents=leaked", "-s", "{id}^", "{id}:App/Heron.cs", "{id}\n--porcelain", "{id}..HEAD", UNKNOWN_COMMIT];
    let mut wrong = Vec::new();
    for name in names {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let [older, _] = commits(&annotated);

        // Act
        let answer = annotate_as_an_agent(&annotated, &annotated.versions.named(HERON.path), &name.replace("{id}", &older));

        // Assert
        if !is_nothing_opened(&annotated, &answer) {
            wrong.push(format!("{name:?}: {answer:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers GITLINK-041, GITLINK-043, GITLINK-045 and AGENTS.md rule 61: an agent opens a version of a file in its folders without a permission, also by a short
/// id, reads its notes and copies its text. The titles that it is told leave the commit out.
#[test]
fn answer_request_when_an_agent_annotates_a_version_in_its_folders_should_show_its_notes() {
    for length in [40, 8] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let [older, _] = commits(&annotated);
        let short: String = older.chars().take(8).collect();

        // Act
        let answer = annotate_as_an_agent(&annotated, &annotated.versions.named(HERON.path), &older.chars().take(length).collect::<String>());
        annotated.wait_for_the_notes(HERON.path);

        // Assert
        let notes = annotated.notes_for_an_agent();
        let (_, by_an_agent) = annotated.copies();
        let titles = [annotated.compared().shell().state(DOCUMENTS), annotated.compared().read_prepared(DOCUMENTS)].map(|documents| titles_in(&documents));
        assert!(has_run(&answer), "{length} digits: {answer:?}");
        assert_eq!(noted(&notes, "commit"), vec![json!(older); 6], "{length} digits: {notes}");
        assert_eq!(by_an_agent, Some(HERON.old_text()), "{length} digits");
        assert!(titles[0].contains(&short), "{length} digits: a person sees the commit: {titles:?}");
        assert!(!titles[1].contains(&short), "{length} digits: {titles:?}");
    }
}

/// Returns the titles of the tabs in `documents`, one in each line.
fn titles_in(documents: &Value) -> String {
    let entries = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    entries.iter().map(|entry| entry.get("title").cloned().unwrap_or_default().to_string()).collect::<Vec<_>>().join("\n")
}

/// Covers GITLINK-045, GITBASE-085, COMPARE-105 and MCPOPTIONS-054: of a version that a person opened under a closed path, also one that only an earlier commit
/// has, an agent reads only that it is withheld, and it copies nothing.
#[test]
fn answer_request_when_a_person_annotates_a_version_of_a_closed_file_should_tell_an_agent_nothing_of_it() {
    for (file, path) in [(OKAPI, OKAPI.path), (QUOKKA, QUOKKA.path), (WOMBAT, WOMBAT.old_path)] {
        // Arrange
        let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
        let [older, _] = commits(&annotated);
        annotated.compared().shell().run(ANNOTATE_VERSION, &[("path", &annotated.versions.named(path)), ("commit", &older)]);
        annotated.wait_for_the_notes(path);

        // Act
        let read = annotated.notes_for_an_agent();
        let told = annotated.compared().told_prepared();
        let copied = annotated.copies();

        // Assert
        assert_eq!(read, withheld(), "{path}");
        assert_eq!(telling_lines(&told, &lines_of(file)), Vec::<String>::new(), "{path}");
        assert_eq!(copied, (file.old_text(), None), "{path}");
    }
}

/// Covers GITLINK-041, GITLINK-045 and COMPARE-105: a link that is made after the agent opened the version leads its path outside. The next reading is
/// withheld, and the agent copies nothing.
#[test]
fn answer_request_when_a_link_closes_an_annotated_version_should_stop_telling_an_agent() {
    // Arrange
    let annotated = AnnotatedFilesShell::new().expect("the workbench opens");
    let [older, _] = commits(&annotated);
    annotate_as_an_agent(&annotated, &annotated.versions.named(TAPIR.path), &older);
    annotated.wait_for_the_notes(TAPIR.path);
    let read_before = annotated.notes_for_an_agent();
    annotated.lead_lane_outside(None).expect("the folder can be replaced");

    // Act
    let (_, by_an_agent) = annotated.copies();
    let read = annotated.notes_for_an_agent();

    // Assert
    assert_eq!(noted(&read_before, "path"), vec![json!(TAPIR.path); 6], "it is open to the agent at first: {read_before}");
    assert_eq!((read, by_an_agent), (withheld(), None));
    assert_eq!(telling_lines(&annotated.compared().told_prepared(), &lines_of(TAPIR)), Vec::<String>::new());
}
