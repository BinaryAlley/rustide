//! Behavior tests for committing items of the completion list whose edits the language gives later, and for committing at several carets
//! (COMPLETION-183 to COMPLETION-186 in specs/editor/completion-list.md).

use std::{ops::Range, sync::Arc};

use rustide_commands::CommandOutcome;
use rustide_editor::BracketPair;
use rustide_language::{
    CompletionInsertion, CompletionItem, CompletionItemKind, CompletionTrigger, LanguageServiceError,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit, TextEncoding};
use rustide_user_interface::StatusMessage;
use serde_json::Value;

use crate::{editor_fixture::EditorFixture, text_from_disk::load};

/// The directive that comes with items that are not imported.
const USING: &str = "using A;\n";

/// What the snippet `cw` puts in.
const WRITE_LINE: &str = "Console.WriteLine();";

/// The pairs that typing closes.
const PAIRS: &[BracketPair] = &[BracketPair { open: '(', close: ')' }, BracketPair { open: '"', close: '"' }];

/// The shell with an open C# file whose language gives the edits of an item when the test says so.
struct CommitFixture {
    /// The shell.
    editor: EditorFixture,
    /// The language.
    service: Arc<FakeLanguageService>,
}

impl CommitFixture {
    /// Opens `marked` without its `¦`, with a caret at each of them, the main one at the last. The language offers `items` and keeps the edits of a committed
    /// item back.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be opened.
    fn open(marked: &str, items: Vec<CompletionItem>) -> Result<Self, String> {
        let service = Arc::new(FakeLanguageService::default());
        service.offer_completions(items);
        service.hold_commits();
        let editor = EditorFixture::new()?;
        editor.classify_csharp_semantically_with(&service);
        editor.register_editing(|path| path.extension().is_some_and(|extension| extension == "cs"), None, Some(PAIRS));
        editor.open("Use.cs", &marked.replace('¦', ""))?;
        let fixture = Self { editor, service };
        let marks = marked.match_indices('¦').enumerate().map(|(index, (place, mark))| place - index * mark.len());
        for (index, place) in marks.enumerate() {
            fixture.editor.run(if index == 0 { "editor.set-selection" } else { "edit.insert-caret" }, &[("anchor", &place.to_string())]);
        }
        Ok(fixture)
    }

    /// Returns the text with a `¦` at every caret.
    fn marked_text(&self) -> String {
        let mut text = self.editor.text();
        let selections = self.editor.state().get("selections").and_then(Value::as_array).cloned().unwrap_or_default();
        let heads = selections.iter().filter_map(|selection| usize::try_from(selection.get("head")?.as_u64()?).ok());
        for head in heads.rev() {
            text.insert(head, '¦');
        }
        text
    }

    /// Selects from `anchor` to `head`.
    fn select(&self, anchor: usize, head: usize) {
        self.editor.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    }

    /// Gives the edits of the commit numbered `call`.
    fn answer(&self, call: usize) {
        self.service.answer_commit(call);
        self.editor.settle();
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.editor.context.read(|app| StatusMessage::text(app).to_string())
    }
}

/// Returns the class `name`, whose text the language gives when `insertion` is complex.
fn item(item_fixture: &mut CompletionItemFixture, name: &str, insertion: CompletionInsertion) -> CompletionItem {
    item_fixture.create_with(CompletionItemOverrides {
        display_text: Override::Fixed(name.to_owned()),
        filter_text: Override::Fixed(name.to_owned()),
        display_suffix: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::Class),
        is_from_unimported_namespace: Override::Fixed(false),
        is_preselected: Override::Fixed(false),
        insertion: Override::Fixed(insertion),
        ..CompletionItemOverrides::default()
    })
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Opens `marked` in a language with the class `Plane`, whose edits replace the first letter at `start` and add a directive at the top.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_with_plane(marked: &str, start: usize) -> Result<CommitFixture, String> {
    let plane = item(&mut CompletionItemFixture::default(), "Plane", CompletionInsertion::Complex);
    let fixture = CommitFixture::open(marked, vec![plane.clone()])?;
    fixture.service.commit_item(plane.id, vec![TextEdit::insert(ByteOffset::new(0), USING), TextEdit::new(range(start, start + 1), "Plane")], None);
    Ok(fixture)
}

