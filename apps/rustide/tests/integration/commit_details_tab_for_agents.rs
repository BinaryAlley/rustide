//! Hostile-input tests for what an AI agent may see and do in the tab with the details of a commit, and with the commands that choose a file and collapse a
//! folder there (specs/editor/comparison.md: COMPARE-100, COMPARE-101, COMPARE-104 and COMPARE-105; specs/git/git-repository-window.md: GITHISTORY-050 and
//! GITHISTORY-091; specs/git/shared-behavior.md: GITBASE-085 and GITBASE-098; specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062).
//! The agents may use the solution's folder only.

use rustide_automation::AutomationResponse;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use serde_json::Value;

use crate::{
    compared_commits_shell::{ALL, CLOSED, ComparedCommitsShell, DifferingFile, HERON, IBIS, JERBOA, OKAPI, OPEN, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_versions_shell::{ComparedVersionsShell, failure, line_of, lines_of, telling_lines},
    comparison_for_agents::{differences, is_refused},
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
};

/// The command that shows the details of a commit in a tab of their own.
pub(crate) const OPEN_IN_TAB: &str = "git.open-commit-details-in-new-tab";

/// The command that shows the details of a commit in the window with the history.
const SHOW_DETAILS: &str = "git.show-commit-details";

/// The command that chooses a file of the commit.
const CHOOSE: &str = "git.choose-commit-file";

/// The command that collapses or expands a folder of the files.
const TOGGLE_FOLDER: &str = "git.toggle-commit-folder";

/// The state with the files of the details in the window.
const COMMIT_FILES: &str = "git.commit-files";

/// The words that begin the changed line of every file before and after the commit.
const WORDS: [&str; 2] = ["before", "after"];

/// The rows of the tree with the files of the commit, more than it has.
const ROWS: [&str; 14] = [
    "git-commit-files-row-0",
    "git-commit-files-row-1",
    "git-commit-files-row-2",
    "git-commit-files-row-3",
    "git-commit-files-row-4",
    "git-commit-files-row-5",
    "git-commit-files-row-6",
    "git-commit-files-row-7",
    "git-commit-files-row-8",
    "git-commit-files-row-9",
    "git-commit-files-row-10",
    "git-commit-files-row-11",
    "git-commit-files-row-12",
    "git-commit-files-row-13",
];

/// Commands that move in a comparison or change how it is shown, with their arguments.
const MOVING: [(&str, &[(&str, &str)]); 5] = [
    ("comparison.next-difference", &[]),
    ("comparison.previous-difference", &[]),
    ("comparison.go-to-difference", &[("index", "0")]),
    ("comparison.switch-side", &[]),
    ("comparison.set-view-mode", &[("mode", "inline")]),
];

/// Returns the workbench with `solution_folder` as the folder of the solution, and the id of the newest commit, which changes every file of [`ALL`].
pub(crate) fn workbench(solution_folder: &str) -> Result<(ComparedVersionsShell, String), String> {
    let compared = ComparedCommitsShell::with_solution_in(solution_folder).map_err(|error| error.to_string())?;
    let [_, newest] = compared.commits();
    Ok((ComparedVersionsShell { compared }, newest.trim().to_owned()))
}

/// Shows the details of `commit` as a person, in a tab or in the window, and waits for the comparison of the topmost file.
fn show(versions: &ComparedVersionsShell, commit: &str, is_in_a_tab: bool) {
    let shell = versions.compared.shell();
    if is_in_a_tab {
        shell.run(OPEN_IN_TAB, &[("commit", commit)]);
    } else {
        shell.run("view.git-repository", &[]);
        versions.compared.wait_until("the history is read", |waiting| waiting.shell().state("git.history").to_string().contains(commit));
        shell.run(SHOW_DETAILS, &[("commit", commit)]);
    }
    versions.wait_for(QUOKKA, WORDS);
}

/// Chooses `file` as a person and waits for its comparison. Returns what the command answered.
fn choose(versions: &ComparedVersionsShell, file: DifferingFile) -> CommandOutcome {
    let outcome = versions.compared.shell().run(CHOOSE, &[("path", file.path)]);
    versions.wait_for(file, WORDS);
    outcome
}

/// Returns whether the details compare `file` for the person.
fn shows(versions: &ComparedVersionsShell, file: DifferingFile) -> bool {
    versions.seen().to_string().contains(&line_of(file, "after"))
}

/// Returns everything that was said of `answer`: itself, and what the status bar says.
pub(crate) fn said(versions: &ComparedVersionsShell, answer: &AutomationResponse) -> String {
    format!("{answer:?} {}", versions.compared.shell().state("shell.status-bar"))
}

/// Returns the lines that are closed to the agent in the versions of every file.
pub(crate) fn closed_lines() -> Vec<String> {
    [QUOKKA, JERBOA, OKAPI].into_iter().flat_map(lines_of).chain([line_of(WOMBAT, "before")]).collect()
}

/// Returns how many rows of the tree are drawn.
fn drawn_rows(versions: &mut ComparedVersionsShell) -> usize {
    let window = &mut versions.compared.comparison.shell.window;
    window.run_until_parked();
    ROWS.into_iter().filter(|row| window.debug_bounds(row).is_some()).count()
}

/// Covers COMPARE-101, COMPARE-104, COMPARE-105 and GITHISTORY-050: an agent may open the tab of a commit whose topmost file is closed to it. The person sees
/// that file, and the agent reads its comparison as withheld and no line of a closed file in any state, whoever opened the tab.
#[test]
fn answer_request_when_the_tab_begins_with_a_closed_file_should_tell_an_agent_no_text_of_it() {
    for is_an_agent in [true, false] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");

        // Act
        let pairs = [("commit", commit.as_str())];
        let answer = is_an_agent.then(|| versions.compared.comparison.run_as_an_agent(OPEN_IN_TAB, &pairs));
        if !is_an_agent {
            versions.compared.shell().run(OPEN_IN_TAB, &pairs);
        }
        versions.wait_for(QUOKKA, WORDS);
        let state = versions.read_by_an_agent();
        let told = versions.compared.told_prepared();

        // Assert
        assert!(answer.as_ref().is_none_or(has_run), "{answer:?}");
        assert_eq!(state, withheld(), "by an agent: {is_an_agent}");
        assert_eq!(telling_lines(&told, &closed_lines()), Vec::<String>::new(), "by an agent: {is_an_agent}");
    }
}

