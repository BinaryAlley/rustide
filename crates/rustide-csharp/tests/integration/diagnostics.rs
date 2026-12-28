//! Behavior tests for the errors, warnings and messages of a document (DIAG-010 to DIAG-043 in specs/editor/diagnostics.md), from the command that opens a file
//! to what the state of the document tells agents, with a language host that the test plays. How they look is in `diagnostics_drawing.rs`.

use std::{fs, ops::Range, slice};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, LanguageKnowledge, OptionsEntry, StateRegistry, register_options_entry};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    diagnostics_shell::{Diagnostic, DiagnosticsShell, SHOW_ERROR_SQUIGGLES, outcome_of, place_of, state_of},
    scripted_host::ScriptedHost,
};

/// A C# file in which `Missing` is an error, `late` a warning, the missing semicolon behind `1` an error at an empty place, and `Old` a message.
const USE: &str = "class Use\n{\n    void Read()\n    {\n        Missing();\n        int late = 1\n        Old();\n    }\n}\n";

/// An edit: what it is, the bytes that `x` is typed over, and where the diagnostics of [`USE`] are afterwards.
type EditCase = (&'static str, Range<usize>, [Option<Range<usize>>; 4]);

/// Returns the diagnostics of `text`, which holds the pieces of [`USE`], in their order.
fn diagnostics_of(text: &str) -> [Diagnostic; 4] {
    let end = place_of(text, "= 1").end;
    let missing = Diagnostic { help_address: Some("https://example.com/CS0103"), ..Diagnostic::new("error", place_of(text, "Missing")) };
    let semicolon = Diagnostic { id: "CS1002", message: "; expected".to_owned(), ..Diagnostic::new("error", end..end) };
    [missing, Diagnostic::new("warning", place_of(text, "late")), semicolon, Diagnostic::new("message", place_of(text, "Old"))]
}

/// Answers the newest request about the file `name`: nothing is wrong. An answer that is there already is ignored.
#[expect(clippy::expect_used, reason = "a test whose application does not read what the host says must fail")]
fn answer_the_last(shell: &DiagnosticsShell, name: &str) {
    if let Some(request) = shell.requests_about(name).last() {
        shell.answer(request, &outcome_of("", &[])).expect("the application reads");
    }
}

/// Returns `place` moved by `distance` bytes.
fn moved(place: &Range<usize>, distance: isize) -> Range<usize> {
    place.start.saturating_add_signed(distance)..place.end.saturating_add_signed(distance)
}

/// Covers DIAG-004, DIAG-010, DIAG-036, DIAG-040 and DIAG-041: an opened document is asked about once, in its version, and agents read what was found. Before
/// the answer the state does not say that nothing is wrong.
#[test]
fn open_file_when_the_host_finds_diagnostics_should_tell_them_in_the_state() {
    // Arrange
    let found = diagnostics_of(USE);

    // Act
    let shell = DiagnosticsShell::open(USE).expect("the file opens");

    // Assert
    let request = shell.request(1).expect("the document is asked about");
    let opened = shell.host.received("documentOpenedNotification");
    let place = |body: &Value| (body.get("path").cloned(), body.get("version").cloned());
    assert_eq!(opened.iter().map(place).collect::<Vec<_>>(), [place(&request)], "the request does not name the opened document and its version");
    assert_eq!(shell.state(), Value::Null, "nothing is known before the answer");
    shell.answer(&request, &outcome_of(USE, &found)).expect("the application reads");
    shell.wait_for(&state_of(&found, true)).expect("the state has what was found");
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 1, "an answered document is not asked about again");
}

/// Covers DIAG-036: a document in which nothing is wrong says so, which is something else than not to know yet.
#[test]
fn open_file_when_the_host_finds_nothing_should_tell_that_nothing_is_wrong() {
    // Act
    let shell = DiagnosticsShell::open_with(USE, &[]);

    // Assert
    assert_eq!(shell.err(), None);
}

/// Covers DIAG-007 and DIAG-036: agents read whether only the syntax was looked at, so that they do not take the silence about the rest for a clean file.
#[test]
fn answer_when_only_the_syntax_was_looked_at_should_tell_it_in_the_state() {
    // Arrange
    let shell = DiagnosticsShell::open(USE).expect("the file opens");
    let request = shell.request(1).expect("the document is asked about");
    let mut outcome = outcome_of(USE, &[]);
    outcome["isSyntaxOnly"] = json!(true);
    let mut expected = state_of(&[], true);
    expected["isSyntaxOnly"] = json!(true);

    // Act
    shell.answer(&request, &outcome).expect("the application reads");

    // Assert
    shell.wait_for(&expected).expect("the state tells it");
}

