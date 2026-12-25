//! Behavior tests for what the application asks the language host when it finds references, and what it takes of the answers (FINDREF-024 to FINDREF-029 in
//! specs/editor/find-all-references.md), from the command to the window for results, with a language host that the test plays.

use serde_json::{Value, json};

use crate::{
    diagnostics_shell::{OTHER, place_of},
    find_references_shell::{ReferencesShell, Shown, USE, batch, completed, definition, name_before, shown_at},
};

/// The most places that the application takes of one search.
const PLACE_LIMIT: usize = 100_000;

/// The most places of a batch.
const BATCH_LIMIT: usize = 200;

/// The most batches that the language host sends before the application says that it took one.
const BATCHES_UNDER_WAY: u64 = 4;

/// Returns `value` with `replaced` in the field `name`.
fn with(mut value: Value, name: &str, replaced: Value) -> Value {
    if let Some(fields) = value.as_object_mut() {
        fields.insert(name.to_owned(), replaced);
    }
    value
}

/// Returns how the window lists the names in front of `variables` in [`USE`].
fn shown_before(variables: &[&str]) -> Vec<Shown> {
    variables.iter().map(|variable| shown_at("Use.cs", USE, &name_before(USE, variable))).collect()
}

/// Covers FINDREF-024: the request names the open document, its version, and the place of the name in UTF-16 code units, and nothing else.
#[test]
fn find_all_references_when_run_should_ask_for_the_name_at_the_caret() {
    // Arrange
    let shell = ReferencesShell::open().expect("the file opens");

    // Act
    let request = shell.search(1).expect("the command asks");

    // Assert
    let opened = shell.opened.host.received("documentOpenedNotification").pop().expect("the document was opened");
    let position = USE.get(..name_before(USE, "first").start).map(|before| before.encode_utf16().count());
    let expected = json!({ "requestId": request.get("requestId"), "path": opened.get("path"), "version": opened.get("version"), "position": position });
    assert_eq!(request, expected);
}

/// Covers FINDREF-003, FINDREF-004, FINDREF-008 and FINDREF-025: what a batch tells shows before the search has ended, and the window has the name of the
/// symbol.
#[test]
fn references_found_when_a_batch_comes_should_show_its_places() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let in_other = shell.place("Other.cs", OTHER, &place_of(OTHER, "Other"));
    let expected = [vec![shown_at("Other.cs", OTHER, &place_of(OTHER, "Other"))], shown_before(&["first", "second"])].concat();

    // Act
    shell
        .send(&batch(&request, &[definition(0, "Shelf")], &[shell.place_before("first"), shell.place_before("second"), in_other]))
        .expect("the application reads");

    // Assert
    shell.wait_for(&expected).expect("the places show while the search runs");
    shell.answer(&request, &completed("Shelf")).expect("the application reads");
    let is_named = |state: &Value| state["tabTitle"] == "'Shelf' references" && state["title"] == "'Shelf' references - Entire solution";
    assert!(shell.opened.shell.wait_until(|_| is_named(&shell.state())), "{}", shell.state());
    assert_eq!(shell.shown(), expected);
    let state = shell.state();
    let first = state["locations"].as_array().and_then(|all| all.iter().find(|place| place["line"] == 4 && place["column"] == 5)).cloned().unwrap_or_default();
    let told = json!([first["code"], first["codeParts"], first["project"], first["path"], state["locationCount"]]);
    let code = "Shelf first; Shelf second;";
    assert_eq!(told, json!([code, [{ "text": code, "classification": null }], "Shop", shell.opened.shell.path_of("Use.cs"), 3]));
}

/// Covers FINDREF-012 and FINDREF-027: a search that found no symbol at the caret ends with a window without places that is named for none.
#[test]
fn find_references_response_when_there_is_no_symbol_should_name_the_window_for_none() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");

    // Act
    shell.answer(&request, &completed("")).expect("the application reads");

    // Assert
    assert!(shell.opened.shell.wait_until(|_| shell.state()["tabTitle"] == "Find References"), "{}", shell.state());
    assert_eq!((&shell.state()["isShown"], &shell.state()["locationCount"]), (&json!(true), &json!(0)));
}

