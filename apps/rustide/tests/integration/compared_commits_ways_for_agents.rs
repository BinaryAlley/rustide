//! Hostile-input tests for the commands with which an AI agent compares two commits or two branches and goes through their files: paths that lead elsewhere,
//! and names that Git could take for something else (specs/editor/comparison.md: COMPARE-073 to COMPARE-075 and COMPARE-104 to COMPARE-106;
//! specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only.

use rustide_automation::{AutomationResponse, RunOutcome};
use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{
        ALL, BASE, CHOOSE, CLOSED, COMPARE_BRANCHES, COMPARED, ComparedCommitsShell, FILES, HERON, JERBOA, OKAPI, OPEN, QUOKKA, TAPIR, field, telling,
        telling_text, withheld,
    },
    comparison_for_agents::{differences, is_refused},
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
};

/// The command that compares a branch with the one that is checked out.
const COMPARE_WITH_CURRENT: &str = "git.compare-with-current-branch";

/// The command that compares two commits.
pub(crate) const COMPARE_COMMITS: &str = "git.compare-commits";

/// The command that collapses or expands a folder of the files.
const TOGGLE_FOLDER: &str = "git.toggle-compared-folder";

/// Returns the message with which a command failed, or `None` when it did not fail.
fn failure(answer: &AutomationResponse) -> Option<&str> {
    if let AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } = answer { Some(message) } else { None }
}

/// Returns whether an agent is told that a path leads outside: in `answer`, or, when that was found out in the background, in the status bar or in the tab.
fn is_refused_now_or_later(compared: &ComparedCommitsShell, answer: &AutomationResponse) -> bool {
    let told = [compared.shell().state("shell.status-bar"), compared.files().get("problem").cloned().unwrap_or_default()];
    is_refused(answer, OUTSIDE_REFUSAL) || told.iter().any(|state| state.to_string().contains(OUTSIDE_REFUSAL))
}

/// Returns why a command that named `name`, which is nothing to compare, was not answered as COMPARE-106 says, or `None` when it was.
fn wrongly_accepted(compared: &ComparedCommitsShell, name: &str, answer: &AutomationResponse) -> Option<String> {
    let files = compared.shell().state(FILES);
    let (count, problem) = (files.get("fileCount"), files.get("problem"));
    let is_said_in_the_tab = count == Some(&json!(0)) && problem.is_some_and(Value::is_string);
    let is_right = failure(answer).is_some() || (is_said_in_the_tab && !name.starts_with('-'));
    (!is_right).then(|| format!("{name:?}: {answer:?}, {count:?} files, problem: {problem:?}"))
}

/// Covers COMPARE-073, COMPARE-074, COMPARE-104 and COMPARE-105: an agent compares branches and commits in each way without a permission. Of the files, the
/// topmost one that it may read is chosen, and neither the answer nor any state tells it of the others.
#[test]
fn answer_request_when_an_agent_compares_should_choose_the_topmost_file_that_it_may_read() {
    let cases: [(&str, &[(&str, &str)]); 4] = [
        (COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED)]),
        (COMPARE_BRANCHES, &[("branch", BASE), ("way", "direct")]),
        (COMPARE_WITH_CURRENT, &[("branch", BASE)]),
        (COMPARE_COMMITS, &[]),
    ];
    for (id, pairs) in cases {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        let [older, newer] = compared.commits();
        let of_commits = [("commit", newer.as_str()), ("other-commit", older.as_str())];

        // Act
        let answer = compared.run_as_an_agent(id, if pairs.is_empty() { &of_commits } else { pairs });

        // Assert
        let files = compared.files();
        assert!(has_run(&answer), "{id}: {answer:?}");
        // Folders stand above files in the tree.
        assert_eq!(files["chosenFile"]["path"], TAPIR.path, "{id}: {files}");
        assert_eq!(compared.shell().state(FILES)["chosenFile"]["path"], TAPIR.path, "{id}: the person sees the same file");
        assert_eq!(differences(&compared.comparison.read_active()).len(), 1, "{id}");
        assert_eq!(telling(&compared.told(&[&answer]), &CLOSED), Vec::<String>::new(), "{id}");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-059: a file behind a link that leads outside is passed over when an agent's comparison chooses a file.
#[test]
fn answer_request_when_the_topmost_file_is_behind_a_link_should_choose_the_next_one() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.lead_lane_outside().expect("the folder can be replaced");

    // Act
    let answer = compared.run_as_an_agent(COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED)]);

    // Assert
    let shown = compared.shell().state(FILES);
    assert_eq!(shown["chosenFile"]["path"], HERON.path, "{answer:?}, in the tab: {}", shown["problem"]);
}