/// Covers DIAG-036 and DIAG-041: the places of the language host count UTF-16 code units, those of the state bytes.
#[test]
fn open_file_when_characters_of_several_bytes_come_first_should_tell_the_right_places() {
    // Arrange
    let text = format!("// é𝄞\u{301} 中\n{USE}");

    // Act
    let shell = DiagnosticsShell::open_with(&text, &diagnostics_of(&text));

    // Assert
    assert_eq!(shell.err(), None);
}

/// Covers DIAG-020: diagnostics move with their text in the same frame, an edited one stays as long as something of it is left, and no answer is needed for it.
#[test]
fn insert_text_when_diagnostics_are_known_should_move_them_and_keep_what_is_left_of_them() {
    // Arrange
    let found = diagnostics_of(USE);
    let [missing, late, semicolon, old] = found.each_ref().map(|diagnostic| diagnostic.place.clone());
    let at = |offset: usize| offset..offset;
    let behind = |distance: isize| [Some(moved(&late, distance)), Some(moved(&semicolon, distance)), Some(moved(&old, distance))];
    let with_missing = |place: Option<Range<usize>>, distance: isize| {
        let [second, third, fourth] = behind(distance);
        [place, second, third, fourth]
    };
    let joined = missing.start + 3..late.start + 2;
    let joining = 1_isize.saturating_sub_unsigned(joined.len());
    let cases: [EditCase; 13] = [
        ("above all of them", at(0), with_missing(Some(moved(&missing, 1)), 1)),
        ("between two of them", at(late.end + 1), [Some(missing.clone()), Some(late.clone()), Some(moved(&semicolon, 1)), Some(moved(&old, 1))]),
        ("inside one", at(missing.start + 3), with_missing(Some(missing.start..missing.end + 1), 1)),
        ("directly before one", at(missing.start), with_missing(Some(moved(&missing, 1)), 1)),
        ("directly behind one", at(missing.end), with_missing(Some(missing.clone()), 1)),
        ("over the beginning of one", missing.start - 2..missing.start + 3, with_missing(Some(missing.start - 1..missing.end - 4), -4)),
        ("over the end of one", missing.end - 2..missing.end + 1, with_missing(Some(missing.start..missing.end - 2), -2)),
        ("over the middle of one", missing.start + 2..missing.start + 5, with_missing(Some(missing.start..missing.end - 2), -2)),
        ("over a whole one", missing.clone(), with_missing(None, -6)),
        ("over one and what is around it", missing.start - 1..missing.end + 1, with_missing(None, -8)),
        ("at an empty one", semicolon.clone(), [Some(missing.clone()), Some(late.clone()), Some(moved(&semicolon, 1)), Some(moved(&old, 1))]),
        ("over both sides of an empty one", semicolon.start - 1..semicolon.end + 1, [Some(missing.clone()), Some(late.clone()), None, Some(moved(&old, -1))]),
        ("from one into another", joined, {
            let rest = late.start + 2..late.end;
            [Some(missing.start..missing.start + 3), Some(moved(&rest, joining)), Some(moved(&semicolon, joining)), Some(moved(&old, joining))]
        }),
    ];

    for (case, edited, places) in cases {
        let shell = DiagnosticsShell::open_with(USE, &found).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let expected: Vec<Diagnostic> = found.iter().zip(places).filter_map(|(diagnostic, place)| Some(diagnostic.at(place?))).collect();

        // Act
        shell.replace(&edited, "x");

        // Assert
        assert_eq!(shell.state(), state_of(&expected, false), "case: {case}");
        shell.shell.settle();
        assert_eq!(shell.state(), state_of(&expected, false), "case: {case}: the diagnostics changed without an answer");
    }
}

/// Covers DIAG-020 and DIAG-021: to undo an edit is an edit like any other, so what moved goes back, and what was deleted does not come back without an answer.
#[test]
fn undo_when_diagnostics_moved_should_move_them_back() {
    // Arrange
    let found = diagnostics_of(USE);
    let [missing, others @ ..] = &found;
    let cases =
        [("typed inside one", missing.place.start + 3..missing.place.start + 3, found.to_vec()), ("typed over one", missing.place.clone(), others.to_vec())];

    for (case, edited, expected) in cases {
        let shell = DiagnosticsShell::open_with(USE, &found).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.replace(&edited, "x");

        // Act
        let outcome = shell.shell.run("edit.undo");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(shell.state(), state_of(&expected, false), "case: {case}");
    }
}