/// Opens an empty file in a language with the snippet `cw`, types that and commits it with `key`, a character or nothing for Tab.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_with_committed_snippet(key: &str) -> Result<CommitFixture, String> {
    let snippet = item(&mut CompletionItemFixture::default(), "cw", CompletionInsertion::Complex);
    let fixture = CommitFixture::open("¦", vec![snippet.clone()])?;
    let caret = ByteOffset::new(WRITE_LINE.len() - 2);
    fixture.service.commit_item(snippet.id, vec![TextEdit::new(range(0, 1), WRITE_LINE)], Some(caret));
    fixture.editor.type_text("cw");
    fixture.service.offer_no_completions();
    if key.is_empty() {
        fixture.editor.run("completion.commit", &[]);
    } else {
        fixture.editor.type_text(key);
    }
    Ok(fixture)
}

/// Covers COMPLETION-183 and COMPLETION-068: letters typed since the list was asked for are replaced too, and the caret goes where the snippet wants it.
#[test]
fn commit_when_a_snippet_was_typed_letter_by_letter_should_insert_it() {
    // Arrange
    let fixture = open_with_committed_snippet("").expect("the file opens");
    let versions: Vec<(u64, String)> = fixture.service.commit_calls().iter().map(|(_, text, _, _)| (text.version().get(), text.to_text())).collect();
    let version_of_the_list = fixture.service.complete_calls().first().map_or(0, |(_, text, _, _)| text.version().get());

    // Act
    fixture.answer(0);

    // Assert
    assert_eq!(versions, [(version_of_the_list, "c".to_owned())], "the item is committed for the text of its list");
    assert_eq!(fixture.marked_text(), "Console.WriteLine(¦);");
}

/// Covers COMPLETION-185: text typed at the start of the word stays before the item.
#[test]
fn commit_when_text_was_typed_at_the_start_of_the_word_should_keep_it() {
    // Arrange
    let fixture = open_with_plane("a = ¦;\n", 4).expect("the file opens");
    fixture.editor.type_text("Pl");
    fixture.editor.run("completion.commit", &[]);
    fixture.select(4, 4);
    fixture.editor.type_text("(");

    // Act
    fixture.answer(0);

    // Assert
    assert_eq!(fixture.marked_text(), format!("{USING}a = (¦Plane;\n"));
}

/// Covers COMPLETION-185: text typed right behind a snippet that Tab has committed goes to the caret of the snippet.
#[test]
fn commit_when_text_was_typed_behind_the_word_should_put_it_at_the_caret_of_the_snippet() {
    for (typed, expected) in [("\"a\"", "Console.WriteLine(\"a\"¦);"), ("(a", "Console.WriteLine((a¦));"), ("x", "Console.WriteLine(x¦);")] {
        // Arrange
        let fixture = open_with_committed_snippet("").expect("the file opens");
        fixture.editor.type_text(typed);

        // Act
        fixture.answer(0);

        // Assert
        assert_eq!(fixture.marked_text(), expected, "{typed}");
    }
}

/// Covers COMPLETION-185 and COMPLETION-066: the character that commits a snippet stays behind it, with what is typed after it.
#[test]
fn commit_when_a_character_committed_the_snippet_should_keep_it_behind_the_snippet() {
    // Arrange
    let fixture = open_with_committed_snippet(" ").expect("the file opens");
    fixture.editor.type_text("x");

    // Act
    fixture.answer(0);

    // Assert
    assert_eq!(fixture.marked_text(), format!("{WRITE_LINE} x¦"));
}

