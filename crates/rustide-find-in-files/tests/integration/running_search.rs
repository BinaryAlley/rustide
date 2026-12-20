//! Integration tests for a search of Find in Files while it runs (FINDFILES-020 to FINDFILES-022), and for how much it keeps.

use std::{collections::BTreeSet, fs};

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_shell::{
    FIND_ALL, FIND_NEXT, FindShell, GO_TO_RESULT, REFRESH, RESULTS, SEARCH, STOP, file_name, found_files, highlights, ids, items, many_files,
    needle_in_the_last_file, operation, places, refusal, shop,
};

/// The size in bytes that an answer to an agent has to stay under (specs/shell/reading-long-state.md).
const LARGEST_ANSWER: usize = 16 * 1024 * 1024;

/// Returns the state of the results when there are none: before the first search, and once the solution was closed.
fn nothing_found() -> Value {
    json!({
        "results": [],
        "firstResult": 0,
        "resultCount": 0,
        "search": null,
        "counts": { "matchingLines": 0, "matchingFiles": 0, "searchedFiles": 0, "unreadFiles": 0 },
        "unreadFiles": [],
        "hasLeftOutResults": false,
    })
}

/// Covers FINDFILES-020 and AGENTS.md rule 24: the command returns before any file was read, so the user interface never waits for the disk.
#[test]
fn find_all_when_called_should_start_the_search_and_read_no_file_before_it_returns() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let outcome = shell.start_finding("Total", &[]);

    // Assert
    let results = shell.results();
    assert!(operation(&outcome).is_some(), "{outcome:?}");
    assert_eq!(results["search"]["status"], "running", "{results}");
    assert_eq!(results["search"]["operation"].as_u64(), operation(&outcome), "{results}");
    assert_eq!(results["counts"], json!({ "matchingLines": 0, "matchingFiles": 0, "searchedFiles": 0, "unreadFiles": 0 }), "{results}");
    fs::write(files.path("Shop/App/Cart.cs"), "Price").expect("the file can be written");
    shell.settle();
    let found = found_files(&shell.results());
    assert!(!found.is_empty() && !found.contains(&"Cart.cs".to_owned()), "the file was read while the command ran: {found:?}");
}

/// Covers FINDFILES-020: results appear while the search goes on, each where it stays, so that the list never moves under the pointer.
#[test]
fn find_all_when_there_are_many_files_should_show_results_as_they_come_in_their_final_order() {
    // Arrange
    let files = many_files(200);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.start_finding("Total", &[]);

    // Act
    let mut seen = vec![shell.run_until_something_is_found()];
    while shell.step() {
        let results = shell.results();
        if seen.last().is_some_and(|last| last["resultCount"] != results["resultCount"]) {
            seen.push(results);
        }
    }
    shell.settle();

    // Assert
    let finished = shell.results();
    assert_eq!(finished["search"]["status"], "finished", "{}", finished["search"]);
    assert_eq!(finished["counts"], json!({ "matchingLines": 400, "matchingFiles": 200, "searchedFiles": 200, "unreadFiles": 0 }));
    assert_eq!(seen[0]["search"]["status"], "running", "nothing was shown before the search ended");
    assert!(items(&seen[0]).len() < items(&finished).len(), "everything came at once");
    for results in &seen {
        let shown = items(results);
        assert_eq!(shown, &items(&finished)[..shown.len()], "results that were shown moved or changed");
        assert_eq!(results["counts"]["matchingLines"], shown.len(), "the numbers belong to other results: {}", results["counts"]);
    }
}

