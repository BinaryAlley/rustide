//! Behavior tests for Format Document, Format Selection and the formatting while typing and after a paste (specs/editor/formatting.md), with a language whose
//! answers the tests choose.

use std::{fs, ops::Range, sync::Arc};

use gpui::{App, ClipboardItem};
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::BracketPair;
use rustide_language::{
    CompletionInsertion, CompletionItem, FormattedCode, FormattingScope, FormattingTrigger, LanguageServiceError,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, LineEnding, TextEdit};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// A file with two statements that are not in style.
const USE: &str = "class Use\n{\n    int  first=1;\n    int  second=2;\n}\n";

/// The command that formats the whole document.
const FORMAT_DOCUMENT: &str = "edit.format-document";

/// The command that formats what is selected.
const FORMAT_SELECTION: &str = "edit.format-selection";

/// Everything that can format code without being asked.
const TRIGGERS: [FormattingTrigger; 5] = [
    FormattingTrigger::Typed(';'),
    FormattingTrigger::Typed('}'),
    FormattingTrigger::Typed('{'),
    FormattingTrigger::NewLineBetweenBraces,
    FormattingTrigger::Pasted,
];

/// The shell with an open C# file, whose language formats as the tests tell it.
struct FormattingFixture {
    /// The shell.
    editor: EditorFixture,
    /// The language.
    service: Arc<FakeLanguageService>,
}

impl FormattingFixture {
    /// Opens `marked` without its `¦`, where the caret is put. The language replaces two spaces behind `int` by one, and puts spaces around `=`.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be opened.
    fn open(marked: &str) -> Result<Self, String> {
        let service = Arc::new(FakeLanguageService::default());
        service.format_after(TRIGGERS.to_vec());
        service.replace_when_formatting("int  ", "int ");
        service.replace_when_formatting("=", " = ");
        let editor = EditorFixture::new()?;
        editor.classify_csharp_semantically_with(&service);
        editor.open("Use.cs", &marked.replace('¦', ""))?;
        let fixture = Self { editor, service };
        fixture.select(marked.find('¦').unwrap_or(0), None);
        Ok(fixture)
    }

    /// Selects from `anchor` to `head`, or puts the caret at `anchor`.
    fn select(&self, anchor: usize, head: Option<usize>) {
        self.editor.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.unwrap_or(anchor).to_string())]);
    }

    /// Types `character`.
    fn type_character(&self, character: char) {
        self.editor.run("editor.insert-text", &[("text", &character.to_string())]);
    }

    /// Returns the scopes that the language was asked to format, oldest first.
    fn scopes(&self) -> Vec<FormattingScope> {
        self.service.format_calls().into_iter().map(|(_, scope, _)| scope).collect()
    }

    /// Returns the text with a `¦` at the caret.
    fn marked_text(&self) -> String {
        let mut text = self.editor.text();
        let head = usize::try_from(self.editor.selection().1).unwrap_or(usize::MAX);
        text.insert(head.min(text.len()), '¦');
        text
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.editor.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns the entry of the operation `outcome` started in the state of the formatting.
    fn operation(&self, outcome: &CommandOutcome) -> Value {
        let CommandOutcome::Started { operation } = outcome else { return Value::Null };
        let state = self.editor.context.read(|app| StateRegistry::read(app, "editor.formatting")).unwrap_or_default();
        let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
        operations.into_iter().find(|entry| entry.get("operation") == Some(&json!(operation))).unwrap_or_default()
    }

    /// Returns the names of the steps that Undo takes back, the next one first.
    fn undo_steps(&self) -> Vec<String> {
        let state = self.editor.context.read(|app| StateRegistry::read(app, "shell.undo-steps")).unwrap_or_default();
        let steps = state.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        steps.iter().filter_map(|step| step.get("name")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns the regions of the document, each as the line of its header and whether it is collapsed.
    fn regions(&self) -> Vec<(u64, bool)> {
        let regions = self.editor.state().get("regions").and_then(Value::as_array).cloned().unwrap_or_default();
        regions.iter().filter_map(|region| Some((region.get("headerLine")?.as_u64()?, region.get("isCollapsed")?.as_bool()?))).collect()
    }

    /// Returns whether the command `id` can run now.
    fn is_enabled(&self, id: &'static str) -> bool {
        self.editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }
}

/// Returns the place of `part` in `text`.
#[expect(clippy::expect_used, reason = "the tests look only for what the text has")]
fn place_of(text: &str, part: &str) -> usize {
    text.find(part).expect("the text has the part")
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Covers FORMAT-001: both commands have their names and shortcuts, and agents need no permission for them.
#[test]
fn commands_when_registered_should_have_their_names_and_shortcuts() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    let expected = [(FORMAT_DOCUMENT, "Format Document", "Ctrl+E, D"), (FORMAT_SELECTION, "Format Selection", "Ctrl+E, F")];

    for (id, label, shortcut) in expected {
        // Act
        let command = fixture.editor.command(id).expect("the command is registered");

        // Assert
        assert_eq!((command.label, command.shortcut), (label, Some(shortcut)), "{id}");
        assert_eq!(command.agent_access, AgentAccess::Harmless, "{id}");
        assert!(command.parameters.iter().any(|parameter| parameter.name == "path" && !parameter.is_required), "{id}");
    }
}

/// Covers FORMAT-001 and FORMAT-012: the commands are enabled only for an open file of a language with a formatter.
#[test]
fn commands_when_the_language_has_no_formatter_should_be_disabled() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    let with_formatter = [FORMAT_DOCUMENT, FORMAT_SELECTION].map(|id| fixture.is_enabled(id));

    // Act
    let path = fixture.editor.open("notes.txt", "a  b").expect("the file opens");
    let without_formatter = [FORMAT_DOCUMENT, FORMAT_SELECTION].map(|id| fixture.is_enabled(id));
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[("path", &path.to_string_lossy())]);

    // Assert
    assert_eq!((with_formatter, without_formatter), ([true, true], [false, false]));
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("notes.txt")), "{outcome:?}");
    assert_eq!(fixture.editor.text(), "a  b");
}