/// Covers COMPLETION-185: what is selected elsewhere meanwhile stays selected.
#[test]
fn commit_when_something_else_was_selected_meanwhile_should_keep_it_selected() {
    // Arrange
    let fixture = open_with_plane("first = ¦;\n", 8).expect("the file opens");
    fixture.editor.type_text("Pl");
    fixture.editor.run("completion.commit", &[]);
    fixture.select(0, 5);

    // Act
    fixture.answer(0);

    // Assert
    let start = u64::try_from(USING.len()).unwrap_or(0);
    assert_eq!(fixture.editor.text(), format!("{USING}first = Plane;\n"));
    assert_eq!(fixture.editor.selection(), (start, start + 5));
}

/// Covers COMPLETION-185: what the item puts in gets the line breaks of the document, and the caret is still where the item wants it.
#[test]
fn commit_when_the_edits_have_other_line_breaks_should_write_those_of_the_document() {
    for (own, other) in [("\n", "\r\n"), ("\r\n", "\n")] {
        // Arrange
        let method = item(&mut CompletionItemFixture::default(), "Equals", CompletionInsertion::Complex);
        let fixture = CommitFixture::open(&format!("class A{own}{{ ¦ }}{own}"), vec![method.clone()]).expect("the file opens");
        let start = "class A{ ".len() + own.len();
        let caret = ByteOffset::new(start + "bool Equals(){".len() + other.len());
        let edits = vec![TextEdit::new(range(start, start + 1), format!("bool Equals(){{{other}{other}}}"))];
        fixture.service.commit_item(method.id, edits, Some(caret));
        fixture.editor.type_text("Eq");
        fixture.editor.run("completion.commit", &[]);

        // Act
        fixture.answer(0);

        // Assert
        assert_eq!(fixture.marked_text(), format!("class A{own}{{ bool Equals(){{{own}¦{own}}} }}{own}"), "{own:?}");
    }
}

/// Covers COMPLETION-185: Undo drops the item that is awaited, and what it has undone can be made again.
#[test]
fn undo_when_a_commit_is_awaited_should_drop_it() {
    // Arrange
    let fixture = open_with_plane("¦;\n", 0).expect("the file opens");
    fixture.editor.type_text("Pl");
    fixture.editor.run("completion.commit", &[]);
    let before = fixture.status();

    // Act
    fixture.editor.run("edit.undo", &[]);
    let undone = fixture.editor.text();
    fixture.answer(0);
    let after_the_answer = fixture.editor.text();
    let redone = fixture.editor.run("edit.redo", &[]);

    // Assert
    assert!(fixture.service.is_commit_cancelled(0));
    assert_eq!((undone.as_str(), after_the_answer.as_str()), (";\n", ";\n"));
    assert_eq!((redone, fixture.editor.text()), (CommandOutcome::Completed, "Pl;\n".to_owned()));
    assert_eq!(fixture.status(), before);
}

/// Covers COMPLETION-185: an item whose word is not there any more puts nothing in, and nothing is said.
#[test]
fn commit_when_the_word_was_replaced_meanwhile_should_put_nothing_in() {
    // Arrange
    let fixture = open_with_plane("¦;\n", 0).expect("the file opens");
    fixture.editor.type_text("Pl");
    fixture.editor.run("completion.commit", &[]);
    let before = fixture.status();
    fixture.editor.run("edit.select-all", &[]);
    fixture.editor.run("editor.insert-text", &[("text", "other text")]);

    // Act
    fixture.answer(0);

    // Assert
    assert_eq!((fixture.editor.text(), fixture.status()), ("other text".to_owned(), before));
}

