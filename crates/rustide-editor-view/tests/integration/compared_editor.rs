//! Behavior tests for the text at the right of a comparison as an editor of the open document (COMPARE-036, COMPARE-037 and COMPARE-049 in
//! specs/editor/comparison.md).

use std::{path::PathBuf, sync::Arc};

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EditorView, LanguageSupport, register_language};
use rustide_language::{
    CompletionInsertion, CompletionItem, CompletionItemKind, FormattingTrigger, LanguageService, ReferenceCount,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, ComparedSide, TextEdit, TextEncoding};
use rustide_user_interface::DocumentView as _;
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::editor_fixture::EditorFixture;

/// The shell with a comparison of a C# file whose language answers as the tests tell it.
struct ComparedFixture {
    /// The shell.
    editor: EditorFixture,
    /// The language.
    service: Arc<FakeLanguageService>,
    /// The file.
    file: PathBuf,
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
}

impl ComparedFixture {
    /// Compares `earlier` with the file that has the text `now`, after `prepare` told the language what to answer. The text at the right has the keyboard.
    ///
    /// # Errors
    ///
    /// Returns why there is no comparison.
    fn open(earlier: &str, now: &str, prepare: impl FnOnce(&FakeLanguageService)) -> Result<Self, String> {
        let service = Arc::new(FakeLanguageService::default());
        prepare(&service);
        let editor = EditorFixture::new()?;
        let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
        let support = LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: Some(Arc::new(FakeStructureProvider)),
            line_comment: None,
            classifier: None,
            language_service: Some(registered),
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        };
        editor.context.update(|app| register_language(app, support));
        let file = editor.file("Use.cs", now)?;
        let compared = ComparisonWithFile {
            earlier_path: file.clone(),
            file: file.clone(),
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None },
            version: "Working tree".into(),
        };
        editor.context.update(|app| compared.open(app))?;
        editor.wait_for_structure();
        editor.wait_for_whole_semantic_classification(&service);
        let entry = editor.context.read(|app| editor.documents.read(app).active().cloned()).ok_or_else(|| "no tab is open".to_owned())?;
        let comparison = entry.view().clone().downcast().map_err(|_| "the active tab is no comparison".to_owned())?;
        Ok(Self { editor, service, file, comparison })
    }

    /// Returns the editor on `side`.
    fn side(&self, side: ComparedSide) -> Entity<EditorView> {
        self.editor.context.read(|app| self.comparison.read(app).editor(side).clone())
    }

    /// Returns what automation reads of the editor at the right.
    fn state(&self) -> Value {
        let right = self.side(ComparedSide::Right);
        self.editor.context.read(|app| right.read(app).state(app))
    }

    /// Returns the text at the right with a `¦` at its caret.
    fn marked_text(&self) -> String {
        let right = self.side(ComparedSide::Right);
        let (mut text, caret) = self.editor.context.read(|app| {
            right.read(app).model().map_or_else(|| (String::new(), 0), |model| (model.snapshot().to_text(), model.selection().head.get()))
        });
        text.insert(caret, '¦');
        text
    }

    /// Returns the text of the document, whose tab is there since it was changed.
    fn document_text(&self) -> Option<String> {
        self.editor.context.read(|app| Some(self.editor.documents.read(app).find(&self.file)?.text_snapshot(app)?.to_text()))
    }

    /// Puts the caret of the text with the keyboard at `place`.
    fn put_caret(&self, place: usize) {
        self.editor.run("editor.set-selection", &[("anchor", &place.to_string()), ("head", &place.to_string())]);
    }
}

/// Returns the class `Plane`, whose text the language gives when `insertion` is complex.
fn plane(insertion: CompletionInsertion) -> CompletionItem {
    CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("Plane".to_owned()),
        filter_text: Override::Fixed("Plane".to_owned()),
        display_suffix: Override::Fixed(String::new()),
        kind: Override::Fixed(CompletionItemKind::Class),
        is_from_unimported_namespace: Override::Fixed(false),
        is_preselected: Override::Fixed(false),
        insertion: Override::Fixed(insertion),
        ..CompletionItemOverrides::default()
    })
}

/// Covers COMPARE-049: typing at the right opens the completion list there, and the item goes into the document.
#[test]
fn commit_when_typed_at_the_right_should_put_the_item_into_the_document() {
    // Arrange
    let item = plane(CompletionInsertion::Text("Plane".to_owned()));
    let fixture = ComparedFixture::open("a = 1;\n", "a = ;\n", |service| service.offer_completions(vec![item])).expect("the comparison opens");
    fixture.put_caret(4);
    fixture.editor.type_text("Pl");
    let has_list = !fixture.state().get("completionList").is_none_or(Value::is_null);

    // Act
    let outcome = fixture.editor.run("completion.commit", &[]);

    // Assert
    assert!(has_list, "the list is open at the right");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.marked_text(), "a = Plane¦;\n");
    assert_eq!(fixture.document_text().as_deref(), Some("a = Plane;\n"));
}

