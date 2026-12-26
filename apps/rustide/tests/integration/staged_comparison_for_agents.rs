//! Hostile-input tests for what an AI agent may see and do in the comparisons of staged files and of files in conflict (specs/editor/comparison.md:
//! COMPARE-071, COMPARE-076, COMPARE-101, COMPARE-104 and COMPARE-105; specs/git/shared-behavior.md: GITBASE-085 and GITBASE-098;
//! specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only.

use std::{fs, io};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{DifferingFile, HERON, OKAPI, QUOKKA, TAPIR, withheld},
    compared_versions_shell::{
        COMPARE_CONFLICT, COMPARE_IN_SECTION, COMPARE_WITH_PREVIOUS, ComparedVersionsShell, SECTIONS, SIDES, failure, line_of, lines_of, telling_lines,
    },
    comparison_for_agents::{differences, is_refused},
    comparison_ways_for_agents::{RUSTIDES_FOLDER_REFUSAL, has_run},
};

/// A file that is staged, or in conflict, in a folder of each kind.
const CHANGED: [DifferingFile; 3] = [HERON, QUOKKA, OKAPI];

/// Those of [`CHANGED`] that are closed to an agent, each with what it is told.
const CLOSED_FILES: [(DifferingFile, &str); 2] = [(QUOKKA, RUSTIDES_FOLDER_REFUSAL), (OKAPI, OUTSIDE_REFUSAL)];

/// The commands that move in a comparison or change how it shows, with their arguments.
const MOVING: [(&str, &[(&str, &str)]); 5] = [
    ("comparison.next-difference", &[]),
    ("comparison.go-to-difference", &[("index", "0")]),
    ("comparison.switch-side", &[]),
    ("comparison.set-view-mode", &[("mode", "inline")]),
    ("comparison.toggle-summary", &[]),
];

/// Covers COMPARE-071, COMPARE-101 and COMPARE-104: an agent compares a file in its folders from both sections without a permission, and reads the versions
/// and the differences.
#[test]
fn answer_request_when_an_agent_compares_from_a_section_should_tell_it_the_differences() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");
    for (section, words) in SECTIONS {
        // Act
        let answer = versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(HERON.path), &[("section", section)]);

        // Assert
        assert!(has_run(&answer), "{section}: {answer:?}");
        versions.wait_for(HERON, words);
        let state = versions.read_by_an_agent();
        let told = state.to_string();
        assert_eq!(differences(&state).len(), 1, "{section}: {state}");
        assert!(words.iter().all(|word| told.contains(&line_of(HERON, word))), "{section}: {state}");
    }
}

/// Covers COMPARE-101: the state calls the staged version `staged` and the file itself `workingTree`.
#[test]
fn answer_request_when_an_agent_reads_a_comparison_of_a_section_should_call_the_versions_as_the_spec_does() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");
    versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(HERON.path), &[("section", "changes")]);
    versions.wait_for(HERON, ["staged", "working"]);

    // Act
    let state = versions.read_by_an_agent();

    // Assert
    assert_eq!((state.pointer("/left/version"), state.pointer("/right/version")), (Some(&json!("staged")), Some(&json!("workingTree"))));
}

/// Covers COMPARE-076, COMPARE-101 and COMPARE-104: an agent compares each two versions of a file in conflict in its folders without a permission.
#[test]
fn answer_request_when_an_agent_compares_a_conflict_should_tell_it_the_differences() {
    // Arrange
    let versions = ComparedVersionsShell::with_conflicts(&CHANGED).expect("the workbench opens");
    for (sides, words) in SIDES {
        // Act
        let answer = versions.compare_as_an_agent(COMPARE_CONFLICT, &versions.named(HERON.path), &[("sides", sides)]);

        // Assert
        assert!(has_run(&answer), "{sides}: {answer:?}");
        versions.wait_for(HERON, words);
        let state = versions.read_by_an_agent();
        assert_eq!(differences(&state).len(), 1, "{sides}: {state}");
        assert_eq!((state.pointer("/left/canEdit"), state.pointer("/right/canEdit")), (Some(&json!(false)), Some(&json!(false))), "{sides}: {state}");
    }
}

