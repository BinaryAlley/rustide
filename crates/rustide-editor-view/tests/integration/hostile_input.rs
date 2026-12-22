//! Hostile-input tests for the text editor: files that are not text, missing files and huge lines, and answers of a
//! language service that no well-behaved one gives for the completion list and for Peek Definition.

use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::CommandOutcome;
use rustide_language::{
    CompletionInsertion, CompletionList, SymbolLocation, SymbolLocations,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, TextEdit, TextVersion};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on},
};

#[test]
fn open_file_when_the_file_is_not_text_should_say_so_and_refuse_editing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("image.bin", [0x89, b'P', b'N', b'G', 0xFF, 0xFE, 0x00]).expect("the file can be written");

    // Act
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    let saved = fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fixture.status(), "failed");
    assert!(fixture.state().get("error").and_then(Value::as_str).is_some_and(|error| error.contains("image.bin")));
    assert!(matches!(typed, CommandOutcome::Failed { .. }), "AGENTS.md rule 30: {typed:?}");
    assert_eq!(saved, CommandOutcome::Completed, "the save command runs and reports the failure in the status bar");
}

#[test]
fn open_file_when_the_file_does_not_exist_should_say_it_cannot_be_read() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = env::temp_dir().join("rustide-missing-folder-for-tests").join("missing.cs");

    // Act
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);

    // Assert
    assert_eq!(fixture.status(), "failed");
}

#[test]
fn open_file_when_a_line_is_huge_and_braces_are_unbalanced_should_still_edit() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = format!("{}\n}}}}{{{{\n\u{0}\u{1f600}\n", "x".repeat(1_000_000));
    fixture.open("huge.cs", &text).expect("the file opens");

    // Act
    fixture.run("editor.caret-document-end", &[]);
    let typed = fixture.run("editor.insert-text", &[("text", "y")]);
    fixture.run("editor.caret-document-start", &[]);
    fixture.run("editor.caret-line-end", &[]);

    // Assert
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(fixture.selection(), (1_000_000, 1_000_000));
    assert!(fixture.text().ends_with('y'));
}

/// A C# file of our own with a two-byte character in a comment and an empty line in a method body, where the tests type.
const GARDEN: &str = "class Garden\n{\n    // \u{e9}\n    void Grow()\n    {\n        \n    }\n}\n";

/// Returns the offset in [`GARDEN`] of the end of the empty line's indentation, where the tests type.
fn body() -> usize {
    GARDEN.find("        \n").map_or(0, |start| start + 8)
}

/// Returns [`GARDEN`] with `typed` on its empty line, after the indentation.
fn garden_with(typed: &str) -> String {
    format!("class Garden\n{{\n    // \u{e9}\n    void Grow()\n    {{\n        {typed}\n    }}\n}}\n")
}

/// Returns the offset inside the two-byte character of [`GARDEN`].
fn inside_a_character() -> usize {
    GARDEN.find('\u{e9}').map_or(0, |start| start + 1)
}

/// Registers `service` for C# files, opens [`GARDEN`] as `Garden.cs` and puts the caret on its empty line.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_garden(fixture: &EditorFixture, service: &Arc<FakeLanguageService>) -> Result<(), String> {
    fixture.classify_csharp_semantically_with(service);
    fixture.open("Garden.cs", GARDEN)?;
    fixture.run("editor.set-selection", &[("anchor", &body().to_string())]);
    Ok(())
}

#[test]
fn answer_completion_when_the_document_was_closed_should_drop_the_answer() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    service.hold_completions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text("p");
    let asked = fixture.run("window.close-document", &[]);
    // EDITOR-081: the typed character left unsaved changes, so closing asks first; not saving closes the document.
    fixture.answer_question(&asked, "dont-save").expect("closing asks first");

    // Act
    service.answer_completion(0);
    fixture.settle();

    // Assert
    assert!(service.is_completion_cancelled(0), "closing the document dropped its request");
    assert_eq!(fixture.state(), Value::Null, "no document is open");
}

