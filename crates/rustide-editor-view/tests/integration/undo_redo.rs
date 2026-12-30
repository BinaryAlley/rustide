//! Integration tests for Undo and Redo in the text editor: what its steps are called, and what taking several of them leaves behind
//! (specs/shell/undo-redo.md).

use std::{fs, sync::Arc, time::Duration};

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;
use rustide_editor::{BracketPair, OpeningBraceStyle};
use rustide_language::{
    CompletionItemKind,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A C# file of our own, short enough to edit at known offsets.
const SAMPLE: &str = "alpha beta;\ngamma delta;\n    epsilon;\n";

/// The pairs whose closers the tests let typing insert.
const PAIRS: &[BracketPair] = &[BracketPair { open: '(', close: ')' }, BracketPair { open: '{', close: '}' }, BracketPair { open: '"', close: '"' }];

/// The state of the steps that can be undone.
const UNDO_STATE: &str = "shell.undo-steps";

/// The state of the steps that can be redone.
const REDO_STATE: &str = "shell.redo-steps";

/// A command and its arguments.
type Run<'case> = (&'static str, &'case [(&'case str, &'case str)]);

/// A case of the table of names: what is done, the selection before it, the commands that do it, and the names of the steps it adds.
type NameCase<'case> = (&'case str, (usize, usize), &'case [Run<'case>], &'case [&'case str]);

/// Returns the names in the list of steps `state`, or `None` when the state is not registered.
fn steps(fixture: &EditorFixture, state: &str) -> Option<Vec<String>> {
    let value = fixture.context.read(|app| StateRegistry::read(app, state))?;
    let names = |list: &Vec<Value>| list.iter().map(|step| step.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()).collect();
    value.get("steps")?.as_array().map(names)
}

/// Returns `names` as owned strings, as [`steps`] returns them.
fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Opens [`SAMPLE`] as a C# file whose language closes brackets, with "pasted" on the clipboard.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file opened.
fn sample() -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    fixture.register_editing_in_brace_style(
        |path| path.extension().is_some_and(|extension| extension == "cs"),
        None,
        Some(PAIRS),
        Some(OpeningBraceStyle::OwnLine),
    );
    fixture.open("Sample.cs", SAMPLE)?;
    fixture.context.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
    Ok(fixture)
}

/// Selects from `anchor` to `head`.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Returns what undoing and redoing changes in the active document: its text, its carets and selections, the steps left and whether it counts as changed.
fn whole_state(fixture: &EditorFixture) -> Value {
    let state = fixture.state();
    let fields = ["text", "selections", "primarySelection", "caret", "isModified"].map(|name| state.get(name).cloned().unwrap_or_default());
    json!([fields, steps(fixture, UNDO_STATE), steps(fixture, REDO_STATE)])
}