/// Covers COMPARE-105, GITBASE-085 and MCPOPTIONS-062: each command refuses a path in a closed place with the sentence of that place, and with the same answer
/// whether a file is there, whether it is changed, and however the path is written. Nothing is read or shown.
#[test]
fn answer_request_when_an_agent_names_a_closed_path_should_refuse_it_alike_whether_or_not_it_is_there() {
    // Arrange
    let staged = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");
    let in_conflict = ComparedVersionsShell::with_conflicts(&CHANGED).expect("the workbench opens");
    let outside = [
        OKAPI.path,
        "Side/Jerboa.cs",
        "Side/Nothing.cs",
        "Side",
        "Nothing",
        ".git/config",
        ".git/nothing",
        "App/../Side/Okapi.cs",
        "App/../Side/Nothing.cs",
        "App/Lane/../../Side/Okapi.cs",
        "../Elsewhere.cs",
        "Side/two\nlines.cs",
        "Side/-p",
    ];
    let of_rustide = [QUOKKA.path, "App/.rt/Nothing.cs", "App/.rt", "App/Lane/../.rt/Quokka.cs"];
    let of_git = ["App/.git/config", "App/.git", "App/Lane/.git/hooks/nothing"];
    let cases: Vec<(&str, &str)> = outside
        .map(|path| (path, OUTSIDE_REFUSAL))
        .into_iter()
        .chain(of_rustide.map(|path| (path, RUSTIDES_FOLDER_REFUSAL)))
        .chain(of_git.map(|path| (path, GIT_FOLDER_REFUSAL)))
        .collect();
    let sections = SECTIONS.map(|(section, _)| (COMPARE_IN_SECTION, vec![("section", section)]));
    let sides = SIDES.map(|(sides, _)| (COMPARE_CONFLICT, vec![("sides", sides)]));
    let [_, newest] = staged.compared.commits();
    let commands: Vec<(&str, Vec<(&str, &str)>)> = sections
        .into_iter()
        .chain(sides)
        .chain([(COMPARE_IN_SECTION, Vec::new()), (COMPARE_WITH_PREVIOUS, vec![("commit", newest.trim())]), (COMPARE_WITH_PREVIOUS, Vec::new())])
        .collect();

    let mut wrong = Vec::new();
    for versions in [&staged, &in_conflict] {
        for (path, refusal) in &cases {
            let named = versions.compared.repository.folder().join(path).to_string_lossy().into_owned();
            for (id, pairs) in &commands {
                // Act
                let answer = versions.compare_as_an_agent(id, &named, pairs);

                // Assert
                // The answer may name the path that was given, and nothing else beside the sentence.
                if failure(&answer).map(|message| message.replace(&named, "").trim().to_owned()).as_deref() != Some(*refusal) {
                    wrong.push(format!("{id} {pairs:?}, {path:?}: {answer:?}"));
                }
            }
        }
        assert_eq!(versions.seen(), Value::Null, "nothing is shown");
        assert!(!versions.compared.has_read(OKAPI.path) && !versions.compared.has_read(QUOKKA.path), "nothing is read");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Returns what the agent is told that compares [`TAPIR`] in `versions` with the command `id` once its folder leads outside, where the file is or is not.
///
/// # Errors
///
/// Returns why the folder or the file could not be made.
fn refused_behind_a_link(versions: &ComparedVersionsShell, id: &str, pairs: &[(&str, &str)], is_there: bool) -> io::Result<Option<String>> {
    versions.compared.lead_lane_outside()?;
    if is_there {
        fs::write(versions.compared.outside().join("Tapir.cs"), "elsewhere\n")?;
    }
    let answer = versions.compare_as_an_agent(id, &versions.named(TAPIR.path), pairs);
    let is_refused = versions.is_refused_in_the_end(&answer);
    let told = telling_lines(&versions.compared.told(&[&answer]), &lines_of(TAPIR));
    let is_wrong = !is_refused || !told.is_empty();
    Ok(is_wrong.then(|| format!("{id} {pairs:?}, there: {is_there}: {answer:?}, seen: {}, told: {told:?}", versions.seen())))
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-062: a file behind a link that leads outside is compared for an agent by none of the commands, whether it is
/// there or not, although its name lies in the solution's folder.
#[test]
fn answer_request_when_an_agent_compares_a_file_behind_a_link_should_refuse_it() {
    let mut wrong = Vec::new();
    for is_there in [true, false] {
        for (section, _) in SECTIONS {
            // Arrange
            let versions = ComparedVersionsShell::with_sections(&[TAPIR]).expect("the workbench opens");

            // Act
            wrong.extend(refused_behind_a_link(&versions, COMPARE_IN_SECTION, &[("section", section)], is_there).expect("the link and the file can be made"));
        }
        for (sides, _) in SIDES {
            let versions = ComparedVersionsShell::with_conflicts(&[TAPIR]).expect("the workbench opens");
            wrong.extend(refused_behind_a_link(&versions, COMPARE_CONFLICT, &[("sides", sides)], is_there).expect("the link and the file can be made"));
        }
        let versions = ComparedVersionsShell::new().expect("the workbench opens");
        let [_, newest] = versions.compared.commits();
        wrong.extend(
            refused_behind_a_link(&versions, COMPARE_WITH_PREVIOUS, &[("commit", newest.trim())], is_there).expect("the link and the file can be made"),
        );
    }

    // Assert
    assert_eq!(wrong, Vec::<String>::new());
}

/// Returns what an agent is told or can do that it may not in the comparison of `file`, which a person has open, where only `open_lines` are open to it.
fn wrongly_open(versions: &ComparedVersionsShell, file: DifferingFile, refusal: &str, open_lines: &[String]) -> Vec<String> {
    let closed_lines: Vec<String> = lines_of(file).into_iter().filter(|line| !open_lines.contains(line)).collect();
    let state = versions.read_by_an_agent();
    let mut wrong = telling_lines(&versions.compared.told_prepared(), &closed_lines);
    if state != withheld() {
        wrong.push(format!("the comparison: {state}"));
    }
    for (id, pairs) in MOVING {
        let answer = versions.compared.comparison.run_as_an_agent(id, pairs);
        if !is_refused(&answer, refusal) {
            wrong.push(format!("{id}: {answer:?}"));
        }
    }
    for (by_a_person, by_an_agent) in versions.copies_at_each_side() {
        assert!(by_a_person.contains(file.word), "the person copies the text: {by_a_person:?}");
        let copied = by_an_agent.unwrap_or_default();
        wrong.extend(closed_lines.iter().filter(|line| copied.contains(*line)).map(|line| format!("the clipboard: {line}")));
    }
    wrong
}

/// Covers COMPARE-071, COMPARE-101, COMPARE-105, MCPOPTIONS-054 and MCPOPTIONS-059: a person compares closed files from both sections and is limited in
/// nothing. An agent reads only that the comparison is withheld, no line of a version that Git keeps, and copies none, at either side.
#[test]
fn answer_request_when_a_person_compared_a_closed_file_from_a_section_should_tell_an_agent_nothing() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");
    let mut wrong = Vec::new();
    for (file, refusal) in CLOSED_FILES {
        for (section, words) in SECTIONS {
            versions.compare_as_a_person(COMPARE_IN_SECTION, file, &[("section", section)], words).expect("the person compares it");
            // The file itself is a document that the person has open, which is no secret unless its folder is closed.
            let open_lines = if section == "changes" && file == OKAPI { vec![line_of(file, "working")] } else { Vec::new() };

            // Act
            let found = wrongly_open(&versions, file, refusal, &open_lines);

            // Assert
            wrong.extend(found.into_iter().map(|what| format!("{section}, {}: {what}", file.path)));
            versions.close();
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-076, COMPARE-101, COMPARE-105 and MCPOPTIONS-054: a person compares the versions of closed files in conflict and is limited in nothing. An
/// agent reads only that the comparison is withheld, and copies nothing of it.
#[test]
fn answer_request_when_a_person_compared_a_closed_conflict_should_tell_an_agent_nothing() {
    // Arrange
    let versions = ComparedVersionsShell::with_conflicts(&CHANGED).expect("the workbench opens");
    let mut wrong = Vec::new();
    for (file, refusal) in CLOSED_FILES {
        for (sides, words) in SIDES {
            versions.compare_as_a_person(COMPARE_CONFLICT, file, &[("sides", sides)], words).expect("the person compares it");

            // Act
            let found = wrongly_open(&versions, file, refusal, &[]);

            // Assert
            wrong.extend(found.into_iter().map(|what| format!("{sides}, {}: {what}", file.path)));
            versions.close();
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-071 and COMPARE-105: a file that was moved into the agent's folders and is only staged has its earlier version outside. The agent is refused
/// and not told where it was, and reads nothing of the comparison that a person opens.
#[test]
fn answer_request_when_a_staged_file_was_moved_in_should_not_tell_where_it_was() {
    // Arrange
    let versions = ComparedVersionsShell::new().expect("the workbench opens");
    let moved = DifferingFile { path: "App/Moved.cs", ..OKAPI };
    versions.compared.repository.git(["mv", OKAPI.path, moved.path]).expect("the file can be moved");
    versions.stage(moved, "staged").expect("the file can be staged");
    versions.refresh();
    versions.compared.wait_until("the staged file is read", |waiting| waiting.shell().state("git.changed-files").to_string().contains(moved.path));

    // Act
    let answer = versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(moved.path), &[("section", "staged")]);
    let is_refused = versions.is_refused_in_the_end(&answer);
    let told = format!("{answer:?} {}", versions.compared.shell().state("shell.status-bar"));
    versions.compare_as_a_person(COMPARE_IN_SECTION, moved, &[("section", "staged")], ["after", "staged"]).expect("the person compares it");
    let state = versions.read_by_an_agent();
    let told_later = versions.compared.told_prepared();
    let copies = versions.copies_at_each_side();

    // Assert
    assert!(is_refused, "{answer:?}");
    assert!(!told.to_lowercase().contains("okapi"), "{told}");
    assert_eq!(state, withheld());
    assert_eq!(telling_lines(&told_later, &[line_of(moved, "after")]), Vec::<String>::new());
    let is_earlier_text_copied = copies.iter().any(|(_, by_an_agent)| by_an_agent.as_ref().is_some_and(|text| text.contains(&line_of(moved, "after"))));
    assert!(!is_earlier_text_copied, "{copies:?}");
}

/// Covers COMPARE-104, COMPARE-105 and COMPARE-106: names that Git could take for an option, line breaks and values that do not exist compare nothing and write
/// no file.
#[test]
fn answer_request_when_an_agent_names_something_else_should_compare_nothing() {
    // Arrange
    let versions = ComparedVersionsShell::with_conflicts(&CHANGED).expect("the workbench opens");
    let written = versions.compared.outside().join("written.txt");
    let output = format!("--output={}", written.display());
    let heron = versions.named(HERON.path);
    let odd_paths = ["App/-p", "App/--all", "App/two\nlines.cs", "App/Heron.cs\n", "App/:(top)Side", "App/*"].map(|path| versions.named(path));
    let odd_values = [output.as_str(), "--all", "-", "", "current\n", "CURRENT", "Side/Okapi.cs"];
    let of_paths =
        odd_paths.iter().flat_map(|path| [(COMPARE_IN_SECTION, path.as_str(), ("section", "staged")), (COMPARE_CONFLICT, path.as_str(), ("sides", "current"))]);
    let of_values = odd_values
        .into_iter()
        .flat_map(|value| [(COMPARE_IN_SECTION, heron.as_str(), ("section", value)), (COMPARE_CONFLICT, heron.as_str(), ("sides", value))]);

    let mut wrong = Vec::new();
    for (id, path, pair) in of_paths.chain(of_values) {
        // Act
        let answer = versions.compare_as_an_agent(id, path, &[pair]);

        // Assert
        if failure(&answer).is_none() || !versions.seen().is_null() || written.exists() {
            wrong.push(format!("{id}, {path:?}, {pair:?}: {answer:?}, {}", versions.seen()));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// Covers COMPARE-105 and GITBASE-085: a comparison that an agent opened is a person's as well, who reads, copies and moves in it.
#[test]
fn run_when_a_person_uses_a_comparison_that_an_agent_opened_should_limit_nothing() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");
    versions.compare_as_an_agent(COMPARE_IN_SECTION, &versions.named(HERON.path), &[("section", "staged")]);
    versions.wait_for(HERON, ["after", "staged"]);

    // Act
    let copies = versions.copies_at_each_side();
    let moved = versions.compared.shell().run("comparison.next-difference", &[]);

    // Assert
    let mut texts: Vec<&str> = copies.iter().map(|(by_a_person, _)| if by_a_person.contains("after") { "after" } else { "staged" }).collect();
    texts.sort_unstable();
    assert_eq!(texts, ["after", "staged"]);
    assert!(copies.iter().all(|(by_a_person, by_an_agent)| by_an_agent.as_ref() == Some(by_a_person)), "the agent copies its own files too: {copies:?}");
    assert_eq!(moved, CommandOutcome::Completed);
}

/// Covers COMPARE-105: the workbench of these tests notices when Git reads a file, so that nothing read is no accident.
#[test]
fn run_when_a_person_compares_a_closed_file_should_read_it() {
    // Arrange
    let versions = ComparedVersionsShell::with_sections(&CHANGED).expect("the workbench opens");

    // Act
    let compared = versions.compare_as_a_person(COMPARE_IN_SECTION, OKAPI, &[("section", "staged")], ["after", "staged"]);

    // Assert
    assert_eq!(compared, Ok(()));
    assert!(versions.compared.has_read(OKAPI.path));
}
