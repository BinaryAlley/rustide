//! Integration tests for the results of Find in Files: their order, going to them, searching again and following edits (FINDFILES-030 to FINDFILES-039).

use std::{fs, path::PathBuf};

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    file_types::DEFAULT_FILE_TYPES,
    find_shell::{
        FIND_NEXT, FindShell, GO_TO_RESULT, NEXT_RESULT, PREVIOUS_RESULT, REFRESH, file_name, found_files, ids, items, many_files, operation, places, refusal,
        shop, value_at,
    },
};

/// Returns the position of the result that is selected among `results`, or `None` when none is.
fn selected(results: &Value) -> Option<usize> {
    let all: Vec<usize> = items(results).iter().enumerate().filter(|(_, item)| item["isSelected"] == true).map(|(position, _)| position).collect();
    assert!(all.len() <= 1, "several results are selected: {all:?}");
    all.first().copied()
}

/// Returns the text from the caret of the active document on, or from the start of its selection.
fn text_at_caret(shell: &FindShell) -> String {
    let document = shell.active_document();
    let end = |name: &str| value_at(&document, name).as_u64().and_then(|offset| usize::try_from(offset).ok()).unwrap_or_default();
    value_at(&document, "/text").as_str().and_then(|text| text.get(end("/selection/anchor").min(end("/selection/head"))..)).unwrap_or_default().to_owned()
}

/// Covers FINDFILES-031: the results say what was searched for, with all options, so that the line above them can repeat it.
#[test]
fn find_all_when_it_has_ended_should_repeat_the_search_with_its_options() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let options = [("matchCase", "true"), ("matchWholeWord", "true"), ("useRegularExpressions", "true")];

    // Act
    let outcome = shell.start_finding("Tot.l", &options);

    // Assert
    shell.settle();
    let expected = json!({
        "operation": operation(&outcome),
        "status": "finished",
        "text": "Tot.l",
        "matchCase": true,
        "matchWholeWord": true,
        "useRegularExpressions": true,
        "lookIn": "entire-solution",
        "fileTypes": DEFAULT_FILE_TYPES,
        "includeMiscellaneousFiles": true,
        "includeSubfolders": true,
        "documentPart": "entire-document",
    });
    assert_eq!(shell.results()["search"], expected);
}

/// Covers FINDFILES-020 and FINDFILES-033: the results of one file follow each other by line, and the files have an order that is always the same.
#[test]
fn find_all_when_called_again_should_list_the_results_in_the_same_order() {
    // Arrange
    let files = many_files(40);
    let mut orders = Vec::new();

    for seed in 0..4 {
        let shell = FindShell::with_settings(None, seed).expect("the shell can be set up");
        shell.open_solution(&files);

        // Act
        let results = shell.find("Total", &[]);

        // Assert
        let order = places(&results);
        let mut names: Vec<&str> = order.iter().map(|(name, _, _)| name.as_str()).collect();
        names.dedup();
        assert_eq!(names.len(), 40, "seed {seed}: the results of a file are apart: {names:?}");
        assert!(order.windows(2).all(|pair| pair[0].0 != pair[1].0 || pair[0].1 < pair[1].1), "seed {seed}: {order:?}");
        orders.push(order);
    }
    assert!(orders.windows(2).all(|pair| pair[0] == pair[1]), "the order depends on what was read first");
}

/// Covers FINDFILES-041: the files come in the order of their paths, wherever the search looks and in whatever order the projects and the user have them.
#[test]
fn find_all_when_files_are_listed_in_another_order_should_sort_them_by_path() {
    // Arrange
    let in_order = ["Outside/z.txt", "Shop/App/a.txt", "Shop/App/b.txt", "Shop/App/models/a.txt", "Shop/Library/a.txt", "Shop/Library/c.txt"];
    let mut files = SolutionOnDisk::new();
    for file in in_order {
        files.write(file, "Total\n");
    }
    files.add_project("Library", &["Shop/Library/c.txt", "Shop/Library/a.txt"]);
    files.add_project("App", &["Shop/App/models/a.txt", "Shop/App/b.txt", "Outside/z.txt", "Shop/App/a.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    for index in [4, 0, 5, 3, 2, 1] {
        shell.open(&files.path(in_order[index]));
    }
    let cases =
        [("entire-solution", &in_order[..]), ("current-project", &in_order[..4]), ("current-directory", &in_order[1..4]), ("all-open-documents", &in_order)];

    for (look_in, expected) in cases {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in)]);

        // Assert
        let found: Vec<&str> = items(&results).iter().filter_map(|item| item["path"].as_str()).collect();
        let paths: Vec<String> = expected.iter().map(|file| files.path(file).display().to_string()).collect();
        assert_eq!(found, paths, "{look_in}");
    }
}

