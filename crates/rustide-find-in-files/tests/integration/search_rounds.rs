//! Integration tests for agents that go from match to match in rounds, with the argument `goesInRounds` (QUICKFIND-035, FINDFILES-023, FINDFILES-061).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    agents::run_as_agent,
    find_shell::{FIND_NEXT, FIND_PREVIOUS, FindShell, SEARCH, file_name, items, many_files, operation, value_at},
    replace_shell::REPLACE_NEXT,
};

/// What the agent searches for in the files of [`many_files`].
const TOTAL: [(&str, &str); 3] = [("text", "Total"), ("matchCase", "true"), ("lookIn", "entire-solution")];

/// The argument that makes the steps go in rounds.
const IN_ROUNDS: (&str, &str) = ("goesInRounds", "true");

/// The names of the two files, in the order in which they are searched.
const NAMES: [&str; 2] = ["File000.txt", "File001.txt"];

/// What a step did: the name of the file and the byte at which the match begins, with whether the search began again for it, or `None` when it found nothing.
type Visit = Option<(&'static str, u64, bool)>;

/// Returns the shell with the solution of [`many_files`] open, whose two files have `Total` at 0, 12 and 18, and the first file open with the bytes from
/// `anchor` to `head` selected, and the solution.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(anchor: &str, head: &str) -> Result<(FindShell, SolutionOnDisk), String> {
    let files = many_files(2);
    let shell = FindShell::new(&files)?;
    let names: Vec<String> = items(&shell.find("Price", &[])).iter().map(file_name).collect();
    if names != NAMES {
        return Err(format!("the files are searched in another order: {names:?}"));
    }
    shell.open(&files.path("Shop/App/File000.txt"));
    shell.run("editor.set-selection", &[("anchor", anchor), ("head", head)]);
    Ok((shell, files))
}

/// Returns the active document's name and where its selection begins.
fn place(shell: &FindShell) -> (String, u64) {
    let document = shell.active_document();
    let [anchor, head] = ["/selection/anchor", "/selection/head"].map(|end| value_at(&document, end).as_u64().unwrap_or(u64::MAX));
    (file_name(&document), anchor.min(head))
}

/// Runs `command` as an agent with `arguments` once for each of `visits` and compares what comes of it. A step that finds nothing has the status `ending`, and
/// leaves the document and the selection as they are.
///
/// # Panics
///
/// Panics at the first step that does something else, which makes the test fail.
fn go(shell: &FindShell, command: &'static str, arguments: &[(&str, &str)], (visits, ending): (&[Visit], &str)) {
    for (number, visit) in visits.iter().enumerate() {
        let before = shell.active_document();
        let outcome = run_as_agent(shell, command, arguments);
        let search = shell.state(SEARCH);
        let step = value_at(&search, "/step");
        assert!(operation(&outcome).is_some(), "{command}, step {number}: {outcome:?}");
        assert_eq!(value_at(step, "/operation").as_u64(), operation(&outcome), "{command}, step {number}");
        let status = value_at(step, "/status").as_str();
        if let Some((name, offset, has_begun_again)) = visit {
            assert_eq!((status, place(shell)), (Some("found"), ((*name).to_owned(), *offset)), "{command}, step {number}: {step}");
            assert_eq!(shell.selected_text(), "Total", "{command}, step {number}");
            assert_eq!((file_name(step), value_at(step, "/hasBegunAgain")), ((*name).to_owned(), &Value::Bool(*has_begun_again)), "{command}, step {number}");
        } else {
            assert_eq!((status, value_at(step, "/path")), (Some(ending), &Value::Null), "{command}, step {number}: {step}");
            assert_eq!(shell.active_document(), before, "{command}, step {number}");
        }
    }
}