/// Covers FORMAT-001: with a path the command formats that document, whichever is the active one.
#[test]
fn format_document_when_a_path_is_given_should_format_that_document() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    let path = fixture.editor.active_path().expect("the file is open");
    fixture.editor.open("notes.txt", "a  b").expect("the file opens");

    // Act
    fixture.editor.run(FORMAT_DOCUMENT, &[("path", &path)]);

    // Assert
    fixture.editor.run("file.open-file", &[("path", &path)]);
    assert_eq!(fixture.editor.text(), USE.replace("int  ", "int ").replace('=', " = "));
}

/// Covers FORMAT-004: what is selected is formatted, whichever end the caret is at; with nothing selected the line of the caret without its line break; of
/// several selections the main one.
#[test]
fn format_selection_when_run_should_ask_for_the_selection_or_the_line() {
    // Arrange
    let (start, end) = (place_of(USE, "    int  second"), place_of(USE, "second=2;") + "second=2;".len());
    let cases = [("downwards", start, end, start..end), ("upwards", end, start, start..end), ("nothing", start + 6, start + 6, start..end)];

    for (case, anchor, head, expected) in cases {
        let fixture = FormattingFixture::open(USE).unwrap_or_else(|reason| panic!("{case}: {reason}"));
        fixture.select(anchor, Some(head));

        // Act
        fixture.editor.run(FORMAT_SELECTION, &[]);

        // Assert
        assert_eq!(fixture.scopes(), [FormattingScope::Range(range(expected.start, expected.end))], "{case}");
    }
}

/// Covers FORMAT-019: the style is the one that the editor uses for the document.
#[test]
fn format_document_when_run_should_tell_the_style_of_the_editor() {
    // Arrange
    let cases = [
        ("spaces", USE.to_owned(), false, LineEnding::LineFeed),
        ("tabs", USE.replace("    ", "\t").replace('\n', "\r\n"), true, LineEnding::CarriageReturnLineFeed),
    ];

    for (case, text, uses_tabs, line_ending) in cases {
        let fixture = FormattingFixture::open(&text).unwrap_or_else(|reason| panic!("{case}: {reason}"));

        // Act
        fixture.editor.run(FORMAT_DOCUMENT, &[]);

        // Assert
        let (_, scope, style) = fixture.service.format_calls().pop().expect("the language was asked");
        assert_eq!((scope, style.uses_tabs, style.line_ending), (FormattingScope::Document, uses_tabs, line_ending), "{case}");
        assert!(style.indent_size > 0 && style.tab_size > 0, "{case}");
    }
}

