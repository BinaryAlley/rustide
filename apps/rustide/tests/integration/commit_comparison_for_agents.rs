//! Hostile-input tests for what an AI agent may see and do in the comparisons of the files of a commit and of a stash, and when a comparison follows what is
//! staged and committed (specs/editor/comparison.md: COMPARE-051, COMPARE-072, COMPARE-101 and COMPARE-104 to COMPARE-106; specs/options/mcp-page.md:
//! MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only.

use rustide_automation::AutomationResponse;
use rustide_user_interface::OUTSIDE_REFUSAL;
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{ALL, DifferingFile, HERON, IBIS, JERBOA, OKAPI, QUOKKA, TAPIR, WOMBAT, withheld},
    compared_versions_shell::{COMPARE_IN_SECTION, COMPARE_WITH_PREVIOUS, ComparedVersionsShell, failure, line_of, lines_of, telling_lines, text_of},
    comparison_for_agents::{differences, is_refused},
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
};

/// The command that shows the details of a commit in the history.
const SHOW_DETAILS: &str = "git.show-commit-details";

/// The command that shows the files of a stash.
const SHOW_STASH: &str = "git.view-stash-changes";

/// The state with the files of the commit or stash that is shown.
const COMMIT_FILES: &str = "git.commit-files";

/// The files of which one lies in each kind of closed folder, each with what an agent is told.
const CLOSED_FILES: [(DifferingFile, &str); 2] = [(QUOKKA, RUSTIDES_FOLDER_REFUSAL), (OKAPI, OUTSIDE_REFUSAL)];

/// Opens the window with the history as a person, and waits until it has `commit`.
fn show_history(versions: &ComparedVersionsShell, commit: &str) {
    versions.compared.shell().run("view.git-repository", &[]);
    versions.compared.wait_until("the history is read", |waiting| waiting.shell().state("git.history").to_string().contains(commit));
}

/// Waits until the details show `count` files.
fn wait_for_files(versions: &ComparedVersionsShell, count: usize) {
    versions.compared.wait_until("the files of the commit are read", |waiting| {
        waiting.shell().state(COMMIT_FILES).get("fileCount").and_then(Value::as_u64) == u64::try_from(count).ok()
    });
}

/// Covers COMPARE-072, COMPARE-101 and COMPARE-104: an agent compares the files of a commit in its folders without a permission, whose commit it names by the
/// whole id or by eight digits.
#[test]
fn answer_request_when_an_agent_compares_a_file_of_a_commit_should_tell_it_the_differences() {
    // Arrange
    let versions = ComparedVersionsShell::new().expect("the workbench opens");
    let [_, newest] = versions.compared.commits().map(|id| id.trim().to_owned());
    let short: String = newest.chars().take(8).collect();
    for (file, commit) in [(HERON, &newest), (IBIS, &short)] {
        // Act
        let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(file.path), &[("commit", commit)]);

        // Assert
        assert!(has_run(&answer), "{file:?}: {answer:?}");
        versions.wait_for(file, ["before", "after"]);
        let state = versions.read_by_an_agent();
        assert_eq!(differences(&state).len(), 1, "{file:?}: {state}");
        assert!(state.to_string().contains(&line_of(file, "before")), "{file:?}: {state}");
    }
}