/// Covers FINDFILES-034: going to a result opens its file with the caret at the first match, or uses the document that is open, and selects the result.
#[test]
fn go_to_result_when_called_should_show_the_file_with_the_caret_at_the_match() {
    // Arrange
    let files = shop();
    let path = files.write("Shop/App/Cart.cs", "first\n\u{e9}\u{1d11e} Total Total\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let results = shell.find("Total", &[]);
    let position = items(&results).iter().position(|item| file_name(item) == "Cart.cs").expect("the file has a match");
    let others = (0..items(&results).len()).filter(|other| *other != position).take(1);

    for (step, target) in [position].into_iter().chain(others).chain([position]).enumerate() {
        // Act
        let outcome = shell.run(GO_TO_RESULT, &[("result", &ids(&results)[target])]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "step {step}");
        let document = shell.active_document();
        assert_eq!(document["path"], items(&results)[target]["path"], "step {step}");
        if target == position {
            assert_eq!(document["path"], json!(path.display().to_string()), "step {step}");
            assert_eq!(document["caret"], json!({ "line": 2, "character": 4 }), "step {step}: {document}");
        }
        assert_eq!(selected(&shell.results()), Some(target), "step {step}");
    }
}

/// Covers FINDFILES-034 as ERRORLIST-026 does: going to a result is a jump, so Navigate Backward leads back.
#[test]
fn go_to_result_when_called_should_record_where_the_user_was() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Outside/Loose.txt"));
    let results = shell.find("Total", &[]);

    // Act
    shell.run(GO_TO_RESULT, &[("result", &ids(&results)[0])]);

    // Assert
    assert_eq!(shell.active_document()["path"], items(&results)[0]["path"]);
    shell.run("view.navigate-backward", &[]);
    assert_eq!(file_name(&shell.active_document()), "Loose.txt");
}

/// Covers FINDFILES-034 and FINDFILES-061: an id that names no result, also that of an earlier search, goes nowhere.
#[test]
fn go_to_result_when_the_id_names_no_result_should_refuse_and_open_nothing() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let earlier = ids(&shell.find("Total", &[]));
    let current = shell.find("Total", &[]);
    let wrong = [earlier[0].as_str(), "", "-1", "first", "99999999999999999999999"];

    for id in wrong {
        // Act
        let outcome = shell.run(GO_TO_RESULT, &[("result", id)]);

        // Assert
        assert!(refusal(&outcome).is_some(), "{id}: {outcome:?}");
        assert_eq!(shell.active_document(), Value::Null, "{id}");
        assert_eq!(shell.results(), current, "{id}");
    }
    assert_eq!(current["resultCount"], earlier.len());
}

/// Covers FINDFILES-035: Next and Previous go through all results, opening each, and begin again at the other end.
#[test]
fn next_result_when_the_last_one_is_reached_should_begin_again_at_the_other_end() {
    for (command, expected) in [(NEXT_RESULT, [0, 1, 2, 3, 0]), (PREVIOUS_RESULT, [3, 2, 1, 0, 3])] {
        // Arrange
        let files = many_files(2);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let results = shell.find("Total", &[]);

        for (step, position) in expected.into_iter().enumerate() {
            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{command}, step {step}");
            assert_eq!(selected(&shell.results()), Some(position), "{command}, step {step}");
            let (item, document) = (&items(&results)[position], shell.active_document());
            assert_eq!(document["path"], item["path"], "{command}, step {step}");
            assert_eq!(document["caret"], json!({ "line": item["line"], "character": item["column"] }), "{command}, step {step}");
        }
    }
}