/// Covers FORMAT-002: the caret stays before the same character, and the first line in view stays the first.
#[test]
fn format_document_when_lines_are_added_above_should_keep_the_caret_and_the_view() {
    // Arrange
    let text = format!("class Use {{\n{}    int  la¦st=1;\n}}\n", "    int  other=1;\n".repeat(60));
    let fixture = FormattingFixture::open(&text).expect("the file opens");
    fixture.service.replace_when_formatting("Use {", "Use\n{");
    for _ in 0..5 {
        fixture.editor.run("editor.scroll-line-down", &[]);
    }
    let first_line = |state: &Value| state.get("firstVisibleLine").and_then(Value::as_u64);
    let before = first_line(&fixture.editor.state()).expect("the state has the first line");

    // Act
    fixture.editor.run(FORMAT_DOCUMENT, &[]);

    // Assert
    assert!(fixture.marked_text().contains("    int la¦st = 1;\n"), "{}", fixture.marked_text());
    assert_eq!(first_line(&fixture.editor.state()), Some(before + 1), "the line that was the first is one further down now");
}

/// Covers FORMAT-002: a region that was collapsed stays collapsed where its code is still there, both at once and when the regions were found anew, and the
/// other regions stay open.
#[test]
fn format_document_when_a_region_is_collapsed_should_leave_it_collapsed() {
    // Arrange
    let text = "class Use {\n    void Read()\n    {\n        int  first=1;\n    }\n    void Write()\n    {\n        int  second=2;\n    }\n}\n";
    let cases = [
        ("code in the region changes", vec![], [(1, false), (2, true), (6, false)]),
        ("a line is added above", vec![("Use {", "Use\n{")], [(1, false), (3, true), (7, false)]),
        ("the header changes", vec![("Read()", "Read( )")], [(1, false), (2, true), (6, false)]),
    ];

    for (case, replacements, expected) in cases {
        let fixture = FormattingFixture::open(text).unwrap_or_else(|reason| panic!("{case}: {reason}"));
        for (old, new) in replacements {
            fixture.service.replace_when_formatting(old, new);
        }
        fixture.editor.run("editor.toggle-outlining-at-line", &[("line", "2")]);
        let before = fixture.regions();

        // Act
        fixture.editor.run(FORMAT_DOCUMENT, &[]);

        // Assert
        let at_once = fixture.regions();
        fixture.editor.wait_for_structure();
        assert_eq!(before, [(1, false), (2, true), (6, false)], "{case}");
        assert_ne!(fixture.editor.text(), text, "{case}");
        let collapsed = |regions: Vec<(u64, bool)>| -> Vec<(u64, bool)> { regions.into_iter().filter(|(_, is_collapsed)| *is_collapsed).collect() };
        assert_eq!(collapsed(at_once), collapsed(expected.to_vec()), "{case}: at once");
        assert_eq!(fixture.regions(), expected, "{case}: once the regions were found anew");
    }
}

/// Covers FORMAT-002 and FORMAT-006: a collapsed region whose opening brace goes to a line of its own stays collapsed, since its code is still there. The edit
/// is the one that the language host sends: of white space only.
#[test]
fn format_document_when_the_brace_of_a_collapsed_region_moves_should_leave_it_collapsed() {
    // Arrange
    let text = "class Use\n{\n    void Read() {\n        int first;\n    }\n}\n";
    let fixture = FormattingFixture::open(text).expect("the file opens");
    fixture.editor.run("editor.toggle-outlining-at-line", &[("line", "3")]);
    let before = fixture.regions();
    fixture.service.hold_formatting();
    fixture.editor.run(FORMAT_DOCUMENT, &[]);
    let version = fixture.service.format_calls().pop().expect("the language was asked").0.version();
    let space = place_of(text, " {\n        int");
    let edits = vec![TextEdit::new(range(space, space + 1), "\n    ")];

    // Act
    fixture.service.answer_format_with(0, Ok(FormattedCode { version, edits }));
    fixture.editor.settle();

    // Assert
    let at_once = fixture.regions();
    fixture.editor.wait_for_structure();
    assert_eq!(before, [(1, false), (3, true)]);
    assert_eq!(fixture.editor.text(), text.replace("Read() {", "Read()\n    {"));
    assert_eq!((at_once, fixture.regions()), (vec![(1, false), (3, true)], vec![(1, false), (3, true)]), "at once, and once the regions were found anew");
}