/// Covers UNDOREDO-021, UNDOREDO-030 and UNDOREDO-031: every row of the table of names but the completion list's, and the actions that are no steps yet.
#[test]
fn state_when_an_action_changed_the_text_should_name_its_steps_after_it() {
    let insert: fn(&'static str) -> [(&'static str, &'static str); 1] = |text| [("text", text)];
    let cases: [NameCase<'_>; 18] = [
        ("typing a run", (0, 0), &[("editor.insert-text", &insert("a")), ("editor.insert-text", &insert("b"))], &["Typing"]),
        ("typing over a selection", (0, 5), &[("editor.insert-text", &insert("a"))], &["Typing"]),
        ("typing with several carets", (0, 0), &[("edit.insert-caret", &[("anchor", "12")]), ("editor.insert-text", &insert("a"))], &["Typing"]),
        ("an opening bracket", (11, 11), &[("editor.insert-text", &insert("("))], &["Closing Character", "Typing"]),
        ("an opening quote", (11, 11), &[("editor.insert-text", &insert("\""))], &["Closing Character", "Typing"]),
        ("a bracket over a selection", (0, 5), &[("editor.insert-text", &insert("("))], &["Surround Selection"]),
        ("enter", (5, 5), &[("editor.new-line", &[])], &["New Line"]),
        (
            "enter between braces",
            (11, 11),
            &[("editor.insert-text", &insert("{")), ("editor.new-line", &[])],
            &["Brace Layout", "New Line", "Closing Character", "Typing"],
        ),
        ("backspace", (5, 5), &[("editor.delete-backward", &[])], &["Delete"]),
        ("backspace twice", (5, 5), &[("editor.delete-backward", &[]), ("editor.delete-backward", &[])], &["Delete", "Delete"]),
        ("delete with a selection", (0, 5), &[("edit.delete", &[])], &["Delete"]),
        ("ctrl+backspace", (5, 5), &[("editor.delete-word-backward", &[])], &["Delete Word"]),
        ("ctrl+delete", (0, 0), &[("editor.delete-word-forward", &[])], &["Delete Word"]),
        ("tab", (0, 0), &[("editor.indent", &[])], &["Indent"]),
        ("shift+tab", (29, 29), &[("editor.outdent", &[])], &["Outdent"]),
        ("cut", (0, 5), &[("edit.cut", &[])], &["Cut"]),
        ("cutting a whole line", (0, 0), &[("edit.cut", &[])], &["Cut"]),
        ("paste", (0, 5), &[("edit.paste", &[])], &["Paste"]),
    ];

    for (case, (anchor, head), runs, expected) in cases {
        // Arrange
        let fixture = sample().expect("the file opens");
        select(&fixture, anchor, head);

        // Act
        let outcomes: Vec<CommandOutcome> = runs.iter().map(|(id, arguments)| fixture.run(id, arguments)).collect();

        // Assert
        assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "case: {case}: {outcomes:?}");
        assert_eq!(steps(&fixture, UNDO_STATE), Some(named(expected)), "case: {case}: {:?}", fixture.text());
        fixture.run("edit.undo-steps", &[("count", &expected.len().to_string())]);
        assert_eq!(fixture.text(), SAMPLE, "case: {case}: one row is one step");
        let in_redo_order: Vec<&str> = expected.iter().rev().copied().collect();
        assert_eq!(steps(&fixture, REDO_STATE), Some(named(&in_redo_order)), "case: {case}: the same names show in the other list");
    }
}

/// Covers UNDOREDO-030: any other command that changes the text gives its step its own label.
#[test]
fn state_when_another_command_changed_the_text_should_name_its_step_after_the_commands_label() {
    let cases: [(&'static str, (usize, usize)); 15] = [
        ("edit.line-cut", (0, 0)),
        ("edit.line-delete", (0, 0)),
        ("edit.move-selected-lines-up", (12, 12)),
        ("edit.move-selected-lines-down", (0, 0)),
        ("edit.duplicate", (0, 0)),
        ("edit.line-open-above", (0, 0)),
        ("edit.line-open-below", (0, 0)),
        ("edit.make-uppercase", (0, 5)),
        ("edit.make-lowercase", (0, 5)),
        ("edit.comment-selection", (0, 5)),
        ("edit.uncomment-selection", (0, 8)),
        ("edit.toggle-line-comment", (0, 5)),
        ("edit.line-transpose", (0, 0)),
        ("edit.word-transpose", (2, 2)),
        ("edit.delete-horizontal-white-space", (5, 5)),
    ];

    for (id, (anchor, head)) in cases {
        // Arrange
        let fixture = sample().expect("the file opens");
        let text = match id {
            "edit.make-lowercase" => "ALPHA beta;\n",
            "edit.uncomment-selection" => "// alpha beta;\n",
            _ => SAMPLE,
        };
        fixture.open("Other.cs", text).expect("the file opens");
        select(&fixture, anchor, head);

        // Act
        let outcome = fixture.run(id, &[]);

        // Assert
        let label = fixture.command(id).map_or_else(Default::default, |command| command.label);
        assert_eq!(outcome, CommandOutcome::Completed, "case: {id}");
        assert_ne!(fixture.text(), text, "case: {id}: it changed the text");
        assert_eq!(steps(&fixture, UNDO_STATE), Some(named(&[label])), "case: {id}");
    }
}

/// Covers UNDOREDO-030 and COMPLETION-023: an entry chosen from the completion list is one step with the edits it brings.
#[test]
fn state_when_an_entry_of_the_completion_list_was_chosen_should_name_its_step_completion() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let item = CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("plot".to_owned()),
        kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
        ..CompletionItemOverrides::default()
    });
    service.offer_completions(vec![item]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Garden.cs", "\n").expect("the file opens");
    fixture.type_text("pl");

    // Act
    let outcome = fixture.run("completion.commit", &[]);
    fixture.wait_for_completion();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(fixture.text().starts_with("plot"), "{:?}", fixture.text());
    assert_eq!(steps(&fixture, UNDO_STATE), Some(named(&["Completion", "Typing"])));
}