/// Covers COMPLETION-185: two items that are awaited are both put in, in whichever order their edits come, and the directive of both is added once.
#[test]
fn commit_when_another_commit_is_awaited_should_make_both() {
    for order in [[0, 1], [1, 0]] {
        // Arrange
        let mut item_fixture = CompletionItemFixture::default();
        let (plane, quaternion) =
            (item(&mut item_fixture, "Plane", CompletionInsertion::Complex), item(&mut item_fixture, "Quaternion", CompletionInsertion::Complex));
        let fixture = CommitFixture::open("¦\n", vec![plane.clone(), quaternion.clone()]).expect("the file opens");
        let using = || TextEdit::insert(ByteOffset::new(0), USING);
        fixture.service.commit_item(plane.id, vec![using(), TextEdit::new(range(0, 1), "Plane")], None);
        // The comma has asked for its list.
        fixture.service.commit_item(quaternion.id, vec![using(), TextEdit::insert(ByteOffset::new(3), "Quaternion")], None);
        fixture.editor.type_text("Pl,Qu;");
        let calls = fixture.service.commit_calls().len();

        // Act
        for call in order {
            fixture.answer(call);
        }

        // Assert
        assert_eq!(calls, 2, "{order:?}");
        assert_eq!(fixture.marked_text(), format!("{USING}Plane,Quaternion;¦\n"), "{order:?}");
    }
}

/// Covers COMPLETION-185: directives that two awaited items bring to the same place stand as the language sorts them, without an empty line between them, in
/// whichever order the items were committed and their edits come. The language puts a directive before another one as edits that begin behind its `using `.
#[test]
fn commit_when_two_items_bring_directives_to_the_same_place_should_sort_them() {
    let cases = [
        ("none there", "", 0, ["using A;\n\n", "using B;\n\n"], "using A;\nusing B;\n\n"),
        ("the language's own names first", "", 0, ["using System.Text;\n\n", "using A;\n\n"], "using System.Text;\nusing A;\n\n"),
        ("a name that begins like another", "", 0, ["using A.B;\n\n", "using A.B.C;\n\n"], "using A.B;\nusing A.B.C;\n\n"),
        ("before another", "using Z;\n\n", 6, ["A.B;\nusing ", "B;\nusing "], "using A.B;\nusing B;\nusing Z;\n\n"),
        ("behind another", "using A;\n\n", 9, ["using C;\n", "using D;\n"], "using A;\nusing C;\nusing D;\n\n"),
    ];
    for (case, head, place, directives, expected) in cases {
        for (is_turned, order) in [(false, [0, 1]), (false, [1, 0]), (true, [0, 1]), (true, [1, 0])] {
            // Arrange
            let mut item_fixture = CompletionItemFixture::default();
            let plane = item(&mut item_fixture, "Plane", CompletionInsertion::Complex);
            let quaternion = item(&mut item_fixture, "Quaternion", CompletionInsertion::Complex);
            let fixture = CommitFixture::open(&format!("{head}¦\n"), vec![plane.clone(), quaternion.clone()]).expect("the file opens");
            let [first, second] = if is_turned { [directives[1], directives[0]] } else { directives };
            let directive = |text: &str| TextEdit::insert(ByteOffset::new(place), text);
            let start = head.len();
            fixture.service.commit_item(plane.id, vec![directive(first), TextEdit::new(range(start, start + 1), "Plane")], None);
            fixture.service.commit_item(quaternion.id, vec![directive(second), TextEdit::insert(ByteOffset::new(start + 3), "Quaternion")], None);
            fixture.editor.type_text("Pl,Qu;");

            // Act
            for call in order {
                fixture.answer(call);
            }

            // Assert
            assert_eq!(fixture.marked_text(), format!("{expected}Plane,Quaternion;¦\n"), "{case}, turned: {is_turned}, {order:?}");
        }
    }
}

/// Covers COMPLETION-185 and OUTSIDE-013: another text of the document drops the item that is awaited.
#[test]
fn take_from_disk_when_a_commit_is_awaited_should_drop_it() {
    // Arrange
    let fixture = open_with_plane("one\n¦;\n", 4).expect("the file opens");
    fixture.editor.type_text("Pl");
    fixture.editor.run("completion.commit", &[]);

    // Act
    let loaded = load(&fixture.editor, "two\nPl;\n", TextEncoding::Utf8);
    fixture.answer(0);

    // Assert
    assert_eq!(loaded, Ok(()));
    assert!(fixture.service.is_commit_cancelled(0));
    assert_eq!(fixture.editor.text(), "two\nPl;\n");
}