#[test]
fn answer_completion_with_when_the_span_is_not_a_range_of_the_text_should_open_no_list() {
    // Arrange
    let cases = [
        ("past the end of the text", ByteOffset::new(GARDEN.len() + 10)..ByteOffset::new(GARDEN.len() + 20)),
        ("inverted", ByteOffset::new(body() + 1)..ByteOffset::new(body())),
        ("starting inside a character", ByteOffset::new(inside_a_character())..ByteOffset::new(body() + 1)),
        ("at the largest offsets", ByteOffset::new(usize::MAX)..ByteOffset::new(usize::MAX)),
    ];

    for (case, span) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let service = Arc::new(FakeLanguageService::default());
        service.hold_completions();
        open_garden(&fixture, &service).expect("the file opens");
        fixture.type_text("p");
        let version = service.complete_calls().first().map(|(_, snapshot, _, _)| snapshot.version()).expect("the editor asked for a list");
        let list = CompletionList { version, span, items: item_fixture.create_many(3), is_suggestion_mode_required: false };

        // Act
        service.answer_completion_with(0, Ok(Some(list)));
        fixture.settle();

        // Assert
        assert_eq!(fixture.state().get("completionList"), Some(&Value::Null), "case: {case}");
        assert_eq!(fixture.text(), garden_with("p"), "case: {case}");
        assert_eq!(fixture.run("editor.insert-text", &[("text", "l")]), CommandOutcome::Completed, "case: {case}: typing goes on");
    }
}

#[test]
fn answer_completion_with_when_the_version_was_never_given_should_open_no_list() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.hold_completions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text("p");
    let list = CompletionList {
        version: TextVersion::new(u64::MAX),
        span: ByteOffset::new(body())..ByteOffset::new(body() + 1),
        items: item_fixture.create_many(3),
        is_suggestion_mode_required: false,
    };

    // Act
    service.answer_completion_with(0, Ok(Some(list)));
    fixture.settle();

    // Assert
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("p"));
}

#[test]
fn insert_text_when_the_list_is_huge_should_open_it_with_every_item() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(20_000));
    open_garden(&fixture, &service).expect("the file opens");

    // Act
    fixture.type_text(".");

    // Assert
    let list = fixture.state().get("completionList").cloned().unwrap_or(Value::Null);
    assert_eq!(list.get("items").and_then(Value::as_array).map(Vec::len), Some(20_000));
    assert_eq!(list.pointer("/selection/index").and_then(Value::as_u64), Some(0));
}

#[test]
fn list_commands_when_the_item_or_row_does_not_exist_should_fail_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text(".");
    let before = fixture.state().get("completionList").cloned();
    let cases: [(&'static str, &str, &str); 8] = [
        ("completion.select-item", "index", "5"),
        ("completion.select-item", "index", "999999"),
        ("completion.select-item", "index", "-1"),
        ("completion.select-item", "index", "first"),
        ("completion.commit-item", "index", "5"),
        ("completion.commit-item", "index", ""),
        ("completion.scroll", "rows", "many"),
        ("completion.scroll", "rows", "1.5"),
    ];

    for (id, name, value) in cases {
        // Act
        let outcome = fixture.run(id, &[(name, value)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{id} {value:?}: {outcome:?}");
        assert_eq!(fixture.text(), garden_with("."), "{id} {value:?}");
        assert_eq!(fixture.state().get("completionList").cloned(), before, "{id} {value:?}");
    }
}

#[test]
fn commit_when_the_language_service_gives_edits_that_do_not_fit_the_text_should_leave_it_unchanged() {
    // Arrange
    let length = garden_with("P").len();
    let cases = [
        ("past the end of the text", vec![TextEdit::new(ByteOffset::new(length + 5)..ByteOffset::new(length + 9), "x")]),
        ("inverted", vec![TextEdit::new(ByteOffset::new(body() + 1)..ByteOffset::new(body()), "x")]),
        ("inside a character", vec![TextEdit::insert(ByteOffset::new(inside_a_character()), "x")]),
        ("overlapping", vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(6), "x"), TextEdit::new(ByteOffset::new(3)..ByteOffset::new(9), "y")]),
    ];

    for (case, edits) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let mut item_fixture = CompletionItemFixture::default();
        let item = item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed("Plane".to_owned()),
            insertion: Override::Fixed(CompletionInsertion::Complex),
            ..CompletionItemOverrides::default()
        });
        let service = Arc::new(FakeLanguageService::default());
        service.offer_completions(vec![item.clone()]);
        service.commit_item(item.id, edits, None);
        open_garden(&fixture, &service).expect("the file opens");
        fixture.type_text("P");

        // Act
        fixture.run("completion.commit", &[]);
        fixture.settle();

        // Assert
        assert_eq!(service.commit_calls().len(), 1, "case: {case}: the edits were asked for");
        assert_eq!(fixture.text(), garden_with("P"), "case: {case}: no edit is applied, not even part of them");
    }
}

