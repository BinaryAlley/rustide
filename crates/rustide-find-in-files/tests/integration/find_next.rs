//! Integration tests for going from match to match with Find Next, Find Previous and Skip File (FINDFILES-023).

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatusMessage;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    agents::run_as_agent,
    find_shell::{
        FIND_NEXT, FIND_PREVIOUS, FindShell, SEARCH, SKIP_FILE, STOP, file_name, items, many_files, needle_in_the_last_file, operation, refusal, shop, value_at,
    },
};

/// What the commands search for in the files of [`many_files`].
const TOTAL: [(&str, &str); 2] = [("text", "Total"), ("lookIn", "entire-solution")];

/// Where `Total` is in each file of [`many_files`]: the byte offset, the line and the column.
const PLACES: [(u64, u64, u64); 3] = [(0, 1, 1), (12, 3, 1), (18, 3, 7)];

/// Returns the last Find Next, Find Previous or Skip File as the state shows it.
fn last_step(shell: &FindShell) -> Value {
    value_at(&shell.state(SEARCH), "/step").clone()
}

/// Returns what the last step found: the name of the file, the line, the column and whether the search began again. Checks that the active document shows it.
fn found(shell: &FindShell) -> (String, u64, u64, bool) {
    let step = last_step(shell);
    let document = shell.active_document();
    let number = |value: &Value, path: &str| value_at(value, path).as_u64().unwrap_or_default();
    assert_eq!(value_at(&step, "/status"), "found", "{step}");
    assert_eq!(value_at(&document, "/path"), value_at(&step, "/path"), "the file of the match is not the active document: {step}");
    assert_eq!(shell.selected_text(), "Total", "the match is not selected: {document}");
    let (line, column) = (number(&step, "/line"), number(&step, "/column"));
    let selection = Some(number(&document, "/selection/anchor").min(number(&document, "/selection/head")));
    let expected = PLACES.iter().find(|(_, place_line, place_column)| (*place_line, *place_column) == (line, column)).map(|(offset, _, _)| *offset);
    assert_eq!(selection, expected, "another match is selected than the step says: {step}");
    (file_name(&step), line, column, value_at(&step, "/hasBegunAgain") == true)
}

/// Returns the shell with the solution of [`many_files`] open, the names of its `count` files in the order in which they are searched, and the solution.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn searched_files(count: usize) -> Result<(FindShell, Vec<String>, SolutionOnDisk), String> {
    let files = many_files(count);
    let shell = FindShell::new(&files)?;
    let names = items(&shell.find("Price", &[])).iter().map(file_name).collect();
    Ok((shell, names, files))
}

/// Covers FINDFILES-023: every match is reached, also the second one of a line, file after file in the order of the results.
#[test]
fn find_next_when_repeated_should_go_through_every_match_and_begin_again() {
    // Arrange
    let (shell, names, _files) = searched_files(3).expect("the shell can be set up");
    let results = shell.results();
    let every_match: Vec<(String, u64, u64)> = names.iter().flat_map(|name| PLACES.map(|(_, line, column)| (name.clone(), line, column))).collect();

    for (number, (name, line, column)) in every_match.iter().chain(&every_match[..2]).enumerate() {
        shell.context.update(|app| StatusMessage::set(app, "untouched"));

        // Act
        let outcome = shell.run(FIND_NEXT, &TOTAL);

        // Assert
        assert!(operation(&outcome).is_some(), "step {number}: {outcome:?}");
        assert_eq!(last_step(&shell)["operation"].as_u64(), operation(&outcome), "step {number}");
        let has_begun_again = number == every_match.len();
        assert_eq!(found(&shell), (name.clone(), *line, *column, has_begun_again), "step {number}");
        let message = shell.context.read(StatusMessage::text);
        assert_eq!(message.as_ref() != "untouched", has_begun_again, "step {number}: the status bar says {message}");
    }
    assert_eq!(shell.results(), results, "going from match to match changed the list of results");
}

/// Covers FINDFILES-023: the same matches the other way round.
#[test]
fn find_previous_when_repeated_should_go_through_every_match_backward_and_begin_again_at_the_end() {
    // Arrange
    let (shell, names, _files) = searched_files(2).expect("the shell can be set up");
    let mut every_match: Vec<(String, u64, u64)> = names.iter().flat_map(|name| PLACES.map(|(_, line, column)| (name.clone(), line, column))).collect();
    every_match.reverse();
    shell.run(FIND_NEXT, &TOTAL);

    for (number, (name, line, column)) in every_match.iter().chain(&every_match[..1]).enumerate() {
        // Act
        shell.run(FIND_PREVIOUS, &TOTAL);

        // Assert
        // The first step goes back from the first match of all to the last one, and so does the last step.
        let has_begun_again = number == 0 || number == every_match.len();
        assert_eq!(found(&shell), (name.clone(), *line, *column, has_begun_again), "step {number}");
    }
}