/// Covers DIAG-012 and DIAG-021: an edit cancels the request for the text before it, and the new text is asked about. An answer that comes all the same is
/// moved forward or dropped, and never takes the place of the answer for the newer text.
#[test]
fn insert_text_when_a_request_waits_should_cancel_it_and_ask_for_the_new_text() {
    // Arrange
    let shell = DiagnosticsShell::open(USE).expect("the file opens");
    let old_request = shell.request(1).expect("the document is asked about");
    let text = format!("x{USE}");
    let [first, second, ..] = diagnostics_of(&text);
    let found = [first, second];

    // Act
    shell.replace(&(0..0), "x");

    // Assert
    let new_request = shell.newer_request(&old_request).expect("the new text is asked about");
    assert!(shell.shell.wait_until(|_| shell.host.is_cancelled(&old_request)), "the request for the old text was not cancelled");
    shell.answer(&old_request, &outcome_of(USE, &diagnostics_of(USE))).expect("the application reads");
    shell.shell.settle();
    let after_old_answer = shell.state();
    assert!([Value::Null, state_of(&diagnostics_of(&text), false)].contains(&after_old_answer), "an old answer is at old places: {after_old_answer}");
    shell.answer(&new_request, &outcome_of(&text, &found)).expect("the application reads");
    shell.wait_for(&state_of(&found, true)).expect("the new answer replaces everything");
    shell.answer(&old_request, &outcome_of(USE, &diagnostics_of(USE))).expect("the application reads");
    shell.shell.settle();
    assert_eq!(shell.state(), state_of(&found, true), "an old answer took the place of a newer one");
}

/// Covers DIAG-010 and DIAG-012: while somebody types, there is never more than one request that waits.
#[test]
fn insert_text_when_several_edits_follow_each_other_should_leave_one_request_waiting() {
    // Arrange
    let shell = DiagnosticsShell::open(USE).expect("the file opens");
    let mut last = shell.request(1).expect("the document is asked about");

    for _ in 0..3 {
        // Act
        shell.replace(&(0..0), "x");
        shell.replace(&(0..0), "y");

        // Assert
        last = shell.newer_request(&last).expect("the new text is asked about");
        let is_alone = shell.shell.wait_until(|_| shell.requests().iter().filter(|request| !shell.host.is_cancelled(request)).count() == 1);
        assert!(is_alone, "more than one request waits");
        assert!(!shell.host.is_cancelled(&last), "the request for the current text was cancelled");
    }
}

/// Covers DIAG-012: a closed document needs no answer.
#[test]
fn close_document_when_a_request_waits_should_cancel_it() {
    // Arrange
    let shell = DiagnosticsShell::open("class Use;\n").expect("the file opens");
    let request = shell.request(1).expect("the document is asked about");

    // Act
    let outcome = shell.shell.run("window.close-document");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.shell.wait_until(|_| shell.host.is_cancelled(&request)), "the request was not cancelled");
}

/// Covers DIAG-010 and DIAG-036: when the language host knows something else, the same text is asked about again, and what was found stays until the answer.
#[test]
fn knowledge_changed_when_diagnostics_are_known_should_ask_again_and_keep_them_until_the_answer() {
    // Arrange
    let found = diagnostics_of(USE);
    let shell = DiagnosticsShell::open_with(USE, &found).expect("the diagnostics are known");
    let first = shell.request(1).expect("the document was asked about");

    // Act
    shell.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");

    // Assert
    let second = shell.request(2).expect("the document is asked about again");
    assert_eq!(second.get("version"), first.get("version"));
    shell.shell.settle();
    assert_eq!(shell.state(), state_of(&found, false), "the old diagnostics did not stay");
    shell.answer(&second, &outcome_of(USE, &[])).expect("the application reads");
    shell.wait_for(&state_of(&[], true)).expect("the new answer replaces everything");
}