/// Covers COMPLETION-187 and EDITOR-131: on an empty line whose caret stands at the indentation that the line needs, an item comes with that indentation, and
/// one Undo takes both back.
#[test]
fn commit_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_write_it() {
    let text = CompletionInsertion::Text("Plane".to_owned());
    for (insertion, directive) in [(text, ""), (CompletionInsertion::Complex, USING)] {
        // Arrange
        let plane = item(&mut CompletionItemFixture::default(), "Plane", insertion.clone());
        let fixture = CommitFixture::open("{\n    a();¦\n}\n", vec![plane.clone()]).expect("the file opens");
        fixture.service.commit_item(plane.id, vec![TextEdit::insert(ByteOffset::new(0), USING), TextEdit::insert(ByteOffset::new(11), "Plane")], None);
        fixture.editor.run("editor.new-line", &[]);
        fixture.editor.run("edit.list-members", &[]);

        // Act
        fixture.editor.run("completion.commit", &[]);
        fixture.answer(0);
        let committed = fixture.marked_text();
        fixture.editor.run("edit.undo", &[]);

        // Assert
        assert_eq!(committed, format!("{directive}{{\n    a();\n    Plane¦\n}}\n"), "{insertion:?}");
        assert_eq!(fixture.editor.text(), "{\n    a();\n\n}\n", "{insertion:?}: one step");
    }
}

/// Covers COMPLETION-187 and COMPLETION-185: what is typed there while the edits are awaited stays behind the item.
#[test]
fn commit_when_text_is_typed_behind_an_item_at_the_indentation_should_keep_it_behind() {
    // Arrange
    let plane = item(&mut CompletionItemFixture::default(), "Plane", CompletionInsertion::Complex);
    let fixture = CommitFixture::open("{\n    a();¦\n}\n", vec![plane.clone()]).expect("the file opens");
    fixture.service.commit_item(plane.id, vec![TextEdit::insert(ByteOffset::new(11), "Plane")], None);
    fixture.editor.run("editor.new-line", &[]);
    fixture.editor.run("edit.list-members", &[]);
    fixture.editor.run("completion.commit", &[]);

    // Act
    fixture.editor.type_text(" x");
    fixture.answer(0);

    // Assert
    assert_eq!(fixture.marked_text(), "{\n    a();\n    Plane x¦\n}\n");
}

/// Covers COMPLETION-065: the word of a preprocessor directive begins behind its `#`, which stays as it was typed.
#[test]
fn commit_when_a_directive_was_begun_should_keep_its_sign_once() {
    for typed in ["#", "#i", "#if"] {
        // Arrange
        let directive = item(&mut CompletionItemFixture::default(), "if", CompletionInsertion::Text("if".to_owned()));
        let fixture = CommitFixture::open("¦\n", vec![directive]).expect("the file opens");
        fixture.editor.type_text(typed);

        // Act
        let outcome = fixture.editor.run("completion.commit", &[]);

        // Assert
        assert_eq!((outcome, fixture.marked_text()), (CommandOutcome::Completed, "#if¦\n".to_owned()), "{typed}");
    }
}

/// Covers COMPLETION-185, COMPLETION-002 and COMPLETION-005: the next list is asked for the text that has the item.
#[test]
fn insert_text_when_a_period_commits_an_item_of_the_host_should_ask_again_after_the_edits() {
    let cases = [
        (".", "", Some(("Plane.", CompletionTrigger::Typed('.')))),
        ("(", "", Some(("Plane()", CompletionTrigger::Typed('(')))),
        (".", "Pl", Some(("Plane.Pl", CompletionTrigger::Invoked))),
        (".", "Pl ", None),
    ];
    for (character, letters, expected) in cases {
        // Arrange
        let fixture = open_with_plane("¦\n", 0).expect("the file opens");
        fixture.editor.type_text("Pl");
        fixture.editor.type_text(character);
        let asked_at_once = fixture.service.complete_calls().len();
        fixture.editor.type_text(letters);
        let before = fixture.service.complete_calls().len();

        // Act
        fixture.answer(0);
        fixture.editor.wait_for_completion();

        // Assert
        let after: Vec<(String, CompletionTrigger)> =
            fixture.service.complete_calls().into_iter().skip(before).map(|(_, text, _, trigger)| (text.to_text(), trigger)).collect();
        let wanted: Vec<(String, CompletionTrigger)> = expected.into_iter().map(|(text, trigger)| (format!("{USING}{text}\n"), trigger)).collect();
        assert_eq!(asked_at_once, 1, "{character}{letters}: only the first letter asked");
        assert_eq!(after, wanted, "{character}{letters}");
        assert!(fixture.editor.completion_list().is_object(), "{character}{letters}: a list is open");
    }
}