/// Covers QUICKFIND-035: a search in rounds that finds nothing in its first step ends with the status `notFound`, as often as it is run, because no round has
/// ended. The document and the selection stay.
#[test]
fn find_next_when_a_round_finds_nothing_at_all_should_not_say_that_it_ended() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let (shell, _names, _files) = searched_files(2).expect("the shell can be set up");
        shell.run(FIND_NEXT, &TOTAL);
        let before = shell.active_document();

        for number in 0..2 {
            // Act
            run_as_agent(&shell, command, &[("text", "nowhere"), ("lookIn", "entire-solution"), ("goesInRounds", "true")]);

            // Assert
            let step = last_step(&shell);
            assert_eq!((value_at(&step, "/status"), value_at(&step, "/path")), (&json!("notFound"), &Value::Null), "{command}, step {number}");
            assert_eq!(shell.active_document(), before, "{command}, step {number}");
        }
    }
}

/// Covers FINDFILES-023: the first match of the next file, whatever the current one still has.
#[test]
fn skip_file_when_called_should_go_to_the_first_match_of_the_next_file() {
    // Arrange
    let (shell, names, _files) = searched_files(3).expect("the shell can be set up");
    shell.run(FIND_NEXT, &TOTAL);
    let expected = [(&names[1], false), (&names[2], false), (&names[0], true), (&names[1], false)];

    for (number, (name, has_begun_again)) in expected.into_iter().enumerate() {
        // Act
        shell.run(SKIP_FILE, &TOTAL);

        // Assert
        assert_eq!(found(&shell), (name.clone(), 1, 1, has_begun_again), "step {number}");
    }
}

/// Covers FINDFILES-023: the search goes on from the caret, wherever the user put it.
#[test]
fn find_next_when_a_searched_document_is_active_should_start_at_its_caret() {
    let cases = [(FIND_NEXT, 1, "6", (1, 3, 1)), (FIND_PREVIOUS, 1, "11", (1, 1, 1)), (FIND_NEXT, 1, "24", (2, 1, 1)), (FIND_PREVIOUS, 1, "0", (0, 3, 7))];

    for (command, active, caret, (file, line, column)) in cases {
        // Arrange
        let (shell, names, _files) = searched_files(3).expect("the shell can be set up");
        let results = shell.results();
        let path = items(&results)[active]["path"].as_str().unwrap_or_default().to_owned();
        shell.run("file.open-file", &[("path", &path)]);
        shell.run("editor.set-selection", &[("path", &path), ("anchor", caret)]);

        // Act
        shell.run(command, &TOTAL);

        // Assert
        assert_eq!(found(&shell), (names[file].clone(), line, column, false), "{command} from {caret}");
    }
}

/// Covers FINDFILES-023 and FINDFILES-015: matches without characters are reached one after the other as well, instead of the first one again and again.
#[test]
fn find_next_when_matches_are_empty_should_still_go_on() {
    for (command, expected) in [(FIND_NEXT, [2, 4, 5, 2]), (FIND_PREVIOUS, [5, 4, 2, 5])] {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let path = files.write("Shop/App/Cart.txt", "a\n\nb\n\n\nc\n+");
        files.add_project("App", &["Shop/App/Cart.txt"]);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&path);
        if command == FIND_PREVIOUS {
            shell.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", "9")]);
        }

        for (number, line) in expected.into_iter().enumerate() {
            // Act
            shell.run(command, &[("text", "^$"), ("useRegularExpressions", "true"), ("lookIn", "current-document")]);

            // Assert
            assert_eq!(last_step(&shell)["line"], line, "{command}, step {number}: {}", last_step(&shell));
            assert_eq!(shell.active_document()["caret"], json!({ "line": line, "character": 1 }), "{command}, step {number}");
        }
    }
}