/// Covers DIAG-011: an edit in another open document can change what is wrong in this one, which no tab shows and which is asked for again once nothing on
/// screen waits; without an edit it is not.
#[test]
fn insert_text_when_another_document_is_hidden_should_ask_for_it_after_the_shown_one() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &diagnostics_of(USE)).expect("the diagnostics are known");
    let first = shell.request(1).expect("the document was asked about");
    shell.show("Other.cs").expect("the other file opens");
    shell.shell.settle();
    shell.show("Use.cs").expect("the file is shown");
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 1, "a document was asked about again although nothing was edited");
    shell.show("Other.cs").expect("the other file is shown");

    // Act
    shell.replace(&(0..0), "x");

    // Assert
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 1, "the hidden document was asked about before the shown one had its answer");
    answer_the_last(&shell, "Other.cs");
    let second = shell.request(2).expect("the hidden document is asked about again");
    assert_eq!(second.get("version"), first.get("version"));
    shell.answer(&second, &outcome_of(USE, &[])).expect("the application reads");
    shell.shell.settle();
    shell.show("Use.cs").expect("the file is shown");
    shell.wait_for(&state_of(&[], true)).expect("the answer is there already");
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 2, "an answered document was asked about once more");
}

/// Covers DIAG-011: many hidden documents are asked for one after the other, once the edits have come to rest, and another edit cancels the one under way.
#[test]
fn insert_text_when_several_documents_are_hidden_should_ask_for_one_after_the_other() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &[]).expect("nothing is wrong");
    for name in ["Third.cs", "Fourth.cs", "Other.cs"] {
        fs::write(shell.shell.path_of(name), "class More;\n").expect("the folder of the test can be written to");
        shell.show(name).expect("the file opens");
        shell.request_about(name, 1).expect("the document is asked about");
        answer_the_last(&shell, name);
        shell.shell.settle();
    }
    let hidden = ["Use.cs", "Third.cs", "Fourth.cs"];
    let asked_count = || hidden.iter().map(|name| shell.requests_about(name).len()).sum::<usize>();
    let before = asked_count();

    // Act
    shell.replace(&(0..0), "x");
    shell.replace(&(0..0), "y");

    // Assert
    shell.request_about("Other.cs", 2).expect("the edited document is asked about");
    answer_the_last(&shell, "Other.cs");
    shell.shell.settle();
    assert_eq!(asked_count(), before + 1, "not one alone was asked about");
    let first = hidden.iter().find_map(|name| shell.requests_about(name).get(1).cloned()).expect("one was asked about again");
    shell.replace(&(0..0), "z");
    assert!(shell.shell.wait_until(|_| shell.host.is_cancelled(&first)), "an edit did not cancel the request");
    shell.request_about("Other.cs", 3).expect("the edited document is asked about");
    answer_the_last(&shell, "Other.cs");
    let after_the_edit = asked_count();
    for number in 1..=hidden.len() {
        assert!(shell.shell.wait_until(|_| asked_count() == after_the_edit + number), "number {number} was not asked about");
        shell.shell.settle();
        assert_eq!(asked_count(), after_the_edit + number, "several were asked about at once");
        for name in hidden {
            answer_the_last(&shell, name);
        }
    }
    shell.shell.settle();
    assert_eq!(asked_count(), after_the_edit + hidden.len(), "one was asked about twice");
}

/// Covers DIAG-011: a document whose answer never comes, on screen or not, holds up those that no tab shows only for a while.
#[test]
fn insert_text_when_an_answer_never_comes_should_ask_for_the_hidden_documents_all_the_same() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &[]).expect("nothing is wrong");
    for name in ["Third.cs", "Other.cs"] {
        fs::write(shell.shell.path_of(name), "class More;\n").expect("the folder of the test can be written to");
        shell.show(name).expect("the file opens");
        shell.request_about(name, 1).expect("the document is asked about");
        answer_the_last(&shell, name);
        shell.shell.settle();
    }
    let asked_again = || ["Use.cs", "Third.cs"].map(|name| shell.requests_about(name).len() - 1).iter().sum::<usize>();

    // Act
    shell.replace(&(0..0), "x");

    // Assert
    shell.request_about("Other.cs", 2).expect("the edited document is asked about");
    shell.shell.settle();
    assert_eq!(asked_again(), 0, "a hidden document did not wait for the one on screen");
    for (number, silent) in [(1, "the document on screen"), (2, "the first hidden document")] {
        // More than a minute passes, as the application sees it.
        for _ in 0..20 {
            if asked_again() < number {
                shell.shell.settle();
            }
        }
        assert_eq!(asked_again(), number, "{silent} holds up the next one for ever, or not at all");
    }
}

