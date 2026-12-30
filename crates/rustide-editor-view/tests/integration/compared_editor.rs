//! Behavior tests for the text at the right of a comparison as an editor of the open document (COMPARE-011, COMPARE-036, COMPARE-037 and COMPARE-049 in
//! specs/editor/comparison.md).

use std::{
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{Entity, Modifiers};
use rustide_commands::CommandOutcome;
use rustide_editor::{DisplayRow, fixtures::FakeStructureProvider};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EditorView, LanguageSupport, register_language};
use rustide_language::{
    CompletionInsertion, CompletionItem, CompletionItemKind, Diagnostic, DiagnosticSeverity, DocumentDiagnostics, FormattingTrigger, LanguageService,
    ReferenceCount, SymbolRelation,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, ComparedSide, TextEdit, TextEncoding};
use rustide_user_interface::DocumentView as _;
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::{editor_fixture::EditorFixture, peek_definition::location};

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
        Self::open_written_with(MAIN_SEPARATOR_STR, earlier, now, prepare)
    }

    /// Does the same as [`Self::open`] for whoever writes the path of the file with `separator` before its name.
    ///
    /// # Errors
    ///
    /// Returns why there is no comparison.
    fn open_written_with(separator: &str, earlier: &str, now: &str, prepare: impl FnOnce(&FakeLanguageService)) -> Result<Self, String> {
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
            earlier_path: written_with(separator, &file),
            file: written_with(separator, &file),
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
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
        let (mut text, caret) = self
            .editor
            .context
            .read(|app| right.read(app).model().map_or_else(|| (String::new(), 0), |model| (model.snapshot().to_text(), model.selection().head.get())));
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

/// Returns `file` with `separator` between its folder and its name.
fn written_with(separator: &str, file: &Path) -> PathBuf {
    let (folder, name) = (file.parent().unwrap_or(file), file.file_name().unwrap_or_default());
    PathBuf::from(format!("{}{separator}{}", folder.display(), name.to_string_lossy()))
}

/// Covers COMPARE-036 for the same file in a tab of its own, which "Open" in the window of the changes gives the path of Git too.
#[test]
fn open_file_when_the_path_has_the_separator_of_git_should_give_the_language_the_plain_path() {
    // Arrange
    let fixture = ComparedFixture::open("a = 1;\n", "a = 2;\n", |_| ()).expect("the comparison opens");
    let file = fixture.editor.file("Other.cs", "b = 1;\n").expect("the file can be written");

    // Act
    let outcome = fixture.editor.run("file.open-file", &[("path", &written_with("/", &file).to_string_lossy())]);

    // Assert
    fixture.editor.settle();
    let opened = fixture.service.opened_documents().last().map(|(path, _)| path.to_string_lossy().into_owned());
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(opened, Some(file.to_string_lossy().into_owned()));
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

/// Covers COMPARE-036: the language service knows the files of a project by their plain paths, so it gets such a path, whoever opens the comparison, and the
/// same document when the file is opened by itself afterwards. Paths compare as equal whatever stands between their folders, so their texts are compared.
#[test]
fn open_when_the_path_is_written_in_another_way_should_give_the_language_the_plain_path() {
    // Arrange
    let cases = [("plain", MAIN_SEPARATOR_STR), ("with the separator of Git", "/"), ("through the same folder", "/./")];

    for (case, separator) in cases {
        // Act
        let fixture = ComparedFixture::open_written_with(separator, "a = 1;\n", "a = 2;\n", |_| ()).expect("the comparison opens");
        fixture.editor.run("file.open-file", &[("path", &fixture.file.to_string_lossy())]);
        fixture.editor.settle();

        // Assert
        let opened: Vec<String> = fixture.service.opened_documents().iter().map(|(path, _)| path.to_string_lossy().into_owned()).collect();
        assert_eq!(opened, [fixture.file.to_string_lossy().into_owned()], "case: {case}");
    }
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
    let edits = vec![TextEdit::insert(ByteOffset::new(0), "using A;\n"), TextEdit::new(ByteOffset::new(4)..ByteOffset::new(5), "Plane")];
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

/// Covers COMPARE-049: what is wrong with the document is marked at the right, though the document has no tab, and moves with the text.
#[test]
fn diagnostics_when_the_document_has_no_tab_should_show_at_the_right_and_move_with_the_text() {
    // Arrange
    let wrong = |start: usize| DocumentDiagnostics {
        diagnostics: vec![Diagnostic {
            range: ByteOffset::new(start)..ByteOffset::new(start + 5),
            severity: DiagnosticSeverity::Error,
            id: "CS0246".into(),
            message: "Nothing is called so.".into(),
            help_address: None,
        }],
        ..DocumentDiagnostics::default()
    };
    let shell = ComparedFixture::open("class Older;\n", "class Plane;\n", |service| service.report_diagnostics(wrong(6))).expect("the comparison opens");
    shell.editor.context.executor().advance_clock(Duration::from_secs(1));
    shell.editor.context.run_until_parked();
    let found = || shell.state().get("diagnostics").map_or_default(ToString::to_string);
    let tabs = shell.editor.context.read(|app| shell.editor.documents.read(app).documents().len());

    // Act
    let opened = found();
    shell.put_caret(0);
    shell.editor.run("editor.insert-text", &[("text", "\n")]);
    let moved = found();

    // Assert
    assert_eq!(tabs, 1, "only the comparison has a tab");
    assert!(opened.contains("CS0246"), "{opened}");
    assert!(moved.contains("CS0246"), "{moved}");
    assert_ne!(opened, moved, "the place has moved");
}

/// Covers COMPARE-011: the tooltip of the tab gives both names and full paths, each in a line of its own.
#[test]
fn tooltip_when_the_pointer_rests_on_the_tab_should_give_both_names_and_paths() {
    // Arrange
    let mut shell = ComparedFixture::open("class Older;\n", "class Plane;\n", |_| {}).expect("the comparison opens");
    shell.editor.run("editor.insert-text", &[("text", "\n")]);
    shell.editor.run("file.open-file", &[("path", &shell.file.to_string_lossy())]);
    let mut window = shell.editor.open_window();
    let mut height_at = |selector: &'static str| {
        let tab = window.debug_bounds(selector)?;
        window.simulate_mouse_move(tab.center(), None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.debug_bounds("tooltip").map(|bounds| bounds.size.height)
    };

    // Act
    let of_document = height_at("document-tab-Use.cs").expect("the document's tab has a tooltip");
    let of_comparison = height_at("document-tab-Diff - Use.cs*").expect("the comparison's tab has a tooltip");
    let text = shell.editor.context.read(|app| shell.comparison.read(app).tooltip());

    // Assert
    let path = shell.file.display();
    assert_eq!(text.to_string(), format!("Use.cs (a1b2c3d4): {path}\nUse.cs (Working tree): {path}"));
    assert!(of_comparison > of_document, "two lines are higher than one: {of_comparison} and {of_document}");
}

/// Covers COMPARE-037 and COMPARE-049: Peek Definition opens below the line of the caret at the right, and the left text leaves the same room, so that the
/// lines below stay level. The room goes with the view.
#[test]
fn peek_definition_when_run_at_the_right_should_open_and_leave_the_same_room_at_the_left() {
    // Arrange
    let text = "class Use;\nclass Same;\nclass Last;\n";
    let shell = ComparedFixture::open(text, text, |_| {}).expect("the comparison opens");
    let target = shell.editor.file("Target.cs", "class Target;\n").expect("the file can be written");
    shell.service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 13)]);
    shell.service.set_symbol_name("Target");
    shell.put_caret(6);
    let last_line = || {
        [ComparedSide::Left, ComparedSide::Right].map(|side| {
            let editor = shell.side(side);
            shell.editor.context.read(|app| editor.read(app).model().map(|model| model.outlining().display_map().offset_of_row(DisplayRow::new(2), 0.75)))
        })
    };
    let before = last_line();

    // Act
    let outcome = shell.editor.run("edit.peek-definition", &[]);
    shell.editor.settle();
    let peeked = shell.state().pointer("/peekDefinition/entries/0/symbol").cloned();
    let with_view = last_line();
    let closed = shell.editor.run("editor.peek-close", &[]);
    shell.editor.settle();

    // Assert
    assert_eq!((outcome, closed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(peeked, Some(Value::from("Target")));
    assert!(with_view[1] > before[1], "the lines below the view move down");
    assert_eq!(with_view[0], with_view[1], "and are level with those at the left");
    assert_eq!(last_line(), before);
}

/// Covers COMPARE-046: nothing opens between the lines of the earlier text, whose places the language does not know.
#[test]
fn peek_definition_when_the_earlier_text_has_the_keyboard_should_say_why_not() {
    // Arrange
    let shell = ComparedFixture::open("class Older;\n", "class Plane;\n", |_| {}).expect("the comparison opens");
    shell.editor.run("comparison.switch-side", &[]);

    // Act
    let outcome = shell.editor.run("edit.peek-definition", &[]);
    shell.editor.settle();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(shell.service.symbol_location_calls().len(), 0);
}