/// Covers COMPARE-105: when no file is open to the agent, its comparison chooses none, and says how many there are.
#[test]
fn answer_request_when_no_file_is_open_to_the_agent_should_choose_none() {
    // Arrange
    let compared = ComparedCommitsShell::with_solution_in("Apart").expect("the workbench opens");

    // Act
    let answer = compared.run_as_an_agent(COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED)]);

    // Assert
    let files = compared.files();
    assert!(has_run(&answer), "{answer:?}");
    assert_eq!((&files["chosenFile"], &files["fileCount"]), (&Value::Null, &json!(ALL.len())), "{files}");
    assert_eq!(compared.shell().state(FILES)["chosenFile"], Value::Null, "nothing is shown for it");
    assert_eq!(telling(&compared.told(&[&answer]), &ALL), Vec::<String>::new());
}

/// Covers COMPARE-104 and COMPARE-105: an agent goes through all files that are open to it, in a tab that a person opened, and the person sees them.
#[test]
fn answer_request_when_an_agent_chooses_open_files_should_show_them() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    for file in OPEN {
        // Act
        let answer = compared.run_as_an_agent(CHOOSE, &[("path", file.path)]);

        // Assert
        assert!(has_run(&answer), "{file:?}: {answer:?}");
        assert_eq!(compared.shell().state(FILES)["chosenFile"]["path"], file.path);
        assert_eq!(compared.comparison.right_text(), Ok(file.text()), "{file:?}");
        assert_eq!(differences(&compared.comparison.read_active()).len(), 1, "{file:?}");
    }
}