/// Covers DIAG-010 and DIAG-011: while a solution loads, what the language services know changes many times. The documents that no tab shows are asked about
/// once, after that.
#[test]
fn knowledge_changed_when_a_solution_is_loading_should_ask_for_hidden_documents_once_afterwards() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &[]).expect("nothing is wrong");
    shell.show("Other.cs").expect("the other file opens");
    shell.request_about("Other.cs", 1).expect("the document is asked about");
    answer_the_last(&shell, "Other.cs");
    shell.shell.context.update(|app| LanguageKnowledge::set_loading(app, true));
    let mut while_loading = Vec::new();
    for number in 2..5 {
        shell.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
        shell.request_about("Other.cs", number).expect("the document on screen is asked about");
        answer_the_last(&shell, "Other.cs");
        shell.shell.settle();
        while_loading.push(shell.requests().len());
    }

    // Act
    shell.shell.context.update(|app| LanguageKnowledge::set_loading(app, false));

    // Assert
    assert_eq!(while_loading, [1, 1, 1], "the hidden document was asked about while the solution was loading");
    shell.request(2).expect("the hidden document is asked about after that");
    answer_the_last(&shell, "Use.cs");
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 2, "the hidden document was asked about once more");
}

/// Covers DIAG-013: a request that fails is repeated, three failures in a row are the last, and what was found before stays.
#[test]
fn insert_text_when_every_request_fails_should_ask_three_times_and_keep_the_diagnostics() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &diagnostics_of(USE)).expect("the diagnostics are known");
    let failed = json!({ "kind": "failed", "message": "no analysis" });
    let text = format!("x{USE}");

    // Act
    shell.replace(&(0..0), "x");
    for number in 2..=4 {
        let request = shell.request(number).expect("the failed request is repeated");
        shell.answer(&request, &failed).expect("the application reads");
    }

    // Assert
    for _ in 0..5 {
        shell.shell.settle();
    }
    assert_eq!(shell.requests().len(), 4, "a host that always fails is asked on and on");
    assert_eq!(shell.state(), state_of(&diagnostics_of(&text), false), "a failure took the diagnostics away");
}

/// Covers DIAG-014: a language host that is slow with the diagnostics holds up neither the colors nor the typing.
#[test]
fn open_file_when_the_answer_does_not_come_should_color_and_edit_as_usual() {
    // Arrange
    let shell = DiagnosticsShell::open("class Use;\n").expect("the file opens");
    shell.request(1).expect("the document is asked about");
    shell.host.color(json!([{ "start": 6, "length": 4, "classification": "type.class" }]));

    // Act
    shell.replace(&(9..9), "x");

    // Assert
    let has_color = shell.shell.wait_until(|waiting| waiting.active_state("classifiedLines").to_string().contains("type.class"));
    assert!(has_color, "the edited text has no colors");
    assert_eq!(shell.state(), Value::Null);
}

/// Covers DIAG-014: when the language host ends, what is there stays with its text, editing goes on, and the next host is asked.
#[test]
fn insert_text_when_the_host_has_ended_should_go_on_and_ask_the_next_host() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &diagnostics_of(USE)).expect("the diagnostics are known");
    let first = shell.request(1).expect("the document was asked about");
    shell.host.stop();
    shell.shell.settle();
    let text = format!("x{USE}");

    // Act
    shell.replace(&(0..0), "x");

    // Assert
    assert_eq!(shell.state(), state_of(&diagnostics_of(&text), false));
    let request = shell.newer_request(&first).expect("the next host is asked");
    shell.answer(&request, &outcome_of(&text, &[])).expect("the application reads");
    shell.wait_for(&state_of(&[], true)).expect("the next host's answer is taken");
}