/// Covers COMPARE-072 and COMPARE-105: a file of a commit of which only one path is open is refused, and the closed path is told neither in the answer nor in a
/// message. When a person compares it, the agent reads no line of it and copies none, at either side.
#[test]
fn answer_request_when_a_file_was_renamed_in_the_commit_should_not_tell_the_closed_path_or_text() {
    // Arrange
    let versions = ComparedVersionsShell::new().expect("the workbench opens");
    let [_, newest] = versions.compared.commits();
    let commit = [("commit", newest.trim())];

    let mut wrong = Vec::new();
    for (file, secret) in [(WOMBAT, "numbat"), (JERBOA, "pangolin")] {
        // Act
        let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(file.path), &commit);
        let is_refused = versions.is_refused_in_the_end(&answer);
        let told = format!("{answer:?} {} {}", versions.compared.shell().state("shell.status-bar"), versions.compared.shell().state("git.repository"));
        versions.compare_as_a_person(COMPARE_WITH_PREVIOUS, file, &commit, ["before", "after"]).expect("the person compares it");
        let state = versions.read_by_an_agent();
        // Only the text at the open path of a renamed file may be told.
        let closed_lines = if file == WOMBAT { vec![line_of(file, "before")] } else { vec![line_of(file, "after")] };
        let mut found = telling_lines(&versions.compared.told_prepared(), &closed_lines);
        for (_, by_an_agent) in versions.copies_at_each_side() {
            found.extend(by_an_agent.filter(|text| closed_lines.iter().any(|line| text.contains(line))).map(|text| format!("the clipboard: {text}")));
        }

        // Assert
        assert!(is_refused, "{file:?}: {answer:?}");
        assert!(!told.to_lowercase().contains(secret), "{file:?}: {told}");
        assert_eq!(state, withheld(), "{file:?}");
        wrong.extend(found.into_iter().map(|what| format!("{}: {what}", file.path)));
        versions.close();
    }
    assert_eq!(wrong, Vec::<String>::new());

    // The name that a file had before it left the agent's folders says nothing of where it went.
    let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(JERBOA.old_path), &commit);
    versions.compared.shell().settle();
    let told = format!("{answer:?} {}", versions.compared.shell().state("shell.status-bar"));
    assert!(!told.to_lowercase().contains("jerboa"), "{told}");
}

/// Shows the details of `commit`, which changes only `file`, as an agent or as a person, and waits for their comparison.
fn show_details(versions: &ComparedVersionsShell, file: DifferingFile, commit: &str, is_an_agent: bool) -> Option<AutomationResponse> {
    show_history(versions, commit);
    let pairs = [("commit", commit)];
    let answer = is_an_agent.then(|| versions.compared.comparison.run_as_an_agent(SHOW_DETAILS, &pairs));
    if !is_an_agent {
        versions.compared.shell().run(SHOW_DETAILS, &pairs);
    }
    wait_for_files(versions, 1);
    versions.wait_for(file, ["after", "staged"]);
    answer
}