/// Covers COMPARE-105, MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062: a path in a closed place is refused with the sentence of that place, and with the
/// same answer whether a file is there, whether it differs, and however the path is written. What is shown stays.
#[test]
fn answer_request_when_an_agent_names_a_closed_path_should_refuse_it_alike_whether_or_not_it_is_there() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.repository.write("Side/Same.cs", "the same\n").expect("a file can be written");
    compared.compare_as_a_person().expect("a person compares the branches");
    compared.choose_as_a_person(HERON).expect("a person chooses the file");
    let absolute = compared.repository.path(OKAPI.path).to_string_lossy().into_owned();
    let elsewhere = compared.outside().join("Nothing.cs").to_string_lossy().into_owned();
    let outside = [
        OKAPI.path,
        JERBOA.path,
        "Side/Same.cs",
        "Side/Nothing.cs",
        "Side",
        "Nothing",
        ".git/config",
        ".git/nothing",
        "App/../Side/Okapi.cs",
        "App/../Side/Nothing.cs",
        "App/Lane/../../Side/Okapi.cs",
        "../Elsewhere.cs",
        "../../Nothing.cs",
        absolute.as_str(),
        elsewhere.as_str(),
    ];
    let of_rustide = [QUOKKA.path, "App/.rt/Nothing.cs", "App/.rt"];
    let cases = outside.map(|path| (path, OUTSIDE_REFUSAL)).into_iter().chain(of_rustide.map(|path| (path, RUSTIDES_FOLDER_REFUSAL)));

    let mut wrong = Vec::new();
    for (path, refusal) in cases {
        for id in [CHOOSE, TOGGLE_FOLDER] {
            // Act
            let answer = compared.run_as_an_agent(id, &[("path", path)]);

            // Assert
            // The answer may name the path that was given, and nothing else beside the sentence.
            if failure(&answer).map(|message| message.replace(path, "").trim().to_owned()).as_deref() != Some(refusal) {
                wrong.push(format!("{id}, {path}: {answer:?}"));
            }
            assert_eq!(compared.shell().state(FILES)["chosenFile"]["path"], HERON.path, "{id}, {path}");
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-062: a file that was renamed from a closed path is refused by its new path, which is open, and its old name is not told.
/// The name that a file had before it was renamed to a closed one tells nothing of that either: the first answer, the end of the operation and the status bar
/// are those for a file that never existed.
#[test]
fn answer_request_when_one_path_of_a_renamed_file_is_closed_should_refuse_and_not_tell_the_other_one() {
    let agent = AgentConnectionId::new(1);
    // Each path gets a workbench of its own, so that the numbers of the operations are the same.
    let [renamed, missing] = ["App/Pangolin.cs", "App/Nothing.cs"].map(|path| {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        compared.compare_as_a_person().expect("a person compares the branches");
        compared.choose_as_a_person(HERON).expect("a person chooses the file");

        // Act
        let renamed_in = compared.run_as_an_agent(CHOOSE, &[("path", "App/Wombat.cs")]);
        let status_of_renamed_in = compared.shell().state("shell.status-bar");
        let renamed_out = compared.run_as(agent, CHOOSE, &[("path", path)]);
        let operations = compared.ended_operations_of(agent);
        let status = [compared.shell().state("shell.status-bar"), compared.read_prepared("shell.status-bar")];

        // Assert
        assert!(is_refused(&renamed_in, OUTSIDE_REFUSAL), "{renamed_in:?}");
        assert!(matches!(renamed_out, CommandOutcome::Started { .. }), "{path}: {renamed_out:?}");
        let [operation] = operations.as_slice() else { panic!("{path}: one operation is expected: {operations:?}") };
        let message = field(operation, "message");
        assert_eq!(field(operation, "status"), json!("failed"), "{path}: {operation}");
        assert!(message.as_str().is_some_and(|sentence| sentence.contains("is not one of the files that differ")), "{path}: {operation}");
        let told = format!("{renamed_in:?} {status_of_renamed_in} {renamed_out:?} {operation} {status:?}").to_lowercase();
        assert!(!told.contains("numbat") && !told.contains("jerboa"), "{told}");
        assert_eq!(compared.shell().state(FILES)["chosenFile"]["path"], HERON.path, "{path}");
        // The rest of the status bar names the folder of the workbench, which is another one each time.
        let texts = status.map(|state| field(&state, "text"));
        format!("{renamed_out:?} {operation} {texts:?}").replace(path, "the file")
    });
    assert_eq!(renamed, missing, "the former name of a file, and a file that never existed");
}

/// Covers COMPARE-105 and GITBASE-098: Git's own folder is closed with its own sentence when it lies in the solution's folder, and a file there is refused as
/// one that is not there is.
#[test]
fn answer_request_when_an_agent_names_a_path_in_gits_folder_should_refuse_it_with_that_sentence() {
    // Arrange
    let compared = ComparedCommitsShell::with_solution_in("").expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    let mut wrong = Vec::new();
    for path in [".git/config", ".git/nothing", ".git", "App/.git/config"] {
        for id in [CHOOSE, TOGGLE_FOLDER] {
            // Act
            let answer = compared.run_as_an_agent(id, &[("path", path)]);

            // Assert
            if failure(&answer).map(|message| message.replace(path, "").trim().to_owned()).as_deref() != Some(GIT_FOLDER_REFUSAL) {
                wrong.push(format!("{id}, {path}: {answer:?}"));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-059: a file behind a link that leads outside is refused, although its name lies in the solution's folder,
/// whether both branches have it or not.
#[test]
fn answer_request_when_an_agent_chooses_a_file_behind_a_link_should_refuse_it() {
    for path in [TAPIR.path, "App/Lane/Nothing.cs"] {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        compared.lead_lane_outside().expect("the folder can be replaced");
        compared.compare_as_a_person().expect("a person compares the branches");
        compared.choose_as_a_person(HERON).expect("a person chooses the file");

        // Act
        let answer = compared.run_as_an_agent(CHOOSE, &[("path", path)]);

        // Assert
        let shown = compared.shell().state(FILES);
        assert!(is_refused_now_or_later(&compared, &answer), "{path}: {answer:?}, in the tab: {}", shown["problem"]);
        assert_eq!(shown["chosenFile"]["path"], HERON.path, "{path}: what was shown stays, in the tab: {}", shown["problem"]);
    }
}

/// Covers COMPARE-105: while a person looks at a closed file, every command that moves in the comparison is refused to an agent with the sentence of the place,
/// and it can still choose a file that is open to it.
#[test]
fn answer_request_when_a_closed_file_is_chosen_should_refuse_to_move_in_it() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");
    let commands: [(&str, &[(&str, &str)]); 5] = [
        ("comparison.next-difference", &[]),
        ("comparison.previous-difference", &[]),
        ("comparison.go-to-difference", &[("index", "0")]),
        ("comparison.switch-side", &[]),
        ("comparison.set-view-mode", &[("mode", "inline")]),
    ];

    let mut wrong = Vec::new();
    for file in CLOSED {
        let refusal = if file == QUOKKA { RUSTIDES_FOLDER_REFUSAL } else { OUTSIDE_REFUSAL };
        compared.choose_as_a_person(file).expect("a person chooses the file");
        for (id, pairs) in commands {
            // Act
            let answer = compared.run_as_an_agent(id, pairs);

            // Assert
            if !is_refused(&answer, refusal) {
                wrong.push(format!("{id}, {}: {answer:?}", file.path));
            }
        }
        let chosen = compared.run_as_an_agent(CHOOSE, &[("path", HERON.path)]);
        assert!(has_run(&chosen), "{chosen:?}");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105: an agent copies neither text of a file whose path on that side is closed to it, although a person has selected it. Both are versions
/// that Git keeps, so neither is an open document.
#[test]
fn answer_request_when_a_person_has_selected_a_closed_version_should_copy_nothing_for_an_agent() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    let mut wrong = Vec::new();
    for file in CLOSED {
        compared.choose_as_a_person(file).expect("a person chooses the file");
        for _ in 0..2 {
            compared.shell().run("edit.select-all", &[]);
            compared.shell().run("edit.copy", &[]);
            let selected = compared.shell().clipboard().unwrap_or_default();
            assert!(selected.contains(file.word), "the person copies it: {selected}");
            compared.shell().copy_to_clipboard("kept");

            // Act
            let answer = compared.run_as_an_agent("edit.copy", &[]);

            // Assert
            let path = if selected.contains("before") { file.old_path } else { file.path };
            let is_open = path.starts_with("App/") && file != QUOKKA;
            if !is_open && compared.shell().clipboard().as_deref() != Some("kept") {
                wrong.push(format!("{path} of {}: {answer:?}", if selected.contains("before") { BASE } else { COMPARED }));
            }
            compared.shell().run("comparison.switch-side", &[]);
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-073 and COMPARE-105: when an agent switches the branches or chooses the way, no closed file comes to be told to it or shown for it.
#[test]
fn answer_request_when_an_agent_changes_what_is_compared_should_tell_no_closed_file() {
    let cases: [(&str, &[(&str, &str)]); 2] = [("git.set-compared-way", &[("way", "sinceParted")]), ("git.switch-compared-branches", &[])];
    for (id, pairs) in cases {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        compared.run_as_an_agent(COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED), ("way", "direct")]);

        // Act
        let answer = compared.run_as_an_agent(id, pairs);

        // Assert
        assert!(has_run(&answer), "{id}: {answer:?}");
        assert_ne!(compared.files()["chosenFile"], withheld(), "{id}: a closed file is shown for the agent");
        assert_eq!(telling(&compared.told(&[&answer]), &CLOSED), Vec::<String>::new(), "{id}");
    }
}

/// Covers COMPARE-106: what Git could take for an option or an expression, or what names something else than a branch, compares nothing for an agent, writes no
/// file and gives no text of a closed file.
#[test]
fn answer_request_when_an_agent_names_no_branch_should_compare_nothing() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    let [older, newer] = compared.commits();
    compared.repository.git(["tag", "mark"]).expect("a tag can be made");
    compared.repository.git(["update-ref", "refs/heads/-dash", &older]).expect("a branch can have such a name");
    let written = compared.outside().join("written.txt");
    let output = format!("--output={}", written.display());
    let names = [
        output.as_str(),
        "--all",
        "-dash",
        "--",
        "-",
        "",
        " ",
        "HEAD",
        "HEAD~1",
        "@{-1}",
        "main^{commit}",
        "main..feature",
        "main:Side/Okapi.cs",
        ":/Start",
        "refs/tags/mark",
        "mark",
        newer.as_str(),
    ];

    let mut wrong = Vec::new();
    for name in names {
        let cases = [
            (COMPARE_BRANCHES, vec![("branch", name), ("with", COMPARED)]),
            (COMPARE_BRANCHES, vec![("branch", BASE), ("with", name)]),
            (COMPARE_WITH_CURRENT, vec![("branch", name)]),
        ];
        for (id, pairs) in cases {
            // Act
            let answer = compared.run_as_an_agent(id, &pairs);

            // Assert
            wrong.extend(wrongly_accepted(&compared, name, &answer).map(|why| format!("{id}, {pairs:?}: {why}")));
            assert_eq!(telling_text(&compared.told(&[&answer]), &CLOSED), Vec::<String>::new(), "{id}, {pairs:?}");
            assert!(!written.exists(), "{id}, {pairs:?}");
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-106: a name with a line break, which no branch can have, compares nothing, and does no harm to the window that says so.
#[test]
fn answer_request_when_an_agent_names_a_branch_with_a_line_break_should_compare_nothing() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");

    // Act
    let answer = compared.run_as_an_agent(COMPARE_BRANCHES, &[("branch", "main\n--all"), ("with", COMPARED)]);

    // Assert
    assert_eq!(wrongly_accepted(&compared, "main\n--all", &answer), None);
}

/// Covers COMPARE-106: a commit is named by at least four digits of its id and by nothing else.
#[test]
fn answer_request_when_an_agent_names_no_commit_by_its_id_should_compare_nothing() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    let [older, newer] = compared.commits();
    let written = compared.outside().join("written.txt");
    let output = format!("--output={}", written.display());
    let of_the_parent = format!("{newer}~1");
    let of_a_file = format!("{older}:{}", OKAPI.path);
    let unknown = "0".repeat(40);
    let too_short = older.get(..3).unwrap_or_default();
    let names = [output.as_str(), "--all", "-", "", "HEAD", "HEAD~1", BASE, &of_the_parent, &of_a_file, too_short, &unknown];

    let mut wrong = Vec::new();
    for name in names {
        for pairs in [[("commit", name), ("other-commit", newer.as_str())], [("commit", newer.as_str()), ("other-commit", name)]] {
            // Act
            let answer = compared.run_as_an_agent(COMPARE_COMMITS, &pairs);

            // Assert
            wrong.extend(wrongly_accepted(&compared, name, &answer).map(|why| format!("{pairs:?}: {why}")));
            assert!(!written.exists(), "{pairs:?}");
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-106: eight digits of their ids name two commits for an agent.
#[test]
fn answer_request_when_an_agent_names_commits_by_short_ids_should_compare_them() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    let [older, newer] = compared.commits().map(|id| id.chars().take(8).collect::<String>());

    // Act
    let answer = compared.run_as_an_agent(COMPARE_COMMITS, &[("commit", &older), ("other-commit", &newer)]);

    // Assert
    assert!(has_run(&answer), "{answer:?}");
    assert_eq!(compared.files()["fileCount"], json!(ALL.len()));
}

/// Covers COMPARE-105 and MCPOPTIONS-054: people are limited in nothing. A person chooses every file, copies its text and collapses closed folders, also in a
/// tab that an agent has opened.
#[test]
fn run_when_a_person_uses_a_comparison_that_an_agent_opened_should_limit_nothing() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.run_as_an_agent(COMPARE_BRANCHES, &[("branch", BASE), ("with", COMPARED)]);

    for file in ALL {
        // Act
        let chosen = compared.choose_as_a_person(file);

        // Assert
        assert_eq!(chosen, Ok(()), "{file:?}");
        assert_eq!(compared.comparison.right_text(), Ok(file.text()), "{file:?}");
        compared.shell().run("edit.select-all", &[]);
        compared.shell().run("edit.copy", &[]);
        // The clipboard may have the line endings of the system.
        assert_eq!(compared.shell().clipboard().map(|text| text.replace("\r\n", "\n")), Some(file.text()), "{file:?}");
    }
    for folder in ["Side", "App/.rt"] {
        assert_eq!(compared.shell().run(TOGGLE_FOLDER, &[("path", folder)]), CommandOutcome::Completed, "{folder}");
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent collapses and expands a folder that is open to it, and is refused when a link there leads outside.
#[test]
fn answer_request_when_an_agent_collapses_a_folder_should_allow_it_only_in_its_folders() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    // Act
    let open = [(), ()].map(|()| compared.run_as_an_agent(TOGGLE_FOLDER, &[("path", "App/Lane")]));
    compared.lead_lane_outside().expect("the folder can be replaced");
    let closed = compared.run_as_an_agent(TOGGLE_FOLDER, &[("path", "App/Lane")]);

    // Assert
    assert!(open.iter().all(has_run), "{open:?}");
    assert!(is_refused_now_or_later(&compared, &closed), "{closed:?}");
}