/// Covers DIAG-035: the setting hides lines and nothing else, so agents read the same, and neither switching it nor having it off changes what is asked.
#[test]
fn set_when_the_lines_are_switched_off_should_keep_the_state_and_go_on_asking() {
    // Arrange
    let found = diagnostics_of(USE);
    let shell = DiagnosticsShell::open_with(USE, &found).expect("the diagnostics are known");
    let first = shell.request(1).expect("the document was asked about");
    let text = format!("x{USE}");

    // Act
    shell.choose(&SHOW_ERROR_SQUIGGLES, false);

    // Assert
    shell.shell.settle();
    assert_eq!((shell.state(), shell.requests().len()), (state_of(&found, true), 1), "the setting changed more than the lines");
    shell.replace(&(0..0), "x");
    let request = shell.newer_request(&first).expect("the new text is asked about while the lines are off");
    shell.answer(&request, &outcome_of(&text, &diagnostics_of(&text))).expect("the application reads");
    shell.wait_for(&state_of(&diagnostics_of(&text), true)).expect("the answer is taken while the lines are off");
}

/// Covers DIAG-035 and OPTEDITOR-001: the setting is on its page of the options window, on by default, and agents may change it.
#[test]
fn options_page_when_opened_should_show_the_setting_of_the_lines() {
    // Arrange
    let shell = CSharpShell::new(ScriptedHost::default().connector(), no_host(), &[]).expect("the shell can be set up");
    shell.context.update(|app| {
        let entry = OptionsEntry { id: "text-editor", name: "Text Editor", parent: None, place: None, search_words: &[] };
        register_options_entry(app, entry).expect("the option entry is new");
    });
    let arguments = CommandArguments::default().with("page", "text-editor.general");

    // Act
    let outcome = shell.context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &arguments, app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let window = shell.context.read(|app| StateRegistry::read(app, "options.window")).unwrap_or_default();
    let groups = window.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    let display = groups.iter().find(|group| group.get("heading") == Some(&json!("Display"))).and_then(|group| group.get("items")?.as_array());
    let item = display.and_then(|items| items.iter().find(|item| item.get("label") == Some(&json!("Show error squiggles")))).cloned().unwrap_or_default();
    let shown = ["setting", "value", "isImplemented"].map(|field| item.get(field).cloned().unwrap_or_default());
    assert_eq!(shown, [json!(SHOW_ERROR_SQUIGGLES.name), json!(true), json!(true)], "{item}");
    let settings = shell.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let is_ours = |setting: &&Value| setting.get("name") == Some(&json!(SHOW_ERROR_SQUIGGLES.name));
    let listed = settings.as_array().and_then(|all| all.iter().find(is_ours)).cloned().unwrap_or_default();
    assert_eq!((listed.get("isForUserOnly"), listed.get("default")), (Some(&json!(false)), Some(&json!(true))), "{listed}");
}