#[test]
fn answer_description_when_the_list_was_closed_should_drop_the_answer() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let mut item_fixture = CompletionItemFixture::default();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(item_fixture.create_many(5));
    service.hold_descriptions();
    open_garden(&fixture, &service).expect("the file opens");
    fixture.type_text(".");
    fixture.wait_for_description();
    let asked = service.describe_calls().len();
    fixture.run("completion.close", &[]);

    // Act
    service.answer_description(0);
    fixture.settle();

    // Assert
    assert_eq!(asked, 1, "the selected item was described");
    assert_eq!(fixture.state().get("completionList"), Some(&Value::Null));
    assert_eq!(fixture.text(), garden_with("."));
}

/// The text of the document that the tests of Peek Definition peek from: a use of a name at byte 12, and a last line without a line end.
const PEEKING: &str = "class Use { Target target; }\n// the last line of the document";

/// The last line of the file `Long.cs`, which has no line end.
const LAST_LINE: &str = "// the last line of the file";

/// How many documents are open, and the text, the selection and the version of the one in front.
type Documents = (usize, String, (u64, u64), u64);

/// What an answer names as a file although no editor can show it.
#[derive(Debug, Clone, Copy)]
enum Unreadable {
    /// A file that does not exist.
    MissingFile,
    /// The folder of the files.
    Folder,
    /// No path at all.
    Nothing,
    /// The name of `Long.cs` without its folder.
    BareFileName,
    /// The path of `Long.cs` with a NUL character and more behind it.
    PathWithANulCharacter,
    /// A path of 100,000 characters beside `Long.cs`.
    HugePath,
    /// A file that is not text, which is written for it.
    FileThatIsNotText,
}

/// A shell in which Peek Definition has asked the language service for the definition of the name at the caret of `Use.cs`, and waits for the answer.
struct WaitingPeek {
    /// The shell.
    fixture: EditorFixture,
    /// The language service, which answers when the test says so.
    service: Arc<FakeLanguageService>,
    /// `Long.cs` beside `Use.cs`: 100 lines, the last of which is [`LAST_LINE`].
    long: PathBuf,
    /// The documents before the answer.
    before: Documents,
}

impl WaitingPeek {
    /// Opens `Use.cs`, writes `Long.cs` and runs Peek Definition, whose request the language service holds.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or a file could not be written or opened.
    fn new() -> Result<Self, String> {
        let (fixture, service, _target) = peeking_fixture_on(PEEKING)?;
        let long = fixture.file("Long.cs", format!("{}{LAST_LINE}", "// a line\n".repeat(99)))?;
        service.hold_symbol_locations();
        fixture.run("edit.peek-definition", &[]);
        let before = Self::documents(&fixture);
        Ok(Self { fixture, service, long, before })
    }

    /// Returns the documents of `fixture` as they are now.
    fn documents(fixture: &EditorFixture) -> Documents {
        let documents = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
        let count = documents.get("documents").and_then(Value::as_array).map_or(0, Vec::len);
        (count, fixture.text(), fixture.selection(), fixture.version())
    }

    /// Returns the path of the file `name` beside `Long.cs`.
    fn beside(&self, name: &str) -> PathBuf {
        self.long.with_file_name(name)
    }

    /// Returns the path that `unreadable` stands for, and writes the file that must be there for it.
    ///
    /// # Errors
    ///
    /// Returns that the files are in no folder, or why the file could not be written.
    fn path_of(&self, unreadable: Unreadable) -> Result<PathBuf, String> {
        Ok(match unreadable {
            Unreadable::MissingFile => self.beside("Missing.cs"),
            Unreadable::Folder => self.long.parent().map(Path::to_path_buf).ok_or("the file is in no folder")?,
            Unreadable::Nothing => PathBuf::new(),
            Unreadable::BareFileName => PathBuf::from("Long.cs"),
            Unreadable::PathWithANulCharacter => PathBuf::from(format!("{}\0.cs", self.long.to_string_lossy())),
            Unreadable::HugePath => self.beside(&format!("{}.cs", "a".repeat(100_000))),
            Unreadable::FileThatIsNotText => self.fixture.file("image.cs", [0x89, b'P', b'N', b'G', 0xFF, 0xFE, 0x00])?,
        })
    }