/// Covers FORMAT-003: one Undo takes everything back, with the caret where it was.
#[test]
fn undo_when_the_document_was_formatted_should_take_everything_back() {
    // Arrange
    let marked = USE.replace("second", "sec¦ond");
    let fixture = FormattingFixture::open(&marked).expect("the file opens");
    fixture.editor.run(FORMAT_DOCUMENT, &[]);
    let steps = fixture.undo_steps();
    let formatted = fixture.editor.state();

    // Act
    fixture.editor.run("edit.undo", &[]);

    // Assert
    assert_eq!(steps, ["Format Document"]);
    assert_eq!(formatted.get("isModified"), Some(&json!(true)));
    assert_eq!(fixture.marked_text(), marked);
    assert_eq!(fixture.editor.state().get("isModified"), Some(&json!(false)));
}

/// Covers FORMAT-003 and FORMAT-017: with nothing to change there is no step, the document does not count as changed, and the answer is that no line changed.
#[test]
fn format_document_when_nothing_has_to_change_should_make_no_step() {
    // Arrange
    let fixture = FormattingFixture::open("class Use¦\n{\n\n}\n").expect("the file opens");

    // Act
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);

    // Assert
    assert_eq!(fixture.operation(&outcome), json!({ "operation": 1, "status": "finished", "changedLineCount": 0, "message": null }));
    assert_eq!((fixture.undo_steps(), fixture.editor.state().get("isModified").cloned()), (Vec::new(), Some(json!(false))));
    assert_ne!(fixture.status(), "Formatting...");
}

/// Covers FORMAT-017: the answer has the number of lines that changed, which the status bar tells too.
#[test]
fn format_document_when_lines_change_should_tell_how_many() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");

    // Act
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);

    // Assert
    assert_eq!(fixture.operation(&outcome), json!({ "operation": 1, "status": "finished", "changedLineCount": 2, "message": null }));
    assert!(fixture.status().starts_with("2 lines "), "{}", fixture.status());
}

/// Covers FORMAT-016: while the language works the status bar says so, and a change of the text cancels the request and takes the message back.
#[test]
fn format_document_when_the_text_changes_meanwhile_should_be_cancelled() {
    // Arrange
    let fixture = FormattingFixture::open(&format!("{USE}¦")).expect("the file opens");
    fixture.service.hold_formatting();
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);
    let waiting = (fixture.status(), fixture.operation(&outcome).get("status").cloned());

    // Act
    fixture.type_character('x');

    // Assert
    assert_eq!(waiting, ("Formatting...".to_owned(), Some(json!("running"))));
    assert!(fixture.service.is_format_cancelled(0), "the request was not cancelled");
    assert_eq!((fixture.status().as_str(), fixture.operation(&outcome).get("status")), (StatusMessage::READY, Some(&json!("cancelled"))));
    assert_eq!(fixture.editor.text(), format!("{USE}x"));
}

/// Covers FORMAT-016: a move of the caret and a collapsed region are no change of the text.
#[test]
fn format_document_when_only_the_caret_moves_meanwhile_should_go_on() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    fixture.service.hold_formatting();
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);
    fixture.select(place_of(USE, "first"), None);
    fixture.editor.run("edit.toggle-all-outlining", &[]);

    // Act
    fixture.service.answer_format(0);
    fixture.editor.settle();

    // Assert
    assert_eq!(fixture.operation(&outcome).get("status"), Some(&json!("finished")));
    assert_eq!(fixture.editor.text(), USE.replace("int  ", "int ").replace('=', " = "));
}