/// Covers FINDFILES-021: the search ends at once, and what it found stays.
#[test]
fn stop_when_a_search_runs_should_keep_what_was_found_and_say_that_it_was_stopped() {
    for seed in 0..5 {
        // Arrange
        let files = many_files(100);
        let shell = FindShell::with_settings(None, seed).expect("the shell can be set up");
        shell.open_solution(&files);
        shell.start_finding("Total", &[]);
        let found = shell.run_until_something_is_found();
        let was_enabled = shell.is_enabled(STOP);

        // Act
        let outcome = shell.start(STOP, &[]);

        // Assert
        let stopped = shell.results();
        shell.settle();
        assert_eq!(outcome, CommandOutcome::Completed, "seed {seed}");
        assert_eq!((was_enabled, shell.is_enabled(STOP)), (true, false), "seed {seed}");
        assert_eq!(stopped["search"]["status"], "stopped", "seed {seed}: {}", stopped["search"]);
        assert_eq!(stopped["results"], found["results"], "seed {seed}");
        assert_eq!(shell.results(), stopped, "seed {seed}: something came after the search was stopped");
        assert!(stopped["resultCount"].as_u64().is_some_and(|count| count > 0 && count < 200), "seed {seed}: {}", stopped["resultCount"]);
    }
}

/// Covers FINDFILES-021: Stop is enabled only during a search.
#[test]
fn stop_when_nothing_runs_should_do_nothing() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let was_enabled_before = shell.is_enabled(STOP);
    let before_the_first = shell.run(STOP, &[]);
    let finished = shell.find("Total", &[]);

    // Act
    let after_the_end = shell.run(STOP, &[]);

    // Assert
    assert!(refusal(&before_the_first).is_some(), "{before_the_first:?}");
    assert!(refusal(&after_the_end).is_some(), "{after_the_end:?}");
    assert_eq!((was_enabled_before, shell.is_enabled(STOP)), (false, false));
    assert_eq!(shell.results(), finished);
}

/// Covers FINDFILES-022, however far the first search has come, also when the text is the same.
#[test]
fn find_all_when_a_search_runs_should_end_it_and_show_only_the_new_one() {
    for (step_count, text) in [(0, "Price"), (1, "Price"), (5, "Price"), (40, "Price"), (200, "Price"), (40, "Total")] {
        // Arrange
        let files = many_files(50);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let first = shell.start_finding("Total", &[]);
        for _ in 0..step_count {
            shell.step();
        }

        // Act
        let second = shell.start_finding(text, &[]);

        // Assert
        let started = shell.results();
        assert_eq!((&started["resultCount"], &started["search"]["status"]), (&json!(0), &json!("running")), "after {step_count} steps: {started}");
        shell.settle();
        let results = shell.results();
        let expected_count = if text == "Price" { 50 } else { 100 };
        assert_ne!(operation(&first), operation(&second));
        assert_eq!(results["search"]["operation"].as_u64(), operation(&second), "after {step_count} steps: {results}");
        assert_eq!(results["search"]["status"], "finished", "after {step_count} steps: {results}");
        assert_eq!((items(&results).len(), &results["counts"]["searchedFiles"]), (expected_count, &json!(50)), "after {step_count} steps: {results}");
        assert!(items(&results).iter().all(|item| highlights(item).iter().all(|part| *part == Some(text))), "after {step_count} steps: {results}");
    }
}

/// Covers FINDFILES-041: the search ends, its results go, nothing more is found in the files, and they cannot be searched again.
#[test]
fn find_all_when_the_solution_is_closed_meanwhile_should_end_the_search_and_empty_the_results() {
    // Arrange
    let files = many_files(50);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.start_finding("Total", &[]);
    let found = shell.run_until_something_is_found();

    // Act
    shell.close_solution();

    // Assert
    shell.settle();
    let results = shell.results();
    assert_eq!(found["search"]["status"], "running", "{}", found["search"]);
    assert_eq!(results, nothing_found(), "the results of a closed solution are still there");
    assert!(!shell.is_enabled(STOP), "a search still runs");
    let again = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", "entire-solution")]);
    assert!(refusal(&again).is_some(), "{again:?}");
    let refreshed = shell.run(REFRESH, &[]);
    assert!(refusal(&refreshed).is_some(), "{refreshed:?}");
}