    /// Gives the request that was made last the answer `answer`, lets everything happen that follows from it, and returns the state of the peek view, or
    /// null without one.
    fn answer_with(&self, answer: SymbolLocations) -> Value {
        let call = self.service.symbol_location_calls().len().saturating_sub(1);
        self.service.answer_symbol_locations_with(call, Ok(answer));
        self.fixture.settle();
        peek(&self.fixture)
    }

    /// Gives the request that was made last the places `locations` of the name `Target` as its answer, as [`WaitingPeek::answer_with`] does.
    fn answer(&self, locations: Vec<SymbolLocation>) -> Value {
        self.answer_with(SymbolLocations { symbol: "Target".to_owned(), locations })
    }

    /// Returns whether the documents are as they were before the answer.
    fn is_untouched(&self) -> bool {
        Self::documents(&self.fixture) == self.before
    }

    /// Closes the peek view when there is one, and returns whether none is left.
    fn closes(&self) -> bool {
        let had_view = peek(&self.fixture).is_object();
        let outcome = self.fixture.run("editor.peek-close", &[]);
        self.fixture.settle();
        (!had_view || outcome == CommandOutcome::Completed) && peek(&self.fixture).is_null()
    }
}

/// Returns the place from `start` to `end`, each a line and a column, in the file `path`.
fn place(path: &Path, start: (u32, u32), end: (u32, u32)) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: start.0, start_column: start.1, end_line: end.0, end_column: end.1, code: Vec::new() }
}

/// Returns the status of the editor inside the peek view `view`, or nothing without one.
fn status_inside(view: &Value) -> Option<&str> {
    view.pointer("/editor/status").and_then(Value::as_str)
}

/// Returns whether the editor inside the peek view `view` shows the line `line` among its lines in view.
fn shows_line(view: &Value, line: &str) -> bool {
    view.pointer("/editor/visibleText").and_then(Value::as_str).is_some_and(|text| text.lines().any(|shown| shown == line))
}

/// Covers PEEK-005 and PEEK-002: a place past the end of the file shows the last line, whatever line and column the answer names, and the document stays
/// as it is.
#[test]
fn answer_symbol_locations_with_when_the_place_is_past_the_end_of_the_file_should_show_the_last_line() {
    let cases = [
        ("the line after the last", (101, 1)),
        ("a line far past the end", (1_000_000, 1)),
        ("the largest line and column", (u32::MAX, u32::MAX)),
        ("a column far past the end of the last line", (100, 1_000_000)),
    ];
    for (case, start) in cases {
        // Arrange
        let waiting = WaitingPeek::new().expect("the shell can be set up");

        // Act
        let view = waiting.answer(vec![place(&waiting.long, start, start)]);

        // Assert
        assert_eq!(status_inside(&view), Some("ready"), "{case}: {view}");
        assert!(shows_line(&view, LAST_LINE), "{case}: {view}");
        assert!(waiting.is_untouched(), "{case}: the document stays as it is");
        assert!(waiting.closes(), "{case}: the view closes");
    }
}

/// Covers PEEK-005 and PEEK-006: a place past the end of the document that was peeked from shows the last line of that document's text.
#[test]
fn answer_symbol_locations_with_when_the_place_is_past_the_end_of_the_asking_document_should_show_its_last_line() {
    // Arrange
    let waiting = WaitingPeek::new().expect("the shell can be set up");
    let asking = PathBuf::from(waiting.fixture.active_path().expect("a document is open"));

    // Act
    let view = waiting.answer(vec![place(&asking, (1_000, 1_000), (u32::MAX, u32::MAX))]);

    // Assert
    assert_eq!((status_inside(&view), &view["editor"]["textFrom"]), (Some("ready"), &json!("document")), "{view}");
    assert!(shows_line(&view, "// the last line of the document"), "{view}");
    assert!(waiting.is_untouched(), "the document stays as it is");
    assert!(waiting.closes(), "the view closes");
}

/// Covers PEEK-002 and PEEK-012: an answer whose lines and columns are no place, in a file that can be read, changes no document, and a view that
/// opened for it shows the file and closes.
#[test]
fn answer_symbol_locations_with_when_the_lines_and_columns_are_no_place_should_change_no_document() {
    let cases = [
        ("line zero and column zero", (0, 0), (0, 0)),
        ("an end before the start on its line", (50, 9), (50, 2)),
        ("an end on a line before the start", (50, 1), (3, 1)),
        ("columns far past the end of a line in the middle", (50, 1_000_000), (50, 1_000_001)),
        ("an end at the largest line and column", (3, 1), (u32::MAX, u32::MAX)),
    ];
    for (case, start, end) in cases {
        // Arrange
        let waiting = WaitingPeek::new().expect("the shell can be set up");

        // Act
        let view = waiting.answer(vec![place(&waiting.long, start, end)]);

        // Assert
        assert!(view.is_null() || status_inside(&view) == Some("ready"), "{case}: the file can be read: {view}");
        assert!(waiting.is_untouched(), "{case}: the document stays as it is");
        assert!(waiting.closes(), "{case}: the view closes");
    }
}