/// Covers FINDREF-026: the application says of every batch once that it took it, and of no more than were sent.
#[test]
fn references_found_when_batches_come_should_say_how_many_were_taken() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let mut sent = 0;

    for (count, definitions) in [(1, vec![definition(0, "Shelf")]), (3, Vec::new()), (2, Vec::new())] {
        // Act
        for _ in 0..count {
            shell.send(&batch(&request, &definitions, &[shell.place_before("first")])).expect("the application reads");
        }
        sent += count;

        // Assert
        assert!(shell.opened.shell.wait_until(|_| shell.taken(&request) >= sent), "{} of {sent} batches were taken", shell.taken(&request));
        assert_eq!(shell.taken(&request), sent);
    }
    shell.answer(&request, &completed("Shelf")).expect("the application reads");
    shell.opened.shell.settle();
    assert_eq!(shell.taken(&request), sent);
    assert!(shell.opened.host.received("referencesTakenNotification").iter().all(|taken| taken["batchCount"] != 0), "no batch was said to be taken");
}

/// Covers FINDREF-028: a place that makes no sense is left out, and the places before and behind it show.
#[test]
fn references_found_when_a_place_makes_no_sense_should_leave_out_only_that() {
    // Arrange
    let code_length = "Shelf first; Shelf second;".len();
    let cases: [(&str, &[(&str, Value)]); 5] = [
        ("a definition that was not told", &[("definition", json!(1))]),
        ("the largest definition", &[("definition", json!(u32::MAX))]),
        ("an end on the line before", &[("endLine", json!(3))]),
        ("an end in the column before", &[("endColumn", json!(17))]),
        ("a mark behind the code", &[("codeEnd", json!(code_length + 1))]),
    ];

    for (case, changes) in cases {
        let (shell, request) = ReferencesShell::open_and_search().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let wrong = changes.iter().fold(shell.place_before("second"), |place, (name, value)| with(place, name, value.clone()));

        // Act
        shell
            .send(&batch(&request, &[definition(0, "Shelf")], &[shell.place_before("first"), wrong, shell.place_before("third")]))
            .expect("the application reads");
        shell.answer(&request, &completed("Shelf")).expect("the application reads");

        // Assert
        shell.wait_for(&shown_before(&["first", "third"])).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.opened.shell.settle();
        assert_eq!(shell.shown(), shown_before(&["first", "third"]), "case: {case}");
    }
}

/// Covers FINDREF-022 and FINDREF-028: of two definitions with the same number the first one counts, whichever batch the second is in.
#[test]
fn references_found_when_a_number_is_told_twice_should_keep_the_first_definition() {
    for is_in_one_batch in [true, false] {
        // Arrange
        let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
        let (first, second) = (definition(0, "FirstShelf"), definition(0, "SecondShelf"));
        let batches = if is_in_one_batch {
            vec![batch(&request, &[first, second], &[shell.place_before("first"), shell.place_before("third")])]
        } else {
            vec![batch(&request, &[first], &[shell.place_before("first")]), batch(&request, &[second], &[shell.place_before("third")])]
        };

        // Act
        for told in &batches {
            shell.send(told).expect("the application reads");
        }
        shell.answer(&request, &completed("Shelf")).expect("the application reads");

        // Assert
        shell.wait_for(&shown_before(&["first", "third"])).expect("the places show");
        shell.opened.shell.settle();
        let state = shell.state().to_string();
        assert_eq!((state.contains("FirstShelf"), state.contains("SecondShelf")), (true, false), "in one batch: {is_in_one_batch}: {state}");
    }
}