/// Covers COMPARE-049: an item whose edits the language gives later goes into the document too, with what it brings elsewhere, also after the document was
/// edited so often that its versions count differently from those of the text at the right.
#[test]
fn commit_when_the_language_gives_the_edits_should_put_them_into_the_document() {
    // Arrange
    let item = plane(CompletionInsertion::Complex);
    let edits = vec![
        TextEdit::insert(ByteOffset::new(0), "using A;\n"),
        TextEdit::new(ByteOffset::new(4)..ByteOffset::new(5), "Plane"),
    ];
    let fixture = ComparedFixture::open("a = 1;\n", "a = ;\n", |service| {
        service.offer_completions(vec![item.clone()]);
        service.commit_item(item.id, edits, None);
    })
    .expect("the comparison opens");
    fixture.put_caret(4);
    fixture.editor.type_text("Pl");

    // Act
    fixture.editor.run("completion.commit", &[]);

    // Assert
    fixture.editor.settle();
    assert_eq!(fixture.marked_text(), "using A;\na = Plane¦;\n");
    assert_eq!(fixture.document_text().as_deref(), Some("using A;\na = Plane;\n"));
}

/// Covers COMPARE-048: the earlier text has no completion list, because nobody can type there.
#[test]
fn list_members_when_the_earlier_text_has_the_keyboard_should_open_no_list() {
    // Arrange
    let item = plane(CompletionInsertion::Text("Plane".to_owned()));
    let fixture = ComparedFixture::open("gone\na = 1;\n", "a = 1;\n", |service| service.offer_completions(vec![item])).expect("the comparison opens");

    // Act
    let outcome = fixture.editor.run("edit.list-members", &[]);

    // Assert
    fixture.editor.wait_for_completion();
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(fixture.service.complete_calls().len(), 0);
}

/// Covers COMPARE-049: Format Document at the right formats the document in one step, and the caret stays before the same character.
#[test]
fn format_document_when_run_at_the_right_should_change_the_document() {
    // Arrange
    let fixture = ComparedFixture::open("int  a;\nint  b;\n", "int  a;\nint  c;\n", |service| {
        service.format_after(Vec::new());
        service.replace_when_formatting("int  ", "int ");
    })
    .expect("the comparison opens");
    fixture.put_caret(13);

    // Act
    let outcome = fixture.editor.run("edit.format-document", &[]);

    // Assert
    fixture.editor.settle();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?} {}", fixture.editor.status());
    assert_eq!(fixture.marked_text(), "int a;\nint ¦c;\n");
    assert_eq!(fixture.document_text().as_deref(), Some("int a;\nint c;\n"));
    fixture.editor.run("edit.undo", &[]);
    assert_eq!(fixture.marked_text().replace('¦', ""), "int  a;\nint  c;\n");
}

/// Covers COMPARE-049: a character that formats code does so at the right as well.
#[test]
fn insert_text_when_a_character_formats_at_the_right_should_format_the_document() {
    // Arrange
    let fixture = ComparedFixture::open("int  a;\n", "int  a\n", |service| {
        service.format_after(vec![FormattingTrigger::Typed(';')]);
        service.replace_when_formatting("int  ", "int ");
    })
    .expect("the comparison opens");
    fixture.put_caret(6);

    // Act
    fixture.editor.type_text(";");

    // Assert
    fixture.editor.settle();
    assert_eq!(fixture.marked_text(), "int a;¦\n");
}

/// Covers COMPARE-049: Undo in a comparison brings the place of its step into view there, with the caret where the step puts it.
#[test]
fn undo_when_the_step_is_out_of_view_should_show_its_place() {
    // Arrange
    let lines = "line\n".repeat(400);
    let mut fixture = ComparedFixture::open(&format!("old\n{lines}"), &format!("new\n{lines}"), |_| {}).expect("the comparison opens");
    let _window = fixture.editor.open_window();
    fixture.put_caret(0);
    fixture.editor.type_text("ab");
    fixture.editor.run("editor.caret-document-end", &[]);
    let line_before = fixture.state().get("firstVisibleLine").and_then(Value::as_u64);

    // Act
    let outcome = fixture.editor.run("edit.undo", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(line_before > Some(1), "the step is out of view: {line_before:?}");
    assert!(fixture.marked_text().starts_with("¦new\n"), "the caret is at the place of the step");
    assert_eq!(fixture.state().get("firstVisibleLine").and_then(Value::as_u64), Some(1));
}

/// Covers COMPARE-036 and COMPARE-037: the text at the right has the reference hints of its document, the earlier one has none, and the same line is at the
/// same height at both sides.
#[test]
fn hints_when_the_document_has_declarations_should_show_at_the_right_only() {
    // Arrange
    let earlier = "class Shelf\n{\n    void Old();\n    void Clear();\n}\n";
    let now = "class Shelf\n{\n    void New();\n    void Clear();\n}\n";

    // Act
    let fixture =
        ComparedFixture::open(earlier, now, |service| service.count_name("Shelf", ReferenceCount { count: 1, has_more: false })).expect("the comparison opens");

    // Assert
    fixture.editor.settle();
    let hints = fixture.state().get("referenceHints").and_then(Value::as_array).cloned().unwrap_or_default();
    let texts: Vec<&str> = hints.iter().filter_map(|hint| hint.get("text")?.as_str()).collect();
    assert_eq!(texts, ["1 reference", "- references", "- references"]);
    let hint_count_and_end = |side: ComparedSide| {
        let editor = fixture.side(side);
        fixture.editor.context.read(|app| {
            let model = editor.read(app).model()?;
            let display = model.outlining().display_map();
            Some((model.outlining().shows_reference_hints(), display.offset_of_row(display.row_of_line(model.snapshot().last_line()), 0.5)))
        })
    };
    let (left, right) = (hint_count_and_end(ComparedSide::Left), hint_count_and_end(ComparedSide::Right));
    assert_eq!(left.map(|(shows_hints, _)| shows_hints), Some(false));
    assert_eq!(left.map(|(_, end)| end), right.map(|(_, end)| end));
}