/// Covers DIAG-027 and DIAG-043: a diagnostic whose place does not fit the text is left out, the others are kept, and the next right answer is taken as usual.
#[test]
fn answer_when_places_do_not_fit_the_text_should_keep_only_those_that_do() {
    // Arrange
    let text = "// é𝄞\nMissing\n";
    let right = Diagnostic::new("error", place_of(text, "Missing"));
    // What is missing at the end of the text is missing behind its last word (DIAG-027).
    let end = Diagnostic::new("error", right.place.end..right.place.end);
    let comment = Diagnostic::new("error", 0..2);
    let only = || vec![right.clone()];
    let cases = [
        ("past the end of the text", vec![(7, 4_000)], only()),
        ("at the largest place", vec![(u32::MAX, u32::MAX)], only()),
        ("empty, behind the end of the text", vec![(16, 0)], only()),
        ("empty, at the end of the text", vec![(15, 0)], vec![right.clone(), end]),
        ("from inside a character", vec![(5, 3)], only()),
        ("into a character", vec![(0, 5)], only()),
        ("empty, inside a character", vec![(5, 0)], only()),
        ("out of order", vec![(0, 2)], vec![comment, right.clone()]),
        ("the same 20,000 times", vec![(4_000, 1); 20_000], only()),
    ];

    for (case, places, expected) in cases {
        let shell = DiagnosticsShell::open(text).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.request(1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let mut outcome = outcome_of(text, slice::from_ref(&right));
        let sent = outcome.get_mut("diagnostics").and_then(Value::as_array_mut).expect("the outcome has its diagnostics");
        let template = sent.first().cloned().expect("the outcome has one diagnostic");
        for (start, length) in places {
            let mut hostile = template.clone();
            hostile["start"] = json!(start);
            hostile["length"] = json!(length);
            sent.push(hostile);
        }

        // Act
        shell.answer(&request, &outcome).expect("the application reads");

        // Assert
        shell.wait_for(&state_of(&expected, true)).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.replace(&(0..0), "x");
        let edited = format!("x{text}");
        let found = [right.at(moved(&right.place, 1))];
        let request = shell.newer_request(&request).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.answer(&request, &outcome_of(&edited, &found)).expect("the application reads");
        shell.wait_for(&state_of(&found, true)).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
    }
}

/// Covers DIAG-042: of more diagnostics than an answer may have, the errors are kept first, then the warnings, each from the top of the text, and the number of
/// all that were left out is told.
#[test]
fn answer_when_there_are_too_many_diagnostics_should_keep_the_worst_and_count_the_others() {
    // Arrange
    let text = "a".repeat(10_000);
    let shell = DiagnosticsShell::open(&text).expect("the file opens");
    let request = shell.request(1).expect("the document is asked about");
    let warnings = (0..9_100).map(|place| Diagnostic::new("warning", place..place + 1));
    let errors = (9_100..10_000).map(|place| Diagnostic::new("error", place..place + 1));
    let kept: Vec<Diagnostic> = warnings.clone().take(100).chain(errors.clone()).collect();
    let mut outcome = outcome_of(&text, &warnings.chain(errors).collect::<Vec<_>>());
    outcome["omittedCount"] = json!(7);
    let mut expected = state_of(&kept, true);
    expected["omittedCount"] = json!(9_007);

    // Act
    shell.answer(&request, &outcome).expect("the application reads");

    // Assert
    assert!(shell.shell.wait_until(|_| !shell.state().is_null()), "the answer was not taken");
    let state = shell.state();
    assert_eq!(state.get("items").and_then(Value::as_array).map(Vec::len), Some(1_000));
    assert!(state == expected, "the wrong ones were kept, or {:?} is not the number of the others", state.get("omittedCount"));
}

/// Covers DIAG-042 and DIAG-043: a message is cut at its limit, never inside a character, and an address that a browser must not open is no address.
#[test]
fn answer_when_texts_break_the_rules_should_cut_messages_and_drop_addresses() {
    // Arrange
    let letters = |count: usize| "m".repeat(count);
    let messages = [
        ("as long as it may be", letters(10_000), letters(10_000)),
        ("one too long", letters(10_001), format!("{}…", letters(9_999))),
        ("a megabyte", letters(1_048_576), format!("{}…", letters(9_999))),
        ("too long, with a character of two units at the limit", format!("{}𝄞mm", letters(9_998)), format!("{}…", letters(9_998))),
        ("of several lines", "first\r\nsecond\0".to_owned(), "first\r\nsecond\0".to_owned()),
        ("empty", String::new(), String::new()),
    ];
    let addresses = [
        ("https://example.com/a?b=c", Some("https://example.com/a?b=c")),
        ("http://example.com", Some("http://example.com")),
        ("file:///C:/Windows/notepad.exe", None),
        ("javascript:alert(1)", None),
        ("notepad.exe", None),
        ("", None),
    ];
    let error = Diagnostic::new("error", place_of(USE, "Missing"));
    let of_messages = messages.map(|(case, sent, kept)| (case, Diagnostic { message: sent, ..error.clone() }, Diagnostic { message: kept, ..error.clone() }));
    let of_addresses =
        addresses.map(|(sent, kept)| (sent, Diagnostic { help_address: Some(sent), ..error.clone() }, Diagnostic { help_address: kept, ..error.clone() }));

    for (case, sent, kept) in of_messages.into_iter().chain(of_addresses) {
        let shell = DiagnosticsShell::open(USE).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        let request = shell.request(1).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));

        // Act
        shell.answer(&request, &outcome_of(USE, slice::from_ref(&sent))).expect("the application reads");

        // Assert
        assert!(shell.shell.wait_until(|_| !shell.state().is_null()), "case: {case}: the answer was not taken");
        assert!(shell.state() == state_of(slice::from_ref(&kept), true), "case: {case}: the state is another one");
    }
}

/// Covers DIAG-043: an answer that nobody asked for changes nothing.
#[test]
fn answer_when_nobody_asked_should_be_ignored() {
    // Arrange
    let found = diagnostics_of(USE);
    let shell = DiagnosticsShell::open_with(USE, &found).expect("the diagnostics are known");

    // Act
    shell.answer(&json!({ "requestId": u64::MAX }), &outcome_of(USE, &[])).expect("the application reads");

    // Assert
    shell.shell.settle();
    assert_eq!(shell.state(), state_of(&found, true));
}