/// Covers FINDFILES-035: the next result is counted from the one the user chose, and without results there is none.
#[test]
fn next_result_when_one_was_chosen_should_go_on_from_there() {
    // Arrange
    let files = many_files(2);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let without_results = [shell.run(NEXT_RESULT, &[]), shell.run(PREVIOUS_RESULT, &[])];
    let results = shell.find("Total", &[]);
    shell.run(GO_TO_RESULT, &[("result", &ids(&results)[2])]);

    // Act
    shell.run(NEXT_RESULT, &[]);

    // Assert
    assert_eq!(selected(&shell.results()), Some(3));
    assert!(without_results.iter().all(|outcome| refusal(outcome).is_some()), "{without_results:?}");
}

/// Covers FINDFILES-038: the search of the results runs again, whatever was searched for since with Find Next, and finds what the files hold now.
#[test]
fn refresh_when_files_have_changed_should_run_the_same_search_again() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let first = shell.find("Total", &[("matchCase", "true")]);
    files.write("Shop/App/Cart.cs", "total\n");
    files.write("Shop/Library/Price.cs", "\nTotal\nTotal\n");
    shell.run(FIND_NEXT, &[("text", "here"), ("matchCase", "false"), ("lookIn", "current-document")]);
    shell.run(FIND_NEXT, &[("text", "one"), ("matchCase", "false"), ("lookIn", "entire-solution")]);

    // Act
    let outcome = shell.run(REFRESH, &[]);

    // Assert
    let results = shell.results();
    assert!(operation(&outcome).is_some(), "{outcome:?}");
    assert_ne!(operation(&outcome), first["search"]["operation"].as_u64());
    for field in ["text", "matchCase", "lookIn", "status"] {
        assert_eq!(results["search"][field], first["search"][field], "{field}");
    }
    assert_eq!(found_files(&first), ["Cart.cs", "Item.cs", "Open.txt", "Price.cs", "Shared.cs", "readme.md"]);
    assert_eq!(found_files(&results), ["Item.cs", "Open.txt", "Price.cs", "Price.cs", "Shared.cs", "readme.md"], "{results}");
}

/// Covers FINDFILES-041: the document of the search is searched again, as it is now, whichever is active by then and whether it is still open.
#[test]
fn refresh_when_another_document_is_active_should_search_the_same_document_again() {
    // Arrange
    let files = shop();
    let searched = files.path("Shop/App/Cart.cs");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&searched);
    shell.find("Total", &[("lookIn", "current-document")]);
    shell.edit(&searched, (0, 0), "Total\n");
    shell.open(&files.path("Shop/Library/Price.cs"));

    // Act
    shell.run(REFRESH, &[]);
    let while_open = shell.results();
    shell.run("window.activate-document", &[("path", &searched.to_string_lossy())]);
    shell.run("window.close-document", &[]);
    let question = shell.state("shell.question")["id"].to_string();
    shell.run("window.answer-question", &[("question", &question), ("answer", "dont-save")]);
    shell.run(REFRESH, &[]);
    let once_closed = shell.results();

    // Assert
    assert_eq!(found_files(&while_open), ["Cart.cs", "Cart.cs"], "{while_open}");
    assert_eq!(found_files(&once_closed), ["Cart.cs"], "{once_closed}");
    assert_eq!(once_closed["search"]["lookIn"], "current-document");
    assert_eq!(file_name(&shell.active_document()), "Price.cs");
}

/// Covers FINDFILES-038: without a search there is nothing to run again.
#[test]
fn refresh_when_nothing_was_searched_should_refuse() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let outcome = shell.run(REFRESH, &[]);

    // Assert
    assert!(refusal(&outcome).is_some(), "{outcome:?}");
    assert_eq!(shell.results()["search"], Value::Null);
}