/// Returns the text of the active document after each of `count` times Undo.
fn texts_while_undoing(fixture: &EditorFixture, count: usize) -> Vec<String> {
    let after_undo = |_| {
        fixture.run("edit.undo", &[]);
        fixture.text()
    };
    (0..count).map(after_undo).collect()
}

/// Covers EDITOR-069: a run of typing is one step whatever is typed and however long the pauses are, and Enter, each Backspace and a moved caret end it.
#[test]
fn undo_when_text_was_typed_should_take_back_the_run_up_to_what_came_in_between() {
    // Arrange
    let typing: fn(&'static str) -> [(&'static str, &'static str); 1] = |text| [("text", text)];
    let (first, second) = (typing("a"), typing("b"));
    let cases: [(&str, &[Run<'_>], &[&str]); 5] = [
        ("enter", &[("editor.new-line", &[]), ("editor.insert-text", &first)], &["one, two\n\n", "one, two\n", "\n"]),
        (
            "backspace twice",
            &[("editor.delete-backward", &[]), ("editor.delete-backward", &[]), ("editor.insert-text", &first), ("editor.insert-text", &second)],
            &["one, t\n", "one, tw\n", "one, two\n", "\n"],
        ),
        ("a caret that comes back", &[("editor.caret-left", &[]), ("editor.caret-right", &[]), ("editor.insert-text", &first)], &["one, two\n", "\n"]),
        ("a space and a sign", &[("editor.insert-text", &typing(" ")), ("editor.insert-text", &typing(";"))], &["\n"]),
        ("nothing", &[], &["\n"]),
    ];

    for (case, runs, expected) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", "\n").expect("the file opens");
        // Time passes after each piece, as when a person pauses.
        for piece in ["one", ", ", "two"] {
            fixture.type_text(piece);
            fixture.context.executor().advance_clock(Duration::from_secs(3));
            fixture.context.run_until_parked();
        }
        for (id, arguments) in runs {
            fixture.run(id, arguments);
        }

        // Act
        let texts = texts_while_undoing(&fixture, expected.len());

        // Assert
        assert_eq!(texts, expected, "case: {case}");
        assert_eq!(steps(&fixture, UNDO_STATE), Some(Vec::new()), "case: {case}: nothing is left to undo");
    }
}

/// Covers EDITOR-069: a word that the completion list puts in is a step of its own, and the character that commits it begins the next run.
#[test]
fn undo_when_the_completion_list_put_a_word_in_should_take_it_back_by_itself() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let item = CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("plot".to_owned()),
        kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
        ..CompletionItemOverrides::default()
    });
    service.offer_completions(vec![item]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Garden.cs", "\n").expect("the file opens");
    fixture.type_text("pl");
    fixture.type_text(" ");
    fixture.type_text("= 1");
    let typed = fixture.text();

    // Act
    let texts = texts_while_undoing(&fixture, 3);

    // Assert
    assert_eq!(typed, "plot = 1\n");
    assert_eq!(texts, ["plot\n", "pl\n", "\n"]);
}