/// Covers COMPARE-072, COMPARE-101 and COMPARE-105: the details of a commit read their first file in a later step. When it is closed to an agent, the agent is
/// told no line of it, whoever opened the details, is refused every command of the comparison, and copies nothing.
#[test]
fn answer_request_when_the_details_hold_a_closed_file_should_tell_an_agent_no_text_of_it() {
    let mut wrong = Vec::new();
    for (file, refusal) in CLOSED_FILES {
        for is_an_agent in [true, false] {
            // Arrange
            let versions = ComparedVersionsShell::new().expect("the workbench opens");
            let commit = versions.commit(file, "staged").expect("the file can be committed");

            // Act
            let answer = show_details(&versions, file, &commit, is_an_agent);
            let state = versions.read_by_an_agent();
            let mut found = telling_lines(&versions.compared.told_prepared(), &lines_of(file));
            let moved = versions.compared.comparison.run_as_an_agent("comparison.next-difference", &[]);
            versions.compared.shell().copy_to_clipboard("kept");
            versions.compared.comparison.run_as_an_agent("edit.select-all", &[]);
            versions.compared.comparison.run_as_an_agent("edit.copy", &[]);

            // Assert
            if state != withheld() {
                found.push(format!("the comparison: {state}"));
            }
            if !is_refused(&moved, refusal) {
                found.push(format!("moving: {moved:?}"));
            }
            let copied = versions.compared.shell().clipboard().unwrap_or_default();
            for (by_a_person, by_an_agent) in versions.copies_at_each_side() {
                assert!(by_a_person.contains(file.word), "{}, the person copies the text: {by_a_person:?}", file.path);
                found.extend(by_an_agent.map(|text| format!("the clipboard after the person: {text}")));
            }
            found.extend(lines_of(file).into_iter().filter(|line| copied.contains(line)).map(|line| format!("the clipboard: {line}")));
            wrong.extend(found.into_iter().map(|what| format!("{}, by an agent: {is_an_agent}: {what}, {answer:?}", file.path)));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-072, COMPARE-101 and COMPARE-104: when the first file is open to the agent, it reads its comparison in the details, whoever opened them.
#[test]
fn answer_request_when_the_details_hold_an_open_file_should_tell_an_agent_the_differences() {
    for is_an_agent in [true, false] {
        // Arrange
        let versions = ComparedVersionsShell::new().expect("the workbench opens");
        let commit = versions.commit(HERON, "staged").expect("the file can be committed");

        // Act
        let answer = show_details(&versions, HERON, &commit, is_an_agent);

        // Assert
        let state = versions.read_by_an_agent();
        assert_eq!(differences(&state).len(), 1, "by an agent: {is_an_agent}: {answer:?}, {state}");
        let moved = versions.compared.comparison.run_as_an_agent("comparison.go-to-difference", &[("index", "0")]);
        assert!(has_run(&moved), "by an agent: {is_an_agent}: {moved:?}");
    }
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-059: the first file of the details lies behind a link that leads outside, which only the disk tells. The
/// agent reads no line of it.
#[test]
fn answer_request_when_the_file_in_the_details_is_behind_a_link_should_tell_an_agent_no_text_of_it() {
    for is_an_agent in [true, false] {
        // Arrange
        let versions = ComparedVersionsShell::new().expect("the workbench opens");
        let commit = versions.commit(TAPIR, "staged").expect("the file can be committed");
        versions.compared.lead_lane_outside().expect("the folder can be replaced");

        // Act
        let answer = show_details(&versions, TAPIR, &commit, is_an_agent);
        let told = versions.compared.told_prepared();

        // Assert
        assert_eq!(telling_lines(&told, &lines_of(TAPIR)), Vec::<String>::new(), "by an agent: {is_an_agent}: {answer:?}");
    }
}

/// Covers COMPARE-072 and COMPARE-105: the details of a commit with files in all folders name them to an agent, and tell it no line of a closed one. Without a
/// `commit` the command takes the one that is shown, with the same limits.
#[test]
fn answer_request_when_no_commit_is_named_should_take_the_shown_one_with_the_same_limits() {
    // Arrange
    let versions = ComparedVersionsShell::new().expect("the workbench opens");
    let [_, newest] = versions.compared.commits();
    show_history(&versions, newest.trim());
    let shown = versions.compared.comparison.run_as_an_agent(SHOW_DETAILS, &[("commit", newest.trim())]);
    wait_for_files(&versions, ALL.len());
    versions.wait_for(QUOKKA, ["before", "after"]);
    let closed_lines: Vec<String> = [QUOKKA, JERBOA, OKAPI].into_iter().flat_map(lines_of).chain([line_of(WOMBAT, "before")]).collect();

    // Act
    let told = versions.compared.told_prepared();
    let closed = CLOSED_FILES.map(|(file, _)| versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(file.path), &[]));
    let open = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(HERON.path), &[]);
    versions.wait_for(HERON, ["before", "after"]);

    // Assert
    assert!(has_run(&shown), "{shown:?}");
    assert_eq!(telling_lines(&told, &closed_lines), Vec::<String>::new());
    assert!(CLOSED_FILES.iter().zip(&closed).all(|((_, refusal), answer)| is_refused(answer, refusal)), "{closed:?}");
    assert!(has_run(&open), "{open:?}");
    assert_eq!(differences(&versions.read_by_an_agent()).len(), 1);
}

/// Covers COMPARE-072, COMPARE-105 and MCPOPTIONS-062: the files of a stash have the same limits as those of a commit, whether or not the stash has the file,
/// and also while its details are shown.
#[test]
fn answer_request_when_an_agent_compares_a_file_of_a_stash_should_stay_in_its_folders() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&[HERON, QUOKKA, OKAPI]).expect("the workbench opens");
    versions.compared.repository.git(["stash", "push", "--quiet"]).expect("the changes can be stashed");
    let stash = versions.compared.repository.git(["rev-parse", "stash@{0}"]).expect("there is a stash").trim().to_owned();
    versions.refresh();
    versions.compared.wait_until("the stash is read", |waiting| waiting.shell().state("git.stashes").to_string().contains(&stash));
    versions.compared.shell().run(SHOW_STASH, &[("stash", &stash)]);
    wait_for_files(&versions, 3);

    for pairs in [vec![("commit", stash.as_str())], Vec::new()] {
        for (path, refusal) in [(OKAPI.path, OUTSIDE_REFUSAL), ("Side/Nothing.cs", OUTSIDE_REFUSAL), (QUOKKA.path, RUSTIDES_FOLDER_REFUSAL)] {
            // Act
            let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(path), &pairs);

            // Assert
            assert!(is_refused(&answer, refusal), "{path}, {pairs:?}: {answer:?}");
        }
    }
    let closed_lines: Vec<String> = [QUOKKA, OKAPI].into_iter().flat_map(lines_of).collect();
    assert_eq!(telling_lines(&versions.compared.told_prepared(), &closed_lines), Vec::<String>::new());
    assert_eq!(versions.seen(), Value::Null);

    let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, &versions.named(HERON.path), &[("commit", &stash)]);
    assert!(has_run(&answer), "{answer:?}");
    versions.wait_for(HERON, ["after", "working"]);
    assert_eq!(differences(&versions.read_by_an_agent()).len(), 1);

    versions.compare_as_a_person(COMPARE_WITH_PREVIOUS, OKAPI, &[("commit", &stash)], ["after", "working"]).expect("the person compares it");
    assert_eq!(versions.read_by_an_agent(), withheld());
    assert_eq!(telling_lines(&versions.compared.told_prepared(), &closed_lines), Vec::<String>::new());
}