/// Covers FINDFILES-039: rows keep pointing at their line, and the list is not searched again by itself.
#[test]
fn find_all_when_a_document_is_edited_afterwards_should_keep_its_results_at_their_lines() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.txt", "Total 1\nother\nTotal 2\nlast Total\n");
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let before = shell.find("Total", &[]);
    shell.open(&path);
    let edits = [
        ("lines before the second result", (8, 8), "Total new\nnew\n", vec![(1, 1), (5, 1), (6, 6)]),
        ("text before the last result in its line", (36, 36), "very ", vec![(1, 1), (5, 1), (6, 11)]),
        ("the first line goes", (0, 8), "", vec![(1, 1), (4, 1), (5, 11)]),
    ];

    for (case, range, text, expected) in edits {
        // Act
        shell.edit(&path, range, text);

        // Assert
        // At once, before the list has caught up.
        shell.start(GO_TO_RESULT, &[("result", &ids(&before)[2])]);
        assert_eq!(shell.active_document()["caret"], json!({ "line": expected[2].0, "character": expected[2].1 }), "{case}");
        shell.settle();
        let results = shell.results();
        let positions: Vec<(u64, u64)> = places(&results).into_iter().map(|(_, line, column)| (line, column)).collect();
        assert_eq!(positions, expected, "{case}: {results}");
        assert_eq!(ids(&results), ids(&before), "{case}: the list was searched again");
        assert_eq!(results["counts"], before["counts"], "{case}");
        let texts = |state: &Value| items(state).iter().map(|item| item["text"].clone()).collect::<Vec<_>>();
        assert_eq!(texts(&results), texts(&before), "{case}");
    }
}

/// Covers FINDFILES-039 and FINDFILES-041: columns count UTF-16 units also after an edit, as a new search counts them.
#[test]
fn find_all_when_a_line_with_letters_beyond_ascii_is_edited_should_keep_the_columns_in_utf16_units() {
    // Each edit replaces a range of bytes of the text.
    let text = "first\nä漢🦀 Total\n";
    let cases = [
        ("a letter of two bytes before the match", (6, 6), "ö", (2, 7)),
        ("plain letters between the others and the match", (15, 15), "ab", (2, 8)),
        ("a letter of two units deleted", (11, 15), "", (2, 4)),
        ("the line split before the match", (15, 15), "\n", (3, 2)),
        ("the line joined to the one above", (5, 6), "", (1, 11)),
        ("letters behind the match", (21, 21), "漢漢", (2, 6)),
    ];

    for (case, range, inserted, expected) in cases {
        // Arrange
        let mut files = SolutionOnDisk::new();
        let path = files.write("Shop/App/Cart.txt", text);
        files.add_project("App", &["Shop/App/Cart.txt"]);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let before = shell.find("Total", &[]);
        shell.open(&path);

        // Act
        shell.edit(&path, range, inserted);
        shell.settle();

        // Assert
        let place = |results: &Value| places(results).into_iter().map(|(_, line, column)| (line, column)).collect::<Vec<_>>();
        assert_eq!(place(&before), [(2, 6)], "{case}");
        assert_eq!(place(&shell.results()), [expected], "{case}");
        shell.run(GO_TO_RESULT, &[("result", &ids(&before)[0])]);
        assert!(text_at_caret(&shell).starts_with("Total"), "{case}: {}", shell.active_document());
        assert_eq!(place(&shell.find("Total", &[])), [expected], "{case}: a new search finds it elsewhere");
    }
}

/// Covers FINDFILES-039 as ERRORLIST-033 does: edits that were thrown away move nothing, and those that were saved stay.
#[test]
fn find_all_when_an_edited_document_is_closed_should_point_to_the_text_in_the_file() {
    for (answer, expected_line) in [("dont-save", 1), ("save", 3)] {
        // Arrange
        let files = shop();
        let path = files.path("Shop/App/Cart.cs");
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let results = shell.find("Total", &[]);
        let position = items(&results).iter().position(|item| file_name(item) == "Cart.cs").expect("the file has a match");
        shell.open(&path);
        shell.edit(&path, (0, 0), "new\nnew\n");
        shell.settle();
        let while_open = places(&shell.results())[position].1;

        // Act
        shell.run("window.close-document", &[]);
        let question = shell.state("shell.question")["id"].to_string();
        shell.run("window.answer-question", &[("question", &question), ("answer", answer)]);

        // Assert
        assert_eq!(while_open, 3, "{answer}");
        assert_eq!(places(&shell.results())[position].1, expected_line, "{answer}");
        shell.run(GO_TO_RESULT, &[("result", &ids(&results)[position])]);
        assert_eq!(shell.active_document()["caret"]["line"], expected_line, "{answer}");
        let is_saved = fs::read_to_string(&path).is_ok_and(|text| text.starts_with("new"));
        assert_eq!(is_saved, answer == "save");
    }
}