/// Covers FORMAT-016: a new command takes the place of the one that waits, and closing the document ends it.
#[test]
fn format_document_when_nobody_waits_any_more_should_be_cancelled() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    fixture.service.hold_formatting();
    let path = fixture.editor.active_path().expect("the file is open");
    let first = fixture.editor.run(FORMAT_DOCUMENT, &[]);

    // Act
    let second = fixture.editor.run(FORMAT_SELECTION, &[]);
    let after_second = (fixture.service.is_format_cancelled(0), fixture.service.is_format_cancelled(1), fixture.status());
    fixture.editor.run("window.close-document", &[("path", &path)]);
    fixture.editor.settle();

    // Assert
    assert_eq!(after_second, (true, false, "Formatting...".to_owned()));
    let status = |outcome: &CommandOutcome| fixture.operation(outcome).get("status").cloned();
    assert_eq!((status(&first), status(&second)), (Some(json!("cancelled")), Some(json!("cancelled"))));
    assert!(fixture.service.is_format_cancelled(1), "the request of the closed document goes on");
    assert_ne!(fixture.status(), "Formatting...");
}

/// Covers FORMAT-016: when the language fails, nothing changes and the status bar and the answer say why.
#[test]
fn format_document_when_the_language_fails_should_say_why() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    fixture.service.hold_formatting();
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);

    // Act
    fixture.service.answer_format_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    fixture.editor.settle();

    // Assert
    let entry = fixture.operation(&outcome);
    let message = entry.get("message").and_then(Value::as_str).unwrap_or_default();
    assert_eq!((entry.get("status"), entry.get("changedLineCount")), (Some(&json!("failed")), Some(&Value::Null)));
    assert!(message.contains("could not be formatted") && message.contains("the host stopped"), "{message}");
    assert_eq!((fixture.status().as_str(), fixture.editor.text().as_str()), (message, USE));
}

/// Covers FORMAT-022: edits that do not fit the text change nothing, whoever gave them.
#[test]
fn format_document_when_an_edit_does_not_fit_should_change_nothing() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    fixture.service.hold_formatting();
    let outcome = fixture.editor.run(FORMAT_DOCUMENT, &[]);
    let version = fixture.service.format_calls().pop().expect("the language was asked").0.version();
    let edits = vec![TextEdit::new(range(0, 0), " "), TextEdit::new(range(USE.len() + 1, USE.len() + 2), "")];

    // Act
    fixture.service.answer_format_with(0, Ok(FormattedCode { version, edits }));
    fixture.editor.settle();

    // Assert
    assert_eq!(fixture.editor.text(), USE);
    assert_eq!(fixture.operation(&outcome).get("status"), Some(&json!("failed")));
}

/// Covers FORMAT-010 and FORMAT-013: what was typed formats, as a step of its own on top of the typing, and the caret stays behind what was typed.
#[test]
fn insert_text_when_a_character_formats_should_make_a_step_of_its_own() {
    // Arrange
    let fixture = FormattingFixture::open("class Use\n{\n    int  first=1¦\n}\n").expect("the file opens");

    // Act
    fixture.type_character(';');

    // Assert
    let formatted = fixture.marked_text();
    fixture.editor.run("edit.undo", &[]);
    let typed = fixture.marked_text();
    assert_eq!(formatted, "class Use\n{\n    int first = 1;¦\n}\n");
    assert_eq!(typed, "class Use\n{\n    int  first=1;¦\n}\n");
    fixture.editor.run("edit.undo", &[]);
    assert_eq!(fixture.marked_text(), "class Use\n{\n    int  first=1¦\n}\n");
}

/// Covers FORMAT-013: after a paste the first Undo brings back the text as it was pasted, and the second takes it out.
#[test]
fn undo_when_pasted_code_was_formatted_should_bring_back_what_was_pasted() {
    // Arrange
    let marked = "class Use\n{\n    ¦\n}\n";
    let fixture = FormattingFixture::open(marked).expect("the file opens");
    fixture.editor.context.write_to_clipboard(ClipboardItem::new_string("int  other=4;".to_owned()));

    // Act
    fixture.editor.run("edit.paste", &[]);

    // Assert
    let formatted = fixture.marked_text();
    let steps = fixture.undo_steps();
    fixture.editor.run("edit.undo", &[]);
    let pasted = fixture.marked_text();
    fixture.editor.run("edit.undo", &[]);
    assert_eq!(formatted, "class Use\n{\n    int other = 4;¦\n}\n");
    assert_eq!(steps.first().map(String::as_str), Some("Automatic Formatting"));
    assert_eq!(pasted, "class Use\n{\n    int  other=4;¦\n}\n");
    assert_eq!(fixture.marked_text(), marked);
}