/// Covers FINDFILES-023 and FINDFILES-011: an active document that is not searched is no start, and unsaved text is found where it is now.
#[test]
fn find_next_when_documents_are_open_should_search_their_text_in_the_editor() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let path = files.path("Shop/App/Models/Item.cs");
    shell.open(&path);
    shell.edit(&path, (0, 0), "\nfresh ");
    shell.open(&files.path("Outside/Loose.txt"));

    // Act
    shell.run(FIND_NEXT, &[("text", "fresh"), ("lookIn", "entire-solution")]);

    // Assert
    let step = last_step(&shell);
    assert_eq!((file_name(&step), &step["line"], &step["column"]), ("Item.cs".to_owned(), &json!(2), &json!(1)), "{step}");
    assert_eq!(file_name(&shell.active_document()), "Item.cs");
    assert_eq!(shell.selected_text(), "fresh");
}

/// Covers FINDFILES-023 and AGENTS.md rule 30: without a match nothing is opened, and the user is told.
#[test]
fn find_next_when_nothing_matches_should_say_so_and_open_nothing() {
    for command in [FIND_NEXT, FIND_PREVIOUS, SKIP_FILE] {
        // Arrange
        let files = shop();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.context.update(|app| StatusMessage::set(app, "untouched"));

        // Act
        shell.run(command, &[("text", "nowhere"), ("lookIn", "entire-solution")]);

        // Assert
        let step = last_step(&shell);
        assert_eq!(step["status"], "notFound", "{command}: {step}");
        assert_eq!(step["path"], Value::Null, "{command}: {step}");
        assert_eq!(shell.active_document(), Value::Null, "{command}");
        assert_ne!(shell.context.read(StatusMessage::text).as_ref(), "untouched", "{command}");
    }
}

/// Covers FINDFILES-004 and FINDFILES-017: what Find All refuses, these refuse too.
#[test]
fn find_next_when_the_search_makes_no_sense_should_refuse() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let cases = [
        ("an empty text", vec![("text", "")]),
        ("an expression that is not valid", vec![("text", "("), ("useRegularExpressions", "true")]),
        ("a place that is not there", vec![("text", "Total"), ("lookIn", "current-document")]),
    ];

    for (case, arguments) in cases {
        for command in [FIND_NEXT, FIND_PREVIOUS, SKIP_FILE] {
            // Act
            let outcome = shell.run(command, &arguments);

            // Assert
            assert!(refusal(&outcome).is_some(), "{command} with {case}: {outcome:?}");
            assert_eq!(last_step(&shell), Value::Null, "{command} with {case}");
        }
    }
}

/// Covers FINDFILES-021 and AGENTS.md rule 24: looking for the next match runs in the background too, and can be stopped before it opens anything.
#[test]
fn stop_when_find_next_runs_should_end_it_and_open_nothing() {
    // Arrange
    let files = many_files(100);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let started = shell.start(FIND_NEXT, &TOTAL);
    let before = last_step(&shell);

    // Act
    let outcome = shell.start(STOP, &[]);

    // Assert
    shell.settle();
    assert!(operation(&started).is_some(), "{started:?}");
    assert_eq!(before["status"], "running", "{before}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(last_step(&shell)["status"], "stopped");
    assert_eq!(shell.active_document(), Value::Null);
}

/// Covers FINDFILES-023 and FINDFILES-039: the match is selected where it is now, also when its document was opened, edited and perhaps saved after the step
/// began, and before the step came to its file.
#[test]
fn find_next_when_a_document_is_edited_before_its_file_is_read_should_select_the_match_where_it_is_now() {
    let cases = [("saved", [true, false], 3), ("not saved", [false, false], 3), ("saved, and edited again", [true, true], 5)];
    for (seed, (case, [is_saved, is_edited_again], expected_line)) in (0..8).flat_map(|seed| cases.map(|case| (seed, case))) {
        // Arrange
        let (files, path) = needle_in_the_last_file();
        let shell = FindShell::with_settings(None, seed).expect("the shell can be set up");
        shell.open_solution(&files);
        shell.start(FIND_NEXT, &[("text", "Needle"), ("lookIn", "entire-solution")]);

        // Act
        shell.open_meanwhile(&path);
        shell.edit(&path, (0, 0), "new\nnew\n");
        if is_saved {
            shell.save_meanwhile(&path);
        }
        if is_edited_again {
            shell.edit(&path, (0, 0), "new\nnew\n");
        }
        let meanwhile = last_step(&shell);
        shell.settle();

        // Assert
        let step = last_step(&shell);
        assert_eq!(value_at(&meanwhile, "/status"), "running", "{case}, seed {seed}: the step was too fast");
        assert_eq!((value_at(&step, "/status"), value_at(&step, "/line")), (&json!("found"), &json!(expected_line)), "{case}, seed {seed}: {step}");
        assert_eq!(shell.selected_text(), "Needle", "{case}, seed {seed}: {}", shell.active_document());
    }
}
