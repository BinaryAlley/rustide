//! Hostile-input tests for the optional argument `path` with which an AI agent opens the details of a commit at one of its files
//! (specs/git/git-repository-window.md: GITHISTORY-050; specs/editor/comparison.md: COMPARE-104 and COMPARE-105; specs/git/shared-behavior.md: GITBASE-085 and
//! GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-054 and MCPOPTIONS-062). The agents may use the solution's folder only.

use rustide_automation::AutomationResponse;
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};

use crate::{
    annotated_files_shell::DOCUMENTS,
    annotation_refusals_for_agents::{CLOSED_PATHS, SPELLED_FOR_WINDOWS},
    commit_details_tab_for_agents::{OPEN_IN_TAB, closed_lines, said, workbench},
    compared_commits_shell::{HERON, JERBOA, OKAPI, TAPIR, WOMBAT},
    compared_versions_shell::{ComparedVersionsShell, failure, line_of, lines_of, telling_lines},
    comparison_for_agents::differences,
    comparison_ways_for_agents::has_run,
};

/// The id of a commit that no repository has.
const UNKNOWN_COMMIT: &str = "0123456789012345678901234567890123456789";

/// Opens the details of `commit` with the file at `path` as an agent.
fn open_with(versions: &ComparedVersionsShell, commit: &str, path: &str) -> AutomationResponse {
    versions.compared.comparison.run_as_an_agent(OPEN_IN_TAB, &[("commit", commit), ("path", path)])
}

/// Covers GITHISTORY-050, COMPARE-105, GITBASE-085, GITBASE-098, MCPOPTIONS-054 and MCPOPTIONS-062: a closed path is refused with the sentence of its place
/// however it is written, whether or not the commit has the file, and also when there is no such commit. No tab opens.
#[test]
fn answer_request_when_an_agent_opens_a_commit_with_a_closed_path_should_refuse_it_alike() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");
    let absolute = versions.named(OKAPI.path);
    let for_this_system: &[(&str, &str)] = if cfg!(windows) { &SPELLED_FOR_WINDOWS } else { &[] };
    let more = [
        (JERBOA.path, OUTSIDE_REFUSAL),
        (WOMBAT.old_path, OUTSIDE_REFUSAL),
        ("../Elsewhere.cs", OUTSIDE_REFUSAL),
        ("Side/one\nApp/Heron.cs", OUTSIDE_REFUSAL),
        (absolute.as_str(), OUTSIDE_REFUSAL),
        ("App/Lane/.git", GIT_FOLDER_REFUSAL),
    ];
    // Without a path the command means the topmost file.
    let cases: Vec<(&str, &str)> = CLOSED_PATHS.iter().chain(for_this_system).chain(&more).copied().filter(|(path, _)| !path.is_empty()).collect();
    let before = versions.compared.shell().state(DOCUMENTS);

    let mut wrong = Vec::new();
    for named in [commit.as_str(), UNKNOWN_COMMIT, "HEAD", "--help"] {
        for (path, refusal) in &cases {
            // Act
            let answer = open_with(&versions, named, path);

            // Assert
            // The answer may name the path that was given, and nothing else beside the sentence.
            let sentence = failure(&answer).map(|message| message.replace(path, "").trim().to_owned());
            if sentence.as_deref() != Some(refusal) || versions.compared.shell().state(DOCUMENTS) != before {
                wrong.push(format!("{named}, {path:?}: {answer:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers GITHISTORY-050, COMPARE-105 and MCPOPTIONS-062: a file behind a link that leads outside is not shown, and the status bar says why, in the same words
/// whether or not the commit has the file, and without naming where the link leads.
#[test]
fn answer_request_when_an_agent_opens_a_commit_with_a_file_behind_a_link_should_not_show_it() {
    let mut told = Vec::new();
    for path in [TAPIR.path, "App/Lane/Nothing.cs"] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");
        versions.compared.lead_lane_outside().expect("the folder can be replaced");

        // Act
        let answer = open_with(&versions, &commit, path);
        versions.compared.wait_until("a refusal", |_| said(&versions, &answer).contains(OUTSIDE_REFUSAL));
        versions.compared.shell().settle();

        // Assert
        let target = versions.compared.outside().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        let text = said(&versions, &answer);
        assert!(!target.is_empty() && !text.contains(&target), "{path}: {text}");
        assert!(!versions.seen().to_string().contains(&line_of(TAPIR, "after")), "{path}: the file is not shown");
        assert_eq!(telling_lines(&versions.compared.told_prepared(), &lines_of(TAPIR)), Vec::<String>::new(), "{path}");
        let status = versions.compared.read_prepared("shell.status-bar")["text"].to_string();
        told.push((has_run(&answer), failure(&answer).map(|message| message.replace(path, "")), status.replace(path, "")));
    }
    assert_eq!(told[0], told[1], "whether the commit has the file is not told");
}

/// Covers GITHISTORY-050, COMPARE-105 and MCPOPTIONS-062: the commit moved a file in from a closed path and another one out to a closed path. An agent that
/// opens the commit with the open name of either is not told the other name or a closed text.
#[test]
fn answer_request_when_an_agent_opens_a_commit_with_a_renamed_file_should_not_tell_the_closed_name() {
    for (path, word) in [(WOMBAT.path, "numbat"), (JERBOA.old_path, "jerboa")] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");

        // Act
        let answer = open_with(&versions, &commit, path);
        versions.compared.wait_until("a refusal or the tab", |waiting| {
            failure(&answer).is_some() || waiting.shell().state("comparison.active").get("isComputing").is_some_and(|is_computing| is_computing == false)
        });
        versions.compared.shell().settle();

        // Assert
        let told: Vec<(String, String)> = versions.compared.told_prepared().into_iter().filter(|(id, _)| !id.starts_with("git.")).collect();
        let naming: Vec<&String> = told.iter().filter(|(_, value)| value.to_lowercase().contains(word)).map(|(id, _)| id).collect();
        assert!(!said(&versions, &answer).to_lowercase().contains(word), "{path}: {}", said(&versions, &answer));
        assert_eq!(naming, Vec::<&String>::new(), "{path}");
        assert_eq!(telling_lines(&told, &closed_lines()), Vec::<String>::new(), "{path}");
    }
}

/// Covers GITHISTORY-050, COMPARE-104 and AGENTS.md rule 61: with an open path the tab opens at that file, although the topmost one is closed, and the agent
/// reads its differences.
#[test]
fn answer_request_when_an_agent_opens_a_commit_with_an_open_file_should_tell_it_the_differences() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");

    // Act
    let answer = open_with(&versions, &commit, HERON.path);
    versions.wait_for(HERON, ["before", "after"]);

    // Assert
    let state = versions.read_by_an_agent();
    assert!(has_run(&answer), "{answer:?}");
    assert_eq!(differences(&state).len(), 1, "{state}");
}