/// Covers FORMAT-010: a paste over a selection is asked about with the place of the new text.
#[test]
fn paste_when_text_is_selected_should_ask_for_the_new_text() {
    // Arrange
    let fixture = FormattingFixture::open(USE).expect("the file opens");
    let start = place_of(USE, "int  second=2;");
    fixture.select(start, Some(start + "int  second=2;".len()));
    fixture.editor.context.write_to_clipboard(ClipboardItem::new_string("a();\n    b();".to_owned()));

    // Act
    fixture.editor.run("edit.paste", &[]);

    // Assert
    assert_eq!(fixture.scopes(), [FormattingScope::Pasted(range(start, start + "a();\n    b();".len()))]);
}

/// Covers FORMAT-010 and FORMAT-011: Enter is asked about only between a brace and its closing one, with at most spaces and tabs beside the caret.
#[test]
fn new_line_when_the_caret_is_between_braces_should_ask_and_elsewhere_not() {
    // Arrange
    let cases = [
        ("between", "void Read() {¦}\n", true),
        ("with spaces", "void Read() { ¦ \t}\n", true),
        ("behind a head", "if(count>5)¦\n", false),
        ("behind the first brace", "void Read() {¦\n}\n", false),
        ("with code between", "void Read() { a();¦ }\n", false),
        ("before another brace", "void Read() {¦]\n", false),
        ("at the beginning", "¦}\n", false),
    ];

    for (case, marked, is_asked) in cases {
        let fixture = FormattingFixture::open(marked).unwrap_or_else(|reason| panic!("{case}: {reason}"));

        // Act
        fixture.editor.run("editor.new-line", &[]);

        // Assert
        let head = usize::try_from(fixture.editor.selection().1).unwrap_or(usize::MAX);
        let expected = if is_asked { vec![FormattingScope::Typed { character: '\n', end: ByteOffset::new(head) }] } else { Vec::new() };
        assert_eq!(fixture.scopes(), expected, "{case}");
    }
}

/// Covers FORMAT-010 and EDITOR-127: formatting puts a space between the braces, and Enter opens a line there as it does without it.
#[test]
fn new_line_when_the_braces_were_formatted_should_open_a_line_between() {
    // Arrange
    let service = Arc::new(FakeLanguageService::default());
    service.format_after(TRIGGERS.to_vec());
    service.hold_formatting();
    let editor = EditorFixture::new().expect("the shell can be set up");
    editor.classify_csharp_semantically_with(&service);
    editor.register_editing(|_| true, None, Some(&[BracketPair { open: '{', close: '}' }]));
    editor.open("Use.cs", "if (true)\n").expect("the file opens");
    let fixture = FormattingFixture { editor, service };
    fixture.select("if (true)".len(), None);
    fixture.type_character('{');
    let version = fixture.service.format_calls().pop().expect("the language was asked").0.version();
    let edits = vec![TextEdit::insert(ByteOffset::new(9), " "), TextEdit::insert(ByteOffset::new(10), " ")];
    fixture.service.answer_format_with(0, Ok(FormattedCode { version, edits }));
    fixture.editor.settle();
    let formatted = fixture.marked_text();

    // Act
    fixture.editor.run("editor.new-line", &[]);

    // Assert
    assert_eq!(formatted, "if (true) { ¦}\n");
    assert_eq!(fixture.marked_text(), "if (true) {\n¦\n}\n");
}