/// Covers UNDOREDO-016: what changes no text adds no step and leaves the steps to redo alone.
#[test]
fn state_when_an_action_changes_nothing_should_keep_both_lists() {
    // Arrange
    let fixture = sample().expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("editor.new-line", &[]);
    fixture.run("edit.undo", &[]);
    let before = (steps(&fixture, UNDO_STATE), steps(&fixture, REDO_STATE));
    let cases: [(&str, &[Run<'_>]); 7] = [
        ("moving the caret", &[("editor.caret-right", &[]), ("editor.caret-document-end", &[])]),
        ("selecting", &[("edit.select-all", &[]), ("editor.clear-selection", &[])]),
        ("copying", &[("edit.copy", &[])]),
        ("scrolling", &[("editor.scroll-line-down", &[])]),
        ("zooming", &[("editor.zoom-150", &[])]),
        ("saving", &[("file.save", &[])]),
        ("backspace at the start", &[("editor.caret-document-start", &[]), ("editor.delete-backward", &[])]),
    ];

    for (case, runs) in cases {
        // Act
        for (id, arguments) in runs {
            fixture.run(id, arguments);
        }

        // Assert
        assert_eq!((steps(&fixture, UNDO_STATE), steps(&fixture, REDO_STATE)), before, "case: {case}");
    }
    assert_eq!(before, (Some(named(&["Typing"])), Some(named(&["New Line"]))));
}

/// Covers UNDOREDO-035 and UNDOREDO-036: several steps at once leave what one by one leaves, carets included, whichever way they go.
#[test]
fn run_when_several_steps_are_taken_at_once_should_leave_what_one_by_one_leaves() {
    // Arrange
    let edited = || {
        let fixture = sample()?;
        fixture.run("edit.insert-caret", &[("anchor", "12")]);
        fixture.run("editor.insert-text", &[("text", "x")]);
        fixture.run("editor.new-line", &[]);
        fixture.run("file.save", &[]);
        fixture.run("edit.select-all", &[]);
        fixture.run("edit.paste", &[]);
        fixture.run("editor.select-word-left", &[]);
        fixture.run("edit.cut", &[]);
        Ok::<_, String>(fixture)
    };
    let (at_once, one_by_one) = (edited().expect("the file opens"), edited().expect("the file opens"));
    let count = steps(&at_once, UNDO_STATE).map_or(0, |names| names.len());

    for (several, single, taken) in
        [("edit.undo-steps", "edit.undo", 3), ("edit.redo-steps", "edit.redo", 2), ("edit.undo-steps", "edit.undo", 3), ("edit.redo-steps", "edit.redo", 4)]
    {
        // Act
        let outcome = at_once.run(several, &[("count", &taken.to_string())]);
        for _ in 0..taken {
            one_by_one.run(single, &[]);
        }

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {several} {taken}");
        assert_eq!(whole_state(&at_once), whole_state(&one_by_one), "case: {several} {taken}");
    }
    assert_eq!(count, 4, "typing, a new line, a paste and a cut");
}

/// Covers UNDOREDO-013 and UNDOREDO-038: saving keeps the history, and the document is unchanged exactly where it was saved, or opened if it never was.
#[test]
fn run_when_undoing_and_redoing_past_the_saved_point_should_mark_the_document_changed_again() {
    // Arrange
    let fixture = sample().expect("the file opens");
    let is_modified = || fixture.state().get("isModified").and_then(Value::as_bool);
    let mut seen = vec![("opened", is_modified(), false)];
    for _ in 0..4 {
        fixture.run("editor.new-line", &[]);
    }

    // Act
    fixture.run("edit.undo-steps", &[("count", "4")]);
    seen.push(("undone to the opening", is_modified(), false));
    fixture.run("edit.redo-steps", &[("count", "2")]);
    seen.push(("two steps made again", is_modified(), true));
    fixture.run("file.save", &[]);
    let saved_text = fixture.text();
    seen.push(("saved", is_modified(), false));
    fixture.run("edit.redo-steps", &[("count", "2")]);
    seen.push(("redone past the save", is_modified(), true));
    fixture.run("edit.undo-steps", &[("count", "4")]);
    seen.push(("undone past the save", is_modified(), true));
    let on_disk = fixture.active_path().and_then(|path| fs::read_to_string(path).ok());
    fixture.run("edit.redo-steps", &[("count", "2")]);
    seen.push(("back at the save", is_modified(), false));
    fixture.run("edit.undo", &[]);
    fixture.run("editor.new-line", &[]);
    seen.push(("the saved point thrown away by the same edit", is_modified(), true));
    fixture.run("edit.undo-steps", &[("count", "2")]);
    seen.push(("undone as far as it goes", is_modified(), true));

    // Assert
    for (case, modified, expected) in seen {
        assert_eq!(modified, Some(expected), "case: {case}");
    }
    assert_eq!(on_disk, Some(saved_text), "undo writes nothing to disk");
}

/// Covers UNDOREDO-015: a document that is closed and opened again starts with nothing to undo.
#[test]
fn state_when_a_document_is_opened_again_should_have_no_steps() {
    // Arrange
    let fixture = sample().expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("file.save", &[]);
    let path = fixture.active_path().unwrap_or_default();
    let before = steps(&fixture, UNDO_STATE);

    // Act
    fixture.run("window.close-document", &[]);
    fixture.run("file.open-file", &[("path", &path)]);

    // Assert
    assert_eq!(before, Some(named(&["Typing"])));
    assert_eq!((steps(&fixture, UNDO_STATE), steps(&fixture, REDO_STATE)), (Some(named(&[])), Some(named(&[]))));
    assert!(matches!(fixture.run("edit.undo", &[]), CommandOutcome::Failed { .. }));
}

/// Covers UNDOREDO-041: the language service is told about the final text alone, not about the texts between.
#[test]
fn run_when_several_steps_are_taken_at_once_should_analyze_only_the_final_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Sample.cs", SAMPLE).expect("the file opens");
    for _ in 0..6 {
        fixture.run("editor.new-line", &[]);
    }
    fixture.wait_for_whole_semantic_classification(&service);

    for (id, count) in [("edit.undo-steps", "5"), ("edit.redo-steps", "4")] {
        let before = service.updates(0).len();

        // Act
        fixture.run(id, &[("count", count)]);
        fixture.wait_for_whole_semantic_classification(&service);

        // Assert
        let texts: Vec<String> = service.updates(0).iter().skip(before).map(|(snapshot, _)| snapshot.to_text()).collect();
        assert_eq!(texts, [fixture.text()], "case: {id}");
    }
}

/// Covers the edge case of the completion list being open: Undo closes it first.
#[test]
fn run_when_the_completion_list_is_open_should_close_it_and_undo() {
    for (id, arguments) in [("edit.undo", None), ("edit.undo-steps", Some(("count", "1")))] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        let mut item_fixture = CompletionItemFixture::default();
        service.offer_completions(vec![
            item_fixture.create_with(CompletionItemOverrides { display_text: Override::Fixed("plot".to_owned()), ..CompletionItemOverrides::default() }),
        ]);
        fixture.classify_csharp_semantically_with(&service);
        fixture.open("Garden.cs", "\n").expect("the file opens");
        fixture.type_text("pl");
        let was_open = !fixture.completion_list().is_null();

        // Act
        let outcome = fixture.run(id, arguments.as_slice());

        // Assert
        assert!(was_open, "case: {id}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {id}");
        assert_eq!((fixture.text().as_str(), fixture.completion_list()), ("\n", Value::Null), "case: {id}");
    }
}