/// Covers FINDREF-028 and the edge case of very many results: no more than 100,000 places are taken, and the batch behind them is still said to be taken.
#[test]
fn references_found_when_there_are_more_places_than_the_limit_should_leave_out_the_rest() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let template = shell.place("Other.cs", OTHER, &place_of(OTHER, "Other"));
    let place_on = |line: usize| with(with(template.clone(), "startLine", json!(line)), "endLine", json!(line));
    let batch_count = PLACE_LIMIT / BATCH_LIMIT + 1;

    // Act
    for index in 0..batch_count {
        let definitions = if index == 0 { vec![definition(0, "Shelf")] } else { Vec::new() };
        let places: Vec<Value> = (index * BATCH_LIMIT..(index + 1) * BATCH_LIMIT).map(|line| place_on(line + 1)).collect();
        let sent = index as u64;
        assert!(shell.opened.shell.wait_until(|_| sent < shell.taken(&request) + BATCHES_UNDER_WAY), "{} batches were taken", shell.taken(&request));
        shell.send(&batch(&request, &definitions, &places)).expect("the application reads");
    }
    shell.answer(&request, &json!({ "kind": "completed", "symbol": "Shelf", "hasMore": true })).expect("the application reads");

    // Assert
    assert!(shell.opened.shell.wait_until(|_| shell.state()["locationCount"] == PLACE_LIMIT), "{} places show", shell.state()["locationCount"]);
    shell.opened.shell.settle();
    assert_eq!((&shell.state()["locationCount"], shell.taken(&request)), (&json!(PLACE_LIMIT), batch_count as u64));
}

/// Covers FINDREF-028: batches and responses of a search that nobody waits for change nothing, and the search under way goes on.
#[test]
fn references_found_when_nobody_waits_for_them_should_be_ignored() {
    // Arrange
    let (shell, cancelled) = ReferencesShell::open_and_search().expect("the search starts");
    let current = shell.search(2).expect("the second search starts");
    let unknown = json!({ "requestId": u64::MAX });

    // Act
    for request in [&cancelled, &unknown] {
        shell.send(&batch(request, &[definition(0, "Wrong")], &[shell.place_before("third")])).expect("the application reads");
        shell.answer(request, &json!({ "kind": "failed", "message": "wrong" })).expect("the application reads");
    }
    shell.send(&batch(&current, &[definition(0, "Shelf")], &[shell.place_before("first")])).expect("the application reads");

    // Assert
    shell.wait_for(&shown_before(&["first"])).expect("the search under way goes on");
    shell.answer(&current, &completed("Shelf")).expect("the application reads");
    assert!(shell.opened.shell.wait_until(|_| shell.state()["tabTitle"] == "'Shelf' references"), "{}", shell.state());
    shell.opened.shell.settle();
    let before = shell.state();
    shell.send(&batch(&current, &[definition(1, "Late")], &[shell.place_before("third")])).expect("the application reads");
    shell.answer(&current, &json!({ "kind": "failed", "message": "late" })).expect("the application reads");
    shell.opened.shell.settle();
    assert_eq!(shell.state(), before, "what came behind the response changed the window");
}

/// Covers FINDREF-005 and FINDREF-024: a new search cancels the one under way, and a change of the text does not.
#[test]
fn find_all_references_when_run_again_should_cancel_only_the_search_before() {
    // Arrange
    let (shell, first) = ReferencesShell::open_and_search().expect("the search starts");
    let end = USE.len();

    // Act
    shell.opened.replace(&(end..end), "// more\n");
    shell.opened.shell.settle();
    let is_cancelled_by_the_change = shell.opened.host.is_cancelled(&first);
    let second = shell.search(2).expect("the second search starts");

    // Assert
    assert!(!is_cancelled_by_the_change, "a change of the text cancelled the search");
    assert!(shell.opened.shell.wait_until(|_| shell.opened.host.is_cancelled(&first)), "the first search was not cancelled");
    assert!(!shell.opened.host.is_cancelled(&second), "the second search was cancelled");
}