/// Covers FORMAT-014 and COMPLETION-045: a list stays open when the code before and behind its word is formatted.
#[test]
fn formatting_when_it_changes_text_on_both_sides_of_the_word_should_keep_the_list() {
    // Arrange
    let fixture = FormattingFixture::open("int  first=1¦\n\nint  second=2;\n").expect("the file opens");
    fixture.service.hold_formatting();
    fixture.type_character(';');
    fixture.service.offer_completions(vec![CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        filter_text: Override::Fixed("Plane".to_owned()),
        ..CompletionItemOverrides::default()
    })]);
    fixture.select("int  first=1;\n".len(), None);
    fixture.editor.type_text("Pl");
    let before = fixture.editor.completion_list().get("filterText").cloned();

    // Act
    fixture.service.answer_format(0);
    fixture.editor.settle();

    // Assert
    assert_eq!(before, Some(json!("Pl")), "the list is open");
    assert_eq!(fixture.marked_text(), "int first = 1;\nPl¦\nint second = 2;\n");
    assert_eq!(fixture.editor.completion_list().get("filterText"), Some(&json!("Pl")), "the list is still open");
}

/// Covers FORMAT-010: a language that does not format after something is not asked about it.
#[test]
fn insert_text_when_the_language_does_not_format_after_it_should_not_ask() {
    // Arrange
    let fixture = FormattingFixture::open("a¦").expect("the file opens");
    fixture.service.format_after(vec![FormattingTrigger::Typed('}')]);
    fixture.editor.context.write_to_clipboard(ClipboardItem::new_string("b;".to_owned()));

    // Act
    fixture.type_character(';');
    fixture.editor.run("edit.paste", &[]);

    // Assert
    assert_eq!(fixture.scopes(), []);
}

/// Covers FORMAT-015: with several carets neither typing nor a paste nor Enter formats.
#[test]
fn insert_text_when_there_are_several_carets_should_not_ask() {
    // Arrange
    let fixture = FormattingFixture::open("{}\n{}\n").expect("the file opens");
    fixture.select(1, None);
    fixture.editor.run("edit.insert-caret", &[("anchor", "4")]);
    fixture.editor.context.write_to_clipboard(ClipboardItem::new_string("b;".to_owned()));

    // Act
    fixture.type_character(';');
    fixture.editor.run("edit.paste", &[]);
    fixture.editor.run("editor.new-line", &[]);

    // Assert
    assert_eq!(fixture.scopes(), []);
}

/// Covers FORMAT-014: what comes late never moves the caret from its place in the code, and typing goes on meanwhile.
#[test]
fn answer_when_the_caret_went_to_another_line_should_leave_it_there() {
    // Arrange
    let fixture = FormattingFixture::open("class Use\n{\n    int  first=1¦\n    int second;\n}\n").expect("the file opens");
    fixture.service.hold_formatting();
    fixture.type_character(';');
    let end = place_of(&fixture.editor.text(), "second;") + "second".len();
    fixture.select(end, None);
    fixture.type_character('x');

    // Act
    fixture.service.answer_format(0);
    fixture.editor.settle();

    // Assert
    assert_eq!(fixture.marked_text(), "class Use\n{\n    int first = 1;\n    int secondx¦;\n}\n");
}

/// Covers FORMAT-014 and FORMAT-022: an answer for typing that fails says nothing.
#[test]
fn insert_text_when_the_language_fails_should_say_nothing() {
    // Arrange
    let fixture = FormattingFixture::open("a¦").expect("the file opens");
    fixture.service.hold_formatting();
    fixture.type_character(';');
    let before = fixture.status();

    // Act
    fixture.service.answer_format_with(0, Err(LanguageServiceError::Failed { message: "no".to_owned() }));
    fixture.editor.settle();

    // Assert
    assert_eq!((fixture.status(), fixture.editor.text()), (before, "a;".to_owned()));
}

/// Opens an empty line with a completion list that has one item, `Plane`, with `insertion`, and types its first letters.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_with_list(insertion: CompletionInsertion) -> Result<(FormattingFixture, CompletionItem), String> {
    let fixture = FormattingFixture::open("class Use\n{\n    ¦\n}\n")?;
    let item = CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        filter_text: Override::Fixed("Plane".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        insertion: Override::Fixed(insertion),
        ..CompletionItemOverrides::default()
    });
    fixture.service.offer_completions(vec![item.clone()]);
    fixture.editor.type_text("Pl");
    fixture.service.offer_no_completions();
    Ok((fixture, item))
}