/// Covers FINDFILES-041: results that were complete go as well, so that nobody goes to a file of a solution that is closed.
#[test]
fn find_all_when_the_solution_is_closed_afterwards_should_empty_the_results() {
    // Arrange
    let mut files = many_files(5);
    files.add_project("Gone", &["Shop/Gone/Gone.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let found = shell.find("Total", &[]);
    shell.run(GO_TO_RESULT, &[("result", &ids(&found)[0])]);

    // Act
    shell.close_solution();

    // Assert
    shell.settle();
    assert_eq!((&found["resultCount"], &found["counts"]["unreadFiles"]), (&json!(10), &json!(1)), "{found}");
    assert_eq!(shell.results(), nothing_found());
    let outcome = shell.run(GO_TO_RESULT, &[("result", &ids(&found)[1])]);
    assert!(refusal(&outcome).is_some(), "{outcome:?}");
}

/// Covers FINDFILES-041 and FINDFILES-023: a step that looks for the next match ends with the solution too, and opens nothing of it.
#[test]
fn find_next_when_the_solution_is_closed_meanwhile_should_open_nothing() {
    // Arrange
    let files = many_files(50);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let started = shell.start(FIND_NEXT, &[("text", "Price"), ("lookIn", "entire-solution")]);

    // Act
    shell.close_solution();

    // Assert
    shell.settle();
    assert!(operation(&started).is_some(), "{started:?}");
    assert_ne!(shell.state(SEARCH)["step"]["status"], "running");
    assert_eq!(shell.active_document(), Value::Null);
}

/// Covers the edge case of files that go away: they are counted and named, with the reason, and the search goes on. One goes away after the search began.
#[test]
fn find_all_when_files_cannot_be_read_should_name_them_and_search_the_others() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let going = files.write("Shop/App/Going.txt", "Total\n");
    files.write("Shop/App/Last.txt", "Total\n");
    files.write("Shop/App/Folder.txt/inner.txt", "Total\n");
    files.add_project("App", &["Shop/App/Folder.txt", "Shop/App/Gone.txt", "Shop/App/Going.txt", "Shop/App/Last.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.start_finding("Total", &[]);

    // Act
    fs::remove_file(going).expect("the file can be removed");
    shell.settle();

    // Assert
    let results = shell.results();
    assert_eq!(results["search"]["status"], "finished", "{results}");
    assert_eq!(found_files(&results), ["Last.txt"], "{results}");
    assert_eq!(results["counts"], json!({ "matchingLines": 1, "matchingFiles": 1, "searchedFiles": 1, "unreadFiles": 3 }), "{results}");
    let unread = results["unreadFiles"].as_array().cloned().unwrap_or_default();
    assert_eq!(unread.iter().map(file_name).collect::<BTreeSet<_>>(), ["Folder.txt", "Going.txt", "Gone.txt"].map(str::to_owned).into(), "{results}");
    assert!(unread.iter().all(|file| file["reason"].as_str().is_some_and(|reason| !reason.trim().is_empty())), "{results}");
}

/// Covers FINDFILES-041 and LONGSTATE-001: every field but the list is in every answer, so the names of unread files do not grow with the solution. Their
/// number is right.
#[test]
fn find_all_when_thousands_of_files_are_gone_should_count_all_and_name_a_thousand() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let files_gone: Vec<String> = (0..5_000).map(|index| format!("Shop/App/Gone{index}.txt")).collect();
    files.add_project("App", &files_gone.iter().map(String::as_str).collect::<Vec<_>>());
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(results["counts"]["unreadFiles"], 5_000);
    assert_eq!(results["unreadFiles"].as_array().map(Vec::len), Some(1_000));
}

/// Covers FINDFILES-041, FINDFILES-031 and the edge case of many matches: the numbers count everything, the list has a limit, and the state says so (AGENTS.md
/// rule 30).
#[test]
fn find_all_when_there_are_a_million_matching_lines_should_count_all_and_list_a_hundred_thousand() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Long.txt", "Total\n".repeat(1_000_000));
    files.write("Shop/App/More.txt", "Total\n");
    files.add_project("App", &["Shop/App/Long.txt", "Shop/App/More.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[]);

    // Assert
    assert_eq!(results["counts"], json!({ "matchingLines": 1_000_001, "matchingFiles": 2, "searchedFiles": 2, "unreadFiles": 0 }));
    assert_eq!((&results["resultCount"], &results["hasLeftOutResults"]), (&json!(100_000), &json!(true)));
    let last = shell.results_part(99_999, 10);
    assert_eq!(places(&last), [("Long.txt".to_owned(), 100_000, 1)], "{last}");
}

/// Covers FINDFILES-041: as many results as are kept are all of them, and only one more is left out.
#[test]
fn find_all_when_there_are_as_many_results_as_are_kept_should_not_say_that_some_are_left_out() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/First.txt", "Total\n".repeat(60_000));
    files.add_project("App", &["Shop/App/First.txt", "Shop/App/Second.txt"]);

    for (line_count, has_left_out) in [(40_000, false), (40_001, true)] {
        files.write("Shop/App/Second.txt", "Total\n".repeat(line_count));
        let shell = FindShell::new(&files).expect("the shell can be set up");

        // Act
        let results = shell.find("Total", &[]);

        // Assert
        assert_eq!(results["resultCount"], 100_000, "{line_count} lines in the second file");
        assert_eq!(results["counts"]["matchingLines"], 60_000 + line_count, "{line_count} lines in the second file");
        assert_eq!(results["hasLeftOutResults"], has_left_out, "{line_count} lines in the second file");
    }
}

/// Covers FINDFILES-062, LONGSTATE-011 to LONGSTATE-013, LONGSTATE-020 and LONGSTATE-021.
#[test]
fn find_all_when_its_state_is_read_in_parts_should_give_every_result_once() {
    // Arrange
    let files = many_files(150);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let all = shell.find("Total", &[]);

    // Assert
    assert_eq!(items(&shell.state(RESULTS)), &items(&all)[..200], "a read without a part holds the first 200");
    for (start, count, expected) in [(0, 0, 0..0), (0, 7, 0..7), (95, 10, 95..105), (290, 50, 290..300), (300, 5, 300..300), (1_000, 5, 300..300)] {
        let part = shell.results_part(start, count);
        assert_eq!(items(&part), &items(&all)[expected], "{count} from {start}");
        assert_eq!((&part["firstResult"], &part["resultCount"]), (&json!(start), &json!(300)), "{count} from {start}");
        for field in ["search", "counts", "unreadFiles", "hasLeftOutResults"] {
            assert_eq!(part[field], all[field], "{field} of {count} from {start}");
            assert!(!part[field].is_null(), "{field} is missing");
        }
    }
    assert_eq!(all["hasLeftOutResults"], false);
}

/// Covers FINDFILES-041 and LONGSTATE-012: a thousand of the longest rows together are more than an answer can hold. Each answer can still be sent, and
/// whoever reads on from the end of the last one gets every result.
#[test]
fn find_all_when_every_line_is_long_and_full_of_matches_should_keep_every_part_small_enough_to_send() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Wide.txt", format!("{}\n", "\u{1}a\u{1f980}".repeat(5_000)).repeat(1_000));
    files.add_project("App", &["Shop/App/Wide.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("a", &[]);

    // Assert
    assert_eq!(results["resultCount"], 1_000);
    let mut lines = Vec::new();
    while lines.len() < 1_000 {
        let part = shell.results_part(lines.len(), 1_000);
        let length = part.to_string().len();
        assert!(length < LARGEST_ANSWER, "the answer from {} on has {length} bytes", lines.len());
        assert!(!items(&part).is_empty(), "the answer from {} on holds nothing", lines.len());
        lines.extend(places(&part).into_iter().map(|(_, line, _)| line));
    }
    assert_eq!(lines, (1..=1_000).collect::<Vec<u64>>());
}

/// Once the search has ended, nothing goes on: an application nobody uses does no work (AGENTS.md rule 46).
#[test]
fn find_all_when_it_has_ended_should_leave_nothing_running() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let results = shell.find("Total", &[]);

    // Act
    let has_work = shell.step();

    // Assert
    assert!(!items(&results).is_empty(), "{results}");
    assert!(!has_work, "something runs although nothing happens");
    assert!(!shell.waits_for_a_time(), "something waits for a time although nothing happens");
}

/// Covers FINDFILES-011, FINDFILES-039 and AGENTS.md rule 25: whoever types while the search runs gets places that fit the text they have then.
#[test]
fn find_all_when_a_document_is_edited_meanwhile_should_point_to_the_text_as_it_is_afterwards() {
    for step_count in [0, 1, 2, 3, 5, 8, 13, 21, 34, 55] {
        // Arrange
        let files = many_files(10);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let path = files.path("Shop/App/File004.txt");
        shell.open(&path);
        shell.start_finding("Price", &[]);
        for _ in 0..step_count {
            shell.step();
        }

        // Act
        shell.edit(&path, (0, 0), "new\nnew\n");
        shell.settle();

        // Assert
        let results = shell.results();
        let position = items(&results).iter().position(|item| file_name(item) == "File004.txt").expect("the document has a match");
        assert_eq!(places(&results)[position], ("File004.txt".to_owned(), 4, 1), "after {step_count} steps: {results}");
        shell.run(GO_TO_RESULT, &[("result", &ids(&results)[position])]);
        assert_eq!(shell.active_document()["caret"], json!({ "line": 4, "character": 1 }), "after {step_count} steps");
    }
}

/// Covers FINDFILES-062: before the first search there is nothing to show, and the state says so.
#[test]
fn find_all_when_it_was_never_run_should_leave_the_state_empty() {
    // Arrange
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");

    // Act
    let results = shell.results();

    // Assert
    assert_eq!(results, nothing_found());
}

/// Covers FINDFILES-039 and FINDFILES-011: a document that is opened, edited and perhaps saved after the search began, and before the search came to its file.
/// Whichever text the search finds there, the place is that of the text now, and once unsaved edits are gone, that of the text in the file.
#[test]
fn find_all_when_a_document_is_edited_before_its_file_is_read_should_not_move_its_places_twice() {
    let cases = [("saved", [true, false], (3, 3)), ("not saved", [false, false], (3, 1)), ("saved, and edited again", [true, true], (5, 3))];
    for (seed, (case, [is_saved, is_edited_again], expected)) in (0..8).flat_map(|seed| cases.map(|case| (seed, case))) {
        // Arrange
        let (files, path) = needle_in_the_last_file();
        let shell = FindShell::with_settings(None, seed).expect("the shell can be set up");
        shell.open_solution(&files);
        shell.start_finding("Needle", &[]);

        // Act
        shell.open_meanwhile(&path);
        shell.edit(&path, (0, 0), "new\nnew\n");
        if is_saved {
            shell.save_meanwhile(&path);
        }
        if is_edited_again {
            shell.edit(&path, (0, 0), "new\nnew\n");
        }
        let meanwhile = shell.results();
        shell.settle();

        // Assert
        let finished = shell.results();
        assert_eq!((&meanwhile["search"]["status"], &meanwhile["resultCount"]), (&json!("running"), &json!(0)), "{case}, seed {seed}: the search was too fast");
        assert_eq!(finished["search"]["status"], "finished", "{case}, seed {seed}");
        assert_eq!(places(&finished), [("Last.txt".to_owned(), expected.0, 1)], "{case}, seed {seed}: {finished}");
        shell.run("window.close-document", &[]);
        let question = shell.state("shell.question")["id"].to_string();
        shell.run("window.answer-question", &[("question", &question), ("answer", "dont-save")]);
        assert_eq!(shell.active_document(), Value::Null, "{case}, seed {seed}: the document is still open");
        assert_eq!(places(&shell.results()), [("Last.txt".to_owned(), expected.1, 1)], "{case}, seed {seed}: the edits are gone");
    }
}

/// Covers FINDFILES-021: what was found when Stop is clicked stays, also what the list had not taken over yet.
#[test]
fn stop_when_results_were_not_taken_over_yet_should_keep_them() {
    // Arrange: the list takes over results only from time to time, and here no time passes.
    let files = many_files(200);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.start_finding("Total", &[]);
    let before = shell.run_until_something_is_found();
    while shell.step() {}

    // Act
    shell.run(STOP, &[]);

    // Assert
    let after = shell.results();
    assert_eq!([&before, &after].map(|results| results["search"]["status"].clone()), [json!("running"), json!("stopped")]);
    assert!(after["resultCount"].as_u64() > before["resultCount"].as_u64(), "{} of {}", after["resultCount"], before["resultCount"]);
}