/// Covers COMPLETION-184: a character that commits an item is typed at every caret, behind the item there.
#[test]
fn insert_text_when_a_character_commits_with_several_carets_should_change_every_line() {
    // Arrange
    let plot = item(&mut CompletionItemFixture::default(), "plot", CompletionInsertion::Text("plot".to_owned()));
    let fixture = CommitFixture::open("¦\n\n¦\n", vec![plot]).expect("the file opens");

    // Act
    fixture.editor.type_text("pl;");

    // Assert
    assert_eq!(fixture.marked_text(), "plot;¦\n\nplot;¦\n");
}

/// Covers COMPLETION-184: an item goes in at every caret in one step, its other edits are made once, and the carets stay.
#[test]
fn commit_when_there_are_several_carets_should_keep_them() {
    let text = CompletionInsertion::Text("Plane".to_owned());
    for (insertion, expected) in [(text, "Plane¦\nPlane¦\nPlane¦\n".to_owned()), (CompletionInsertion::Complex, format!("{USING}Plane¦\nPlane¦\nPlane¦\n"))]
    {
        // Arrange
        let plane = item(&mut CompletionItemFixture::default(), "Plane", insertion.clone());
        let fixture = CommitFixture::open("¦\n¦\n¦\n", vec![plane.clone()]).expect("the file opens");
        // The main caret is the last one: it is in the third line, where the other two have put a letter each before it.
        fixture.service.commit_item(plane.id, vec![TextEdit::insert(ByteOffset::new(0), USING), TextEdit::new(range(4, 5), "Plane")], None);
        fixture.editor.type_text("Pl");

        // Act
        fixture.editor.run("completion.commit", &[]);
        fixture.answer(0);
        let committed = fixture.marked_text();
        fixture.editor.run("edit.undo", &[]);

        // Assert
        assert_eq!(committed, expected, "{insertion:?}");
        assert_eq!(fixture.marked_text(), "Pl¦\nPl¦\nPl¦\n", "{insertion:?}: one step");
    }
}

/// Covers COMPLETION-184: no list opens at words that differ, and Complete Word says why.
#[test]
fn complete_word_when_the_words_at_the_carets_differ_should_open_no_list() {
    // Arrange
    let plot = item(&mut CompletionItemFixture::default(), "plot", CompletionInsertion::Text("plot".to_owned()));
    let fixture = CommitFixture::open("pl¦\nx¦\n", vec![plot]).expect("the file opens");

    // Act
    let outcome = fixture.editor.run("edit.list-members", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!((fixture.service.complete_calls().len(), fixture.editor.completion_list()), (0, Value::Null));
}

/// Covers COMPLETION-186: a list that typing asked for and that cannot be made is not worth a message, one that the user asked for is.
#[test]
fn insert_text_when_the_language_fails_should_say_nothing() {
    for (is_asked_for, id, arguments) in [(false, "editor.insert-text", vec![("text", "p")]), (true, "edit.complete-word", Vec::new())] {
        // Arrange
        let fixture = CommitFixture::open("¦\n", Vec::new()).expect("the file opens");
        fixture.service.hold_completions();
        let before = fixture.status();

        // Act
        fixture.editor.run(id, &arguments);
        fixture.service.answer_completion_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
        fixture.editor.settle();

        // Assert
        assert_eq!(fixture.status() != before, is_asked_for, "{id}: {}", fixture.status());
    }
}