/// Covers FINDREF-029: a place is mapped through the changes since the search began, and left out when its name was changed. The other place always stays.
#[test]
fn references_found_when_the_text_has_changed_since_should_map_the_places() {
    // Arrange
    let line = place_of(USE, "    Shelf third;");
    let name = name_before(USE, "third");
    let cases = [
        ("a line above both", place_of(USE, "    // é").start..place_of(USE, "    // é").start, "    // 𝄞\n", true),
        ("a line between them", line.start..line.start, "\n", true),
        ("a line above is deleted", place_of(USE, "    // é𝄞\n"), "", true),
        ("characters of several units before the name", line.start..line.start, "/*é𝄞*/", true),
        ("a change behind the name", place_of(USE, "third"), "last", true),
        ("a change inside the name", name.start + 1..name.start + 3, "x", false),
        ("the name is deleted", name, "", false),
        ("the line is deleted", line.start..line.end + 1, "", false),
    ];

    for (case, changed, new, is_kept) in cases {
        let (shell, request) = ReferencesShell::open_and_search().unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let text = [USE.get(..changed.start), Some(new), USE.get(changed.end..)].into_iter().flatten().collect::<String>();
        let mut expected = vec![shown_at("Use.cs", &text, &name_before(&text, "first"))];
        if is_kept {
            let variable = if text.contains("Shelf third") { "third" } else { "last" };
            expected.push(shown_at("Use.cs", &text, &name_before(&text, variable)));
        }

        // Act
        shell.opened.replace(&changed, new);
        assert_eq!(shell.opened.shell.active_state("text"), json!(text), "case: {case}: the text was not changed as the case says");
        shell.send(&batch(&request, &[definition(0, "Shelf")], &[shell.place_before("first"), shell.place_before("third")])).expect("the application reads");
        shell.answer(&request, &completed("Shelf")).expect("the application reads");

        // Assert
        shell.wait_for(&expected).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers FINDREF-029: a place in a file that is not open is taken as it is, also where the file on disk has no such place.
#[test]
fn references_found_when_the_file_is_not_open_should_take_the_place_as_it_is() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let place = with(with(shell.place("Other.cs", OTHER, &place_of(OTHER, "Other")), "startLine", json!(70)), "endLine", json!(70));

    // Act
    shell.send(&batch(&request, &[definition(0, "Shelf")], &[place])).expect("the application reads");

    // Assert
    shell.wait_for(&[("Other.cs".to_owned(), 70, 7)]).expect("the place is taken as it is");
}

/// Covers FINDREF-029: a file that was opened and changed after the search began is mapped from the text that it had then.
#[test]
fn references_found_when_the_file_was_opened_and_changed_since_should_map_the_place() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let place = shell.place("Other.cs", OTHER, &place_of(OTHER, "Other"));
    shell.opened.show("Other.cs").expect("the other file opens");
    shell.opened.replace(&(0..0), "\n");

    // Act
    shell.send(&batch(&request, &[definition(0, "Shelf")], &[place])).expect("the application reads");

    // Assert
    shell.wait_for(&[("Other.cs".to_owned(), 2, 7)]).expect("the place is mapped");
}

/// Covers FINDREF-027, FINDREF-028 and the edge case of a failed search: what was found stays when a search fails or the language host stops, and the window
/// tells such a search apart from one that runs and from one that found everything. A failure is told in the status bar too.
#[test]
fn find_references_when_the_search_does_not_finish_should_keep_what_was_found_and_say_so() {
    // Arrange
    let start = || {
        let (shell, request) = ReferencesShell::open_and_search()?;
        shell.send(&batch(&request, &[definition(0, "Shelf")], &[shell.place_before("first")]))?;
        shell.wait_for(&shown_before(&["first"]))?;
        Ok::<_, String>((shell, request))
    };
    let (finished, finished_request) = start().expect("the search that finishes finds a place");
    finished.answer(&finished_request, &completed("Shelf")).expect("the application reads");
    finished.opened.shell.settle();

    for is_stopped in [true, false] {
        let (shell, request) = start().expect("the search that does not finish finds a place");
        shell.opened.shell.settle();
        let while_running = shell.state();

        // Act
        if is_stopped {
            shell.opened.host.stop();
        } else {
            shell.answer(&request, &json!({ "kind": "failed", "message": "no search today" })).expect("the application reads");
        }

        // Assert
        assert!(shell.opened.shell.wait_until(|_| shell.state() != while_running), "stopped: {is_stopped}: the window still says {while_running}");
        shell.opened.shell.settle();
        assert_eq!(shell.shown(), shown_before(&["first"]), "stopped: {is_stopped}: what was found stays");
        assert_ne!(shell.comparable_state(), finished.comparable_state(), "stopped: {is_stopped}: the window looks as after a search that finished");
        assert!(is_stopped || shell.status() != finished.status(), "the status bar says {:?} after a failure", shell.status());
    }
}