/// Covers GITHISTORY-091, COMPARE-105 and GITBASE-085: the state with the files of the details names every file to an agent as to a person, without a line of
/// any, and goes on telling the files of the window while a tab shows another commit.
#[test]
fn answer_request_when_an_agent_reads_the_files_of_the_details_should_name_them_as_to_a_person() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");
    show(&versions, &commit, false);
    let [older, _] = versions.compared.commits();
    versions.compared.shell().run(OPEN_IN_TAB, &[("commit", older.trim())]);
    versions.compared.shell().settle();

    // Act
    let read = versions.compared.read_prepared(COMMIT_FILES);

    // Assert
    assert_eq!(read, versions.compared.shell().state(COMMIT_FILES));
    assert_eq!((&read["commit"], read["fileCount"].as_u64()), (&Value::from(commit), u64::try_from(ALL.len()).ok()), "{read}");
    let told = [(COMMIT_FILES.to_owned(), read.to_string())];
    assert_eq!(telling_lines(&told, &ALL.into_iter().flat_map(lines_of).collect::<Vec<_>>()), Vec::<String>::new());
}

/// Covers COMPARE-104, COMPARE-105, GITBASE-085, GITHISTORY-050, MCPOPTIONS-054 and MCPOPTIONS-062: both commands refuse a path in a closed place with the
/// sentence of that place, whether or not the commit has it, whether or not it is on the disk and however it is written, in the window and in a tab. What is
/// shown stays.
#[test]
fn answer_request_when_an_agent_names_a_closed_path_in_a_commit_should_refuse_it_alike() {
    let mut wrong = Vec::new();
    for is_in_a_tab in [false, true] {
        // Arrange
        let (mut versions, commit) = workbench("App").expect("the workbench opens");
        versions.compared.repository.write("Side/Same.cs", "the same\n").expect("a file can be written");
        show(&versions, &commit, is_in_a_tab);
        choose(&versions, HERON);
        let rows = drawn_rows(&mut versions);
        let absolute = versions.named(OKAPI.path);
        let outside = [
            OKAPI.path,
            JERBOA.path,
            WOMBAT.old_path,
            "Side/Same.cs",
            "Side/Nothing.cs",
            "Side",
            "Nothing",
            ".git/config",
            ".git/nothing",
            "App/../Side/Okapi.cs",
            "App/../Side/Nothing.cs",
            "../Elsewhere.cs",
            absolute.as_str(),
        ];
        let of_rustide = [QUOKKA.path, "App/.rt/Nothing.cs", "App/.rt", "App/.rt/Nothing"];
        let cases = outside.map(|path| (path, OUTSIDE_REFUSAL)).into_iter().chain(of_rustide.map(|path| (path, RUSTIDES_FOLDER_REFUSAL)));
        for (path, refusal) in cases {
            for id in [CHOOSE, TOGGLE_FOLDER] {
                // Act
                let answer = versions.compared.comparison.run_as_an_agent(id, &[("path", path)]);

                // Assert
                // The answer may name the path that was given, and nothing else beside the sentence.
                if failure(&answer).map(|message| message.replace(path, "").trim().to_owned()).as_deref() != Some(refusal) {
                    wrong.push(format!("in a tab: {is_in_a_tab}, {id}, {path}: {answer:?}"));
                }
                assert!(shows(&versions, HERON), "in a tab: {is_in_a_tab}, {id}, {path}: what is shown stays");
            }
        }
        assert!(rows > 0, "in a tab: {is_in_a_tab}: the tree is drawn");
        assert_eq!(drawn_rows(&mut versions), rows, "in a tab: {is_in_a_tab}: no folder collapses");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105 and GITBASE-098: Git's own folder in the solution's folder is closed with its own sentence, whether or not something is there.
#[test]
fn answer_request_when_an_agent_names_gits_folder_in_a_commit_should_refuse_it_with_that_sentence() {
    // Arrange
    let (versions, commit) = workbench("").expect("the workbench opens");
    show(&versions, &commit, true);

    let mut wrong = Vec::new();
    for path in [".git/config", ".git/nothing", ".git", "App/.git/config"] {
        for id in [CHOOSE, TOGGLE_FOLDER] {
            // Act
            let answer = versions.compared.comparison.run_as_an_agent(id, &[("path", path)]);

            // Assert
            if failure(&answer).map(|message| message.replace(path, "").trim().to_owned()).as_deref() != Some(GIT_FOLDER_REFUSAL) {
                wrong.push(format!("{id}, {path}: {answer:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-062: a file that the commit renamed from a closed path is refused by its open path, and the closed one is not told. The
/// name that a file had before it was renamed to a closed one does not tell where it went.
#[test]
fn answer_request_when_a_file_of_a_commit_has_one_closed_path_should_not_tell_it() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");
        show(&versions, &commit, is_in_a_tab);
        choose(&versions, HERON);

        // Act
        let renamed_in = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", WOMBAT.path)]);
        let said_of_it = said(&versions, &renamed_in);
        let renamed_out = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", JERBOA.old_path)]);
        let said_of_the_other = said(&versions, &renamed_out);

        // Assert
        assert!(is_refused(&renamed_in, OUTSIDE_REFUSAL), "in a tab: {is_in_a_tab}: {renamed_in:?}");
        assert!(failure(&renamed_out).is_some(), "in a tab: {is_in_a_tab}: {renamed_out:?}");
        assert!(!said_of_it.to_lowercase().contains("numbat"), "in a tab: {is_in_a_tab}: {said_of_it}");
        assert!(!said_of_the_other.to_lowercase().contains("jerboa"), "in a tab: {is_in_a_tab}: {said_of_the_other}");
        assert!(shows(&versions, HERON), "in a tab: {is_in_a_tab}: what is shown stays");
    }
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-059: a link that is put in place after the details were opened leads a file outside. The file is refused,
/// whether or not the commit has it, the status bar says so and does not name where the link leads, and what is shown stays.
#[test]
fn answer_request_when_an_agent_chooses_a_file_of_a_commit_behind_a_link_should_refuse_it() {
    let mut wrong = Vec::new();
    for is_in_a_tab in [false, true] {
        for path in [TAPIR.path, "App/Lane/Nothing.cs"] {
            // Arrange
            let (versions, commit) = workbench("App").expect("the workbench opens");
            show(&versions, &commit, is_in_a_tab);
            choose(&versions, HERON);
            versions.compared.lead_lane_outside().expect("the folder can be replaced");

            // Act
            let answer = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", path)]);
            versions.compared.wait_until("a refusal or another file", |_| {
                failure(&answer).is_some() || said(&versions, &answer).contains(OUTSIDE_REFUSAL) || !shows(&versions, HERON)
            });
            versions.compared.shell().settle();

            // Assert
            let told = said(&versions, &answer);
            let target = versions.compared.outside().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
            if !told.contains(OUTSIDE_REFUSAL) {
                wrong.push(format!("in a tab: {is_in_a_tab}, {path}: {answer:?}"));
            }
            assert!(!target.is_empty() && !told.contains(&target), "in a tab: {is_in_a_tab}, {path}: {told}");
            assert!(shows(&versions, HERON), "in a tab: {is_in_a_tab}, {path}: what is shown stays");
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-101, COMPARE-105 and MCPOPTIONS-059: the link is put in place while the details show the file that it leads outside. From then on the agent
/// reads the comparison as withheld and no line of it anywhere, and can still choose a file that is open to it.
#[test]
fn answer_request_when_a_link_closes_the_chosen_file_of_a_commit_should_stop_telling_an_agent() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");
        show(&versions, &commit, is_in_a_tab);
        let chosen = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", TAPIR.path)]);
        versions.wait_for(TAPIR, WORDS);
        let read_before = versions.read_by_an_agent();
        versions.compared.lead_lane_outside().expect("the folder can be replaced");

        // Act
        let read = versions.read_by_an_agent();
        let told = versions.compared.told_prepared();
        let chosen_next = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", IBIS.path)]);
        versions.wait_for(IBIS, WORDS);

        // Assert
        assert!(has_run(&chosen) && has_run(&chosen_next), "in a tab: {is_in_a_tab}: {chosen:?}, {chosen_next:?}");
        assert_eq!(differences(&read_before).len(), 1, "in a tab: {is_in_a_tab}: it is open to the agent at first: {read_before}");
        assert_eq!(read, withheld(), "in a tab: {is_in_a_tab}");
        assert_eq!(telling_lines(&told, &lines_of(TAPIR)), Vec::<String>::new(), "in a tab: {is_in_a_tab}");
        assert_eq!(differences(&versions.read_by_an_agent()).len(), 1, "in a tab: {is_in_a_tab}: the next file is open to the agent");
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent collapses and expands a folder of a commit that is open to it. When a link leads it outside, it is refused,
/// whether or not the commit has the folder, and nothing collapses.
#[test]
fn answer_request_when_an_agent_collapses_a_folder_of_a_commit_should_allow_it_only_in_its_folders() {
    // Arrange
    let (mut versions, commit) = workbench("App").expect("the workbench opens");
    show(&versions, &commit, true);
    let rows = drawn_rows(&mut versions);

    // Act
    let collapsed = versions.compared.comparison.run_as_an_agent(TOGGLE_FOLDER, &[("path", "App/Lane")]);
    let rows_when_collapsed = drawn_rows(&mut versions);
    let expanded = versions.compared.comparison.run_as_an_agent(TOGGLE_FOLDER, &[("path", "App/Lane")]);
    let rows_when_expanded = drawn_rows(&mut versions);
    versions.compared.lead_lane_outside().expect("the folder can be replaced");
    let closed = ["App/Lane", "App/Lane/Nothing"].map(|path| {
        let answer = versions.compared.comparison.run_as_an_agent(TOGGLE_FOLDER, &[("path", path)]);
        said(&versions, &answer)
    });

    // Assert
    assert!(has_run(&collapsed) && has_run(&expanded), "{collapsed:?}, {expanded:?}");
    assert!(rows_when_collapsed < rows, "{rows_when_collapsed} of {rows} rows");
    assert_eq!(rows_when_expanded, rows);
    assert!(closed.iter().all(|told| told.contains(OUTSIDE_REFUSAL)), "{closed:?}");
    assert_eq!(drawn_rows(&mut versions), rows, "nothing collapses behind the link: {closed:?}");
}

/// Covers COMPARE-100, COMPARE-105 and MCPOPTIONS-054: while a person looks at a closed file in the tab, every command that moves in its comparison is refused
/// to an agent with the sentence of the place, it copies nothing that is closed at either side, and it can still choose an open file.
#[test]
fn answer_request_when_a_closed_file_is_chosen_in_the_tab_should_refuse_to_move_in_it() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");
    show(&versions, &commit, true);
    let lines = closed_lines();

    let mut wrong = Vec::new();
    for file in CLOSED {
        let refusal = if file == QUOKKA { RUSTIDES_FOLDER_REFUSAL } else { OUTSIDE_REFUSAL };
        choose(&versions, file);
        for (id, pairs) in MOVING {
            // Act
            let answer = versions.compared.comparison.run_as_an_agent(id, pairs);

            // Assert
            if !is_refused(&answer, refusal) {
                wrong.push(format!("{id}, {}: {answer:?}", file.path));
            }
        }
        assert_eq!(versions.read_by_an_agent(), withheld(), "{}", file.path);
        for (by_a_person, by_an_agent) in versions.copies_at_each_side() {
            assert!(by_a_person.contains(file.word), "{}: the person copies the text: {by_a_person:?}", file.path);
            let closed = by_an_agent.filter(|text| lines.iter().any(|line| text.contains(line)));
            wrong.extend(closed.map(|text| format!("the clipboard, {}: {text}", file.path)));
        }
        let chosen = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", HERON.path)]);
        versions.wait_for(HERON, WORDS);
        assert!(has_run(&chosen), "{}: {chosen:?}", file.path);
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-101, COMPARE-104 and GITHISTORY-050: an agent goes through the files of a commit that are open to it, in a tab that it opened itself, without
/// a permission, and reads the differences of each.
#[test]
fn answer_request_when_an_agent_chooses_open_files_of_a_commit_should_tell_it_the_differences() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");
    let opened = versions.compared.comparison.run_as_an_agent(OPEN_IN_TAB, &[("commit", &commit)]);
    versions.wait_for(QUOKKA, WORDS);
    for file in OPEN {
        // Act
        let answer = versions.compared.comparison.run_as_an_agent(CHOOSE, &[("path", file.path)]);
        versions.wait_for(file, WORDS);

        // Assert
        let state = versions.read_by_an_agent();
        assert!(has_run(&opened) && has_run(&answer), "{}: {opened:?}, {answer:?}", file.path);
        assert_eq!(differences(&state).len(), 1, "{}: {state}", file.path);
        assert!(state.to_string().contains(&line_of(file, "before")), "{}: {state}", file.path);
    }
}

/// Covers COMPARE-100, COMPARE-104 and GITHISTORY-050 for people: in a tab that an agent opened, a person chooses every file, moves in it and collapses closed
/// folders.
#[test]
fn run_when_a_person_uses_a_tab_that_an_agent_opened_should_limit_nothing() {
    // Arrange
    let (mut versions, commit) = workbench("App").expect("the workbench opens");
    versions.compared.comparison.run_as_an_agent(OPEN_IN_TAB, &[("commit", &commit)]);
    versions.wait_for(QUOKKA, WORDS);
    let rows = drawn_rows(&mut versions);

    // Act
    let outcomes = ALL.map(|file| (choose(&versions, file), versions.compared.shell().run("comparison.go-to-difference", &[("index", "0")])));
    let collapsed = ["Side", "App/.rt"].map(|folder| versions.compared.shell().run(TOGGLE_FOLDER, &[("path", folder)]));

    // Assert
    assert!(outcomes.iter().all(|outcome| *outcome == (CommandOutcome::Completed, CommandOutcome::Completed)), "{outcomes:?}");
    assert_eq!(collapsed, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(drawn_rows(&mut versions) < rows, "the folders collapse");
}