/// Covers COMPARE-106 and COMPARE-104: what Git could take for an option or an expression names no commit, and a path that is no name compares nothing. No file
/// is written.
#[test]
fn answer_request_when_an_agent_names_no_commit_by_its_id_should_compare_nothing() {
    // Arrange
    let versions = ComparedVersionsShell::new().expect("the workbench opens");
    let [_, newest] = versions.compared.commits().map(|id| id.trim().to_owned());
    let written = versions.compared.outside().join("written.txt");
    let output = format!("--output={}", written.display());
    let (parent, of_a_file, broken) = (format!("{newest}~1"), format!("{newest}:{}", OKAPI.path), format!("{newest}\n--all"));
    let unknown = "0".repeat(40);
    let too_short = newest.get(..3).unwrap_or_default();
    let commits = [output.as_str(), "--all", "-", "HEAD", "HEAD~1", "main", "feature", &parent, &of_a_file, &broken, &unknown, too_short];
    let heron = versions.named(HERON.path);
    let odd_paths = ["App/-p", "App/two\nlines.cs", "App/Heron.cs\n", "App/*", "App"].map(|path| versions.named(path));
    let of_commits = commits.into_iter().map(|commit| (heron.as_str(), commit));
    let of_paths = odd_paths.iter().map(|path| (path.as_str(), newest.as_str()));

    let mut wrong = Vec::new();
    for (path, commit) in of_commits.chain(of_paths) {
        // Act
        let answer = versions.compare_as_an_agent(COMPARE_WITH_PREVIOUS, path, &[("commit", commit)]);
        // What Git has to be asked for is said in the message bar.
        versions.compared.wait_until("the name is refused", |waiting| {
            let is_said = waiting.shell().state("git.repository").pointer("/message/text").is_some_and(|text| !text.is_null());
            failure(&answer).is_some() || is_said || !waiting.shell().state("comparison.active").is_null()
        });

        // Assert
        if !versions.seen().is_null() || written.exists() {
            wrong.push(format!("{path:?}, {commit:?}: {answer:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-051 and COMPARE-104: a comparison that an agent opened follows what is staged and committed later, and the agent reads the new versions.
#[test]
fn answer_request_when_an_open_file_is_staged_again_and_committed_should_tell_an_agent_the_new_versions() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&[HERON]).expect("the workbench opens");
    versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(HERON.path), &[("section", "staged")]);
    versions.wait_for(HERON, ["after", "staged"]);

    // Act
    versions.stage(HERON, "later").expect("the file can be staged");
    versions.refresh();
    versions.wait_for(HERON, ["after", "later"]);
    let staged_again = versions.read_by_an_agent();
    versions.compared.repository.git(["commit", "--quiet", "--message", "Later"]).expect("the file can be committed");
    versions.refresh();
    versions.compared.wait_until("both versions are the same", |waiting| waiting.shell().state("comparison.active")["differenceCount"] == json!(0));
    let committed = versions.read_by_an_agent();

    // Assert
    assert_eq!(differences(&staged_again).len(), 1, "{staged_again}");
    assert!(staged_again.to_string().contains(&line_of(HERON, "later")), "{staged_again}");
    assert_eq!(committed["differenceCount"], json!(0), "{committed}");
}

/// Covers COMPARE-051, COMPARE-105 and MCPOPTIONS-059: the folder of a file that an agent compares comes to lead outside, and the file is staged again. The
/// comparison follows for the person, and the agent is told neither version any more.
#[test]
fn answer_request_when_a_link_closes_the_file_meanwhile_should_tell_an_agent_no_new_version() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&[TAPIR]).expect("the workbench opens");
    versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(TAPIR.path), &[("section", "staged")]);
    versions.wait_for(TAPIR, ["after", "staged"]);
    let before = versions.read_by_an_agent();

    // Act
    versions.compared.lead_lane_outside().expect("the folder can be replaced");
    let repository = &versions.compared.repository;
    let blob = repository.git_in(&repository.folder(), ["hash-object", "-w", "--stdin"], text_of(TAPIR, "later").as_bytes()).expect("Git takes the text");
    repository.git(["update-index", "--cacheinfo", &format!("100644,{blob},{}", TAPIR.path)]).expect("the index can be changed");
    versions.refresh();
    versions.wait_for(TAPIR, ["after", "later"]);
    let after = versions.read_by_an_agent();
    let told = versions.compared.told_prepared();

    // Assert
    assert_eq!(differences(&before).len(), 1, "{before}");
    assert_eq!(after, withheld());
    let lines = [lines_of(TAPIR), vec![line_of(TAPIR, "later")]].concat();
    assert_eq!(telling_lines(&told, &lines), Vec::<String>::new());
}