/// Covers FINDFILES-039: rows keep pointing at their line, also when lines with results were deleted and the deletion is undone.
#[test]
fn undo_when_lines_with_results_were_deleted_should_point_to_each_line_again() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let text = "Total 1\nTotal 2\nTotal 3\nlast\n";
    let path = files.write("Shop/App/Cart.txt", text);
    files.add_project("App", &["Shop/App/Cart.txt"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let before = places(&shell.find("Total", &[]));
    shell.open(&path);
    shell.edit(&path, (0, 24), "");
    shell.settle();

    // Act
    let outcome = shell.run("edit.undo", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.active_document()["text"], text);
    assert_eq!(places(&shell.results()), before);
}

/// Returns a solution with the file `Cart.txt`, whose text is `text`, and the path of that file.
fn cart_with(text: &str) -> (SolutionOnDisk, PathBuf) {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.txt", text);
    files.add_project("App", &["Shop/App/Cart.txt"]);
    (files, path)
}

/// Puts `typed` at each of the bytes `offsets` of the active document of `shell`, as typing with a caret at each does.
fn type_at(shell: &FindShell, offsets: &[usize], typed: &str) {
    for (index, offset) in offsets.iter().map(usize::to_string).enumerate() {
        if index == 0 {
            shell.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
        } else {
            shell.run("edit.insert-caret", &[("anchor", &offset)]);
        }
    }
    assert_eq!(shell.run("editor.insert-text", &[("text", typed)]), CommandOutcome::Completed);
}

/// Covers FINDFILES-039 as ERRORLIST-033 has it: an edit of several places moves each result between them with its line, counts as one edit when the document
/// is saved, and is taken back as a whole.
#[test]
fn insert_text_when_carets_are_around_results_should_keep_each_at_its_line_through_saving_and_closing() {
    // Arrange
    let (files, path) = cart_with("first\nTotal 1\nmiddle\nTotal 2\nlast\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let lines = || places(&shell.results()).into_iter().map(|(_, line, _)| line).collect::<Vec<_>>();
    shell.find("Total", &[]);
    shell.open(&path);

    // Act
    type_at(&shell, &[0, 14, 29], "\n");
    let typed = lines();
    shell.run("file.save", &[]);
    type_at(&shell, &[0, 16, 32], "\n");
    let typed_again = lines();
    shell.run("window.close-document", &[]);
    let question = shell.state("shell.question")["id"].to_string();
    shell.run("window.answer-question", &[("question", &question), ("answer", "dont-save")]);

    // Assert
    assert_eq!((typed, typed_again), (vec![3, 6], vec![4, 8]));
    assert_eq!(lines(), [3, 6], "only what was saved is left");
}

/// Covers FINDFILES-039 as ERRORLIST-033 has it: results whose text went in an edit of several places are at their text again once that is undone.
#[test]
fn undo_when_several_places_with_results_were_deleted_at_once_should_point_to_each_line_again() {
    // Arrange
    let (files, path) = cart_with("Total 1\nkept Total\nTotal 2\nlast\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let before = places(&shell.find("Total", &[]));
    shell.open(&path);
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "8")]);
    shell.run("edit.insert-caret", &[("anchor", "19"), ("head", "27")]);
    shell.run("editor.insert-text", &[("text", "")]);
    let text = shell.active_document()["text"].clone();
    let deleted = places(&shell.results());

    // Act
    shell.run("edit.undo", &[]);

    // Assert
    assert_eq!(text, "kept Total\nlast\n");
    assert_eq!(deleted.get(1).map(|(_, line, column)| (*line, *column)), Some((1, 6)), "{deleted:?}");
    assert_eq!(places(&shell.results()), before);
}