/// Covers QUICKFIND-035: each match once, an open document from its caret round to its caret, then a step with the status `roundEnded` that goes nowhere, and
/// then a new round from where the agent is.
#[test]
fn find_next_when_an_agent_goes_in_rounds_should_visit_each_match_once_and_say_when_the_round_ended() {
    let [first, second] = NAMES;
    let forward = [
        [
            Some((first, 18, false)),
            Some((first, 0, true)),
            Some((first, 12, false)),
            Some((second, 0, false)),
            Some((second, 12, false)),
            Some((second, 18, false)),
            None,
        ],
        [
            Some((second, 0, true)),
            Some((second, 12, false)),
            Some((second, 18, false)),
            Some((first, 18, false)),
            Some((first, 0, true)),
            Some((first, 12, false)),
            None,
        ],
    ];
    let backward = [
        [
            Some((first, 12, false)),
            Some((first, 0, false)),
            Some((first, 18, true)),
            Some((second, 18, false)),
            Some((second, 12, false)),
            Some((second, 0, false)),
            None,
        ],
        [
            Some((second, 18, true)),
            Some((second, 12, false)),
            Some((second, 0, false)),
            Some((first, 12, false)),
            Some((first, 0, false)),
            Some((first, 18, true)),
            None,
        ],
    ];
    let arguments = [&TOTAL[..], &[IN_ROUNDS]].concat();
    for (command, rounds) in [(FIND_NEXT, forward), (FIND_PREVIOUS, backward)] {
        // Arrange
        let (shell, _files) = opened("17", "17").expect("the shell can be set up");

        // Act and assert
        for round in &rounds {
            go(&shell, command, &arguments, (round, "roundEnded"));
        }
    }
}

/// Covers FINDFILES-023 and QUICKFIND-035: without the argument, or with `false`, the search goes through all files again and again, and no round ends.
#[test]
fn find_next_when_an_agent_does_not_go_in_rounds_should_go_on_without_an_end() {
    let [first, second] = NAMES;
    let of_each_file = |name: &'static str, has_begun_again: bool| [Some((name, 0, has_begun_again)), Some((name, 12, false)), Some((name, 18, false))];
    let visits =
        [&[Some((first, 18, false))][..], &of_each_file(second, false), &of_each_file(first, true), &of_each_file(second, false), &of_each_file(first, true)];
    for more in [&[][..], &[("goesInRounds", "false")]] {
        // Arrange
        let (shell, _files) = opened("17", "17").expect("the shell can be set up");

        // Act and assert
        go(&shell, FIND_NEXT, &[&TOTAL[..], more].concat(), (&visits.concat(), "notFound"));
        go(&shell, FIND_NEXT, &[&TOTAL[..], more, &[("text", "nowhere")]].concat(), (&[None], "notFound"));
    }
}

/// Covers QUICKFIND-035: Replace Next goes in rounds for agents too. One that begins with it replaces each match once, although the new text has what is
/// searched in it, and then says that the round ended.
#[test]
fn replace_next_when_an_agent_goes_in_rounds_should_replace_each_match_once() {
    // Arrange: the second match is selected.
    let (shell, files) = opened("12", "17").expect("the shell can be set up");
    let arguments = [&TOTAL[..], &[IN_ROUNDS, ("newText", "Total and Total")]].concat();

    // Act
    let statuses = [(); 6].map(|()| {
        let outcome = run_as_agent(&shell, REPLACE_NEXT, &arguments);
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
        value_at(&shell.state(SEARCH), "/step/status").as_str().unwrap_or_default().to_owned()
    });

    // Assert
    assert_eq!(statuses, ["found", "found", "found", "found", "found", "roundEnded"]);
    for name in ["Shop/App/File000.txt", "Shop/App/File001.txt"] {
        let text = shell.text_in_editor(&files.path(name)).expect("the file is open");
        assert_eq!(text, "Total and Total\nPrice\nTotal and Total Total and Total\n", "{name}");
    }
}

/// Covers QUICKFIND-035: closing the document of the last match without saving ends the round, so the next step begins a new one, which comes to that match
/// again at its end.
#[test]
fn find_next_when_the_document_was_closed_without_saving_should_begin_a_new_round() {
    // Arrange
    let [first, _] = NAMES;
    let arguments = [TOTAL.as_slice(), &[IN_ROUNDS]].concat();
    let (shell, files) = opened("0", "0").expect("the shell can be set up");
    let path = files.path("Shop/App/File000.txt");
    go(&shell, FIND_NEXT, &arguments, (&[Some((first, 0, false))], "roundEnded"));
    shell.edit(&path, (24, 24), "new");
    let select_the_match = || shell.run("editor.set-selection", &[("anchor", "0"), ("head", "5")]);
    select_the_match();

    // Act
    shell.run("window.close-document", &[]);
    let question = shell.state("shell.question")["id"].to_string();
    shell.run("window.answer-question", &[("question", &question), ("answer", "dont-save")]);
    shell.open(&path);
    select_the_match();

    // Assert
    go(&shell, FIND_NEXT, &arguments, (&[Some((first, 12, false)), Some((first, 18, false)), Some((first, 0, true))], "roundEnded"));
}