/// Covers UNDOREDO-040 and NAVHIST-020: several steps at once are one edit for the navigation history, at the place where they leave the caret.
#[test]
fn run_when_several_steps_are_taken_far_away_should_record_the_place_where_they_leave_the_caret() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Long.txt", &"line\n".repeat(200)).expect("the file opens");
    fixture.run("editor.new-line", &[]);
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("editor.caret-document-end", &[]);
    let places = || fixture.navigation_history().get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let before = places().len();

    // Act
    fixture.run("edit.undo-steps", &[("count", "2")]);

    // Assert
    let after = places();
    assert_eq!(after.len(), before + 1, "{after:?}");
    let current = after.iter().find(|place| place.get("isCurrent") == Some(&json!(true))).and_then(|place| place.get("line")).cloned();
    assert_eq!(current, fixture.state().pointer("/caret/line").cloned(), "{after:?}");
}

/// Covers UNDOREDO-061 and UNDOREDO-065: an agent undoes in a document that is not active, whoever made its steps.
#[test]
fn run_when_a_path_is_given_should_undo_in_that_document_only() {
    // Arrange
    let fixture = sample().expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "a")]);
    let named_path = fixture.active_path().unwrap_or_default();
    fixture.open("Active.cs", "active\n").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "b")]);

    // Act
    let undone = fixture.run("edit.undo", &[("path", &named_path)]);
    let again = fixture.run("edit.undo", &[("path", &named_path)]);
    let redone = fixture.run("edit.redo-steps", &[("path", &named_path), ("count", "1")]);

    // Assert
    assert_eq!((undone, redone), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(matches!(again, CommandOutcome::Failed { .. }), "{again:?}");
    assert_eq!((fixture.text().as_str(), steps(&fixture, UNDO_STATE)), ("bactive\n", Some(named(&["Typing"]))));
    fixture.run("window.activate-document", &[("path", &named_path)]);
    assert_eq!(fixture.text(), format!("a{SAMPLE}"));
}