/// Covers FORMAT-015: with a completion list open, `;` takes the selected item first, and what is formatted has it.
#[test]
fn insert_text_when_a_completion_list_is_open_should_commit_and_then_ask() {
    // Arrange
    let (fixture, _) = open_with_list(CompletionInsertion::Text("Plane".to_owned())).expect("the file opens");

    // Act
    fixture.type_character(';');

    // Assert
    let calls = fixture.service.format_calls();
    let texts: Vec<String> = calls.iter().map(|(asked, _, _)| asked.to_text()).collect();
    assert_eq!(texts, ["class Use\n{\n    Plane;\n}\n"]);
}

/// Covers FORMAT-015: when the language has to give the edits of the item, what is formatted is the text with them.
#[test]
fn insert_text_when_the_item_takes_edits_of_the_language_should_ask_after_they_were_made() {
    // Arrange
    let (fixture, item) = open_with_list(CompletionInsertion::Complex).expect("the file opens");
    let word = "class Use\n{\n    ".len();
    fixture.service.commit_item(item.id, vec![TextEdit::insert(ByteOffset::new(0), "using A;\n"), TextEdit::new(range(word, word + 1), "Plane")], None);
    fixture.service.hold_commits();
    fixture.type_character(';');
    let before = fixture.scopes();

    // Act
    fixture.service.answer_commit(0);
    fixture.editor.settle();

    // Assert
    let text = "using A;\nclass Use\n{\n    Plane;\n}\n";
    let calls = fixture.service.format_calls();
    let asked: Vec<(String, FormattingScope)> = calls.into_iter().map(|(asked, scope, _)| (asked.to_text(), scope)).collect();
    assert_eq!(before, []);
    assert_eq!(asked, [(text.to_owned(), FormattingScope::Typed { character: ';', end: ByteOffset::new(place_of(text, "Plane;") + 6) })]);
}

/// Covers FORMAT-014, FORMAT-015 and COMPLETION-066: after the item whose edits the language gave and the formatting, the caret is behind the typed `;`.
#[test]
fn insert_text_when_the_item_takes_edits_of_the_language_should_leave_the_caret_behind_the_character() {
    // Arrange
    let (fixture, item) = open_with_list(CompletionInsertion::Complex).expect("the file opens");
    let word = "class Use\n{\n    ".len();
    fixture.service.commit_item(item.id, vec![TextEdit::insert(ByteOffset::new(0), "using A;\n"), TextEdit::new(range(word, word + 1), "Plane")], None);
    fixture.service.replace_when_formatting("    Pl", "  Pl");

    // Act
    fixture.type_character(';');

    // Assert
    assert_eq!(fixture.marked_text(), "using A;\nclass Use\n{\n  Plane;¦\n}\n");
}

/// Covers FORMAT-001, FORMAT-014 and FORMAT-016: an agent formats like the user, and not a document that is closed to it.
#[test]
fn format_document_when_an_agent_runs_it_should_follow_what_the_agent_may_change() {
    // Arrange
    let settings_folder = tempfile::tempdir().expect("a temporary folder can be made");
    let closed_path = settings_folder.path().join("Closed.cs");
    fs::write(&closed_path, USE).expect("the file can be written");
    let service = Arc::new(FakeLanguageService::default());
    service.format_after(TRIGGERS.to_vec());
    service.replace_when_formatting("int  ", "int ");
    let editor = EditorFixture::with_settings_folder(Some(settings_folder.path())).expect("the shell can be set up");
    editor.classify_csharp_semantically_with(&service);
    editor.run("file.open-file", &[("path", &closed_path.to_string_lossy())]);
    let arguments = CommandArguments::default().with("path", closed_path.to_string_lossy());
    let run_as = |origin: CommandOrigin| {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(FORMAT_DOCUMENT), &arguments, app);
        let outcome = editor.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        editor.settle();
        outcome
    };

    // Act
    let refused = run_as(CommandOrigin::Agent(None));
    let after_refusal = editor.text();
    let made = run_as(CommandOrigin::User);

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(after_refusal, USE);
    assert!(matches!(made, CommandOutcome::Started { .. }), "{made:?}");
    assert_eq!(editor.text(), USE.replace("int  ", "int "));
}