/// What an answer names as a file although no editor can show it, each with what it is.
const UNREADABLE_FILES: [(&str, Unreadable); 7] = [
    ("a file that does not exist", Unreadable::MissingFile),
    ("a folder", Unreadable::Folder),
    ("no path", Unreadable::Nothing),
    ("a file name without a folder", Unreadable::BareFileName),
    ("a path with a NUL character", Unreadable::PathWithANulCharacter),
    ("a path of 100,000 characters", Unreadable::HugePath),
    ("a file that is not text", Unreadable::FileThatIsNotText),
];

/// Covers PEEK-006, PEEK-012 and PEEK-002: an answer that names a file which cannot be read shows no text of anything: the editor inside is failed, the
/// documents stay as they are, and the view closes.
#[test]
fn answer_symbol_locations_with_when_the_file_cannot_be_read_should_fail_the_editor_inside_and_change_no_document() {
    for (case, unreadable) in UNREADABLE_FILES {
        // Arrange
        let waiting = WaitingPeek::new().expect("the shell can be set up");
        let path = waiting.path_of(unreadable).expect("the file can be named");

        // Act
        let view = waiting.answer(vec![place(&path, (1, 1), (1, 2))]);

        // Assert
        assert!(view.is_null() || status_inside(&view) == Some("failed"), "{case}: there is no text to show: {view}");
        assert!(waiting.is_untouched(), "{case}: the document stays as it is");
        assert!(waiting.closes(), "{case}: the view closes");
    }
}

/// Covers PEEK-010 and the edge case of an entry whose file cannot be read: the dots and Close keep working.
#[test]
fn answer_symbol_locations_with_when_the_file_of_the_second_entry_does_not_exist_should_keep_the_dots_and_close_working() {
    // Arrange
    let waiting = WaitingPeek::new().expect("the shell can be set up");
    waiting.answer(vec![place(&waiting.long, (3, 1), (3, 3))]);
    waiting.fixture.run("edit.peek-definition", &[]);

    // Act
    let second = waiting.answer(vec![place(&waiting.beside("Missing.cs"), (1, 1), (1, 2))]);
    let back = waiting.fixture.run("editor.peek-previous", &[]);
    let first = peek(&waiting.fixture);
    let forward = waiting.fixture.run("editor.peek-next", &[]);
    let again = peek(&waiting.fixture);

    // Assert
    assert_eq!((&second["current"], second["entries"].as_array().map(Vec::len), status_inside(&second)), (&json!(2), Some(2), Some("failed")), "{second}");
    assert_eq!((back, forward), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((&first["current"], status_inside(&first)), (&json!(1), Some("ready")), "{first}");
    assert_eq!((&again["current"], status_inside(&again)), (&json!(2), Some("failed")), "{again}");
    assert!(waiting.is_untouched(), "the document stays as it is");
    assert!(waiting.closes(), "the view closes");
}

/// Covers PEEK-019 and PEEK-002: of an answer with 10,001 places and a name of 1 MB, the first place is shown as one entry, and the document stays as it is.
#[test]
fn answer_symbol_locations_with_when_the_answer_is_huge_should_show_the_first_place_as_one_entry() {
    // Arrange
    let waiting = WaitingPeek::new().expect("the shell can be set up");
    let mut locations = vec![place(&waiting.long, (3, 1), (3, 3))];
    locations.extend((0..10_000).map(|number| place(&waiting.beside(&format!("Other{number}.cs")), (1, 1), (1, 2))));

    // Act
    let view = waiting.answer_with(SymbolLocations { symbol: "T".repeat(1_000_000), locations });

    // Assert
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(1), "one entry for the symbol");
    assert_eq!((view["editor"]["path"].as_str(), status_inside(&view)), (waiting.long.to_str(), Some("ready")));
    assert!(waiting.is_untouched(), "the document stays as it is");
    assert!(waiting.closes(), "the view closes");
}