/// Covers COMPARE-051 and COMPARE-105: an agent compares a staged file, and later its earlier version is one at a closed path, because the file was moved out
/// by a commit and is staged as moved back. The agent is told nothing of the version at the closed path.
#[test]
fn answer_request_when_the_earlier_path_becomes_a_closed_one_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&[HERON]).expect("the workbench opens");
    versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(HERON.path), &[("section", "staged")]);
    versions.wait_for(HERON, ["after", "staged"]);
    let moved_out = DifferingFile { path: "Side/Secret.cs", ..HERON };

    // Act
    let repository = &versions.compared.repository;
    repository.git(["rm", "--quiet", "--cached", "--force", HERON.path]).expect("the file can be taken out of the index");
    versions.stage(moved_out, "secret").expect("the file can be staged");
    repository.git(["commit", "--quiet", "--message", "Move out"]).expect("the move can be committed");
    repository.git(["rm", "--quiet", "--force", moved_out.path]).expect("the file can be removed");
    versions.stage(HERON, "back").expect("the file can be staged");
    versions.refresh();
    versions.compared.wait_until("the comparison follows", |waiting| waiting.shell().state("comparison.active").to_string().contains(&line_of(HERON, "back")));
    versions.compared.shell().settle();
    let state = versions.read_by_an_agent();
    let told = versions.compared.told_prepared();

    // Assert
    assert_eq!(telling_lines(&told, &[line_of(HERON, "secret")]), Vec::<String>::new());
    assert_eq!(versions.seen()["left"]["name"], json!("Secret.cs"), "the comparison follows the name");
    assert_eq!(state, withheld());
}

/// Covers COMPARE-051 and COMPARE-105: a person's comparison of a closed file follows what is staged, and no reading by an agent in between tells a line of it.
#[test]
fn answer_request_when_a_closed_file_is_staged_again_should_tell_an_agent_nothing() {
    for (file, _) in CLOSED_FILES {
        // Arrange
        let versions = ComparedVersionsShell::with_sections(&[file]).expect("the workbench opens");
        versions.compare_as_a_person(COMPARE_IN_SECTION, file, &[("section", "staged")], ["after", "staged"]).expect("the person compares it");
        versions.stage(file, "later").expect("the file can be staged");
        versions.refresh();

        // Act
        let at_once = versions.compared.told_prepared();
        versions.wait_for(file, ["after", "later"]);
        let followed = versions.compared.told_prepared();

        // Assert
        let lines = [lines_of(file), vec![line_of(file, "later")]].concat();
        assert_eq!(telling_lines(&[at_once, followed].concat(), &lines), Vec::<String>::new(), "{file:?}");
        assert_eq!(versions.read_by_an_agent(), withheld(), "{file:?}");
    }
}
